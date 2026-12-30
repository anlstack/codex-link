use crate::i18n::{label as localized, tr, Language};
use crate::{
    appearance::{Appearance, Interval, Style, Theme},
    dialog,
    journal::{self, Event as Log, Journal},
    paint::{self, View},
    probe,
    quality::{Level, WINDOW},
    taskbar,
    win::*,
};
use std::{
    cell::RefCell,
    ptr::null,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant, SystemTime},
};

use crate::retention::{Outcome, Retention};
const RETENTION: i32 = 91;
const WEEK: i32 = 92;
const MONTH: i32 = 93;
const KEEP: i32 = 94;
const CLEAN: i32 = 95;

fn selected_retention(id: i32) -> Option<Retention> {
    match id {
        WEEK => Some(Retention::Week),
        MONTH => Some(Retention::Month),
        KEEP => Some(Retention::Keep),
        _ => None,
    }
}

unsafe fn retention_menu(current: Retention) -> H {
    let m = CreatePopupMenu();
    for (id, label) in [
        (WEEK, tr("保留 7 天", "Keep 7 days")),
        (MONTH, tr("保留 30 天", "Keep 30 days")),
        (KEEP, tr("关闭自动清理", "Never auto-delete")),
        (
            CLEAN,
            tr("清理今天以前的日志…", "Delete logs before today…"),
        ),
    ] {
        if id == CLEAN {
            AppendMenuW(m, 0x800, 0, null());
        }
        AppendMenuW(
            m,
            if selected_retention(id) == Some(current) {
                8
            } else {
                0
            },
            id as usize,
            wide(label).as_ptr(),
        );
    }
    m
}

// Run modal dialogs outside the App borrow. Default to No for every deletion.
unsafe fn confirm_cleanup(h: H, id: i32, current: Retention) -> bool {
    let prompt=match id {
        CLEAN=>tr("永久删除本软件今天以前的历史 CSV 日志？今天和正在写入的日志将保留。","Permanently delete this app's CSV logs from before today? Today's and active logs will be kept."),
        WEEK if current!=Retention::Week=>tr("仅保留含今天在内的 7 天日志？将自动永久删除更早的本软件日志。","Keep 7 days including today? Older logs from this app will be permanently deleted automatically."),
        MONTH if current==Retention::Keep=>tr("仅保留含今天在内的 30 天日志？将自动永久删除更早的本软件日志。","Keep 30 days including today? Older logs from this app will be permanently deleted automatically."),
        _ => return true,
    };
    MessageBoxW(
        h,
        wide(prompt).as_ptr(),
        wide(tr("日志保留", "Log retention")).as_ptr(),
        0x124,
    ) == 6
}

fn cleanup_notice(result: Outcome) -> String {
    let Outcome { removed, failed } = result;
    if crate::i18n::english() {
        format!("Log files deleted: {removed}. Failed: {failed}.")
    } else {
        format!("已清理 {removed} 个日志文件，失败 {failed} 个。")
    }
}

const LANGUAGE: i32 = 84;
const LANG_ZH: i32 = 85;
const LANG_EN: i32 = 86;
fn language_choice(id: i32) -> Option<Language> {
    match id {
        LANG_ZH => Some(Language::Chinese),
        LANG_EN => Some(Language::English),
        _ => None,
    }
}
unsafe fn language_menu(current: Language) -> H {
    let m = CreatePopupMenu();
    for (id, name) in [(LANG_ZH, "简体中文"), (LANG_EN, "English")] {
        let flags = if language_choice(id) == Some(current) {
            8
        } else {
            0
        };
        AppendMenuW(m, flags, id as usize, wide(name).as_ptr());
    }
    m
}

const TRAY: u32 = 0x8001;
const MENU: u32 = 0x8002;
const OPEN: u32 = 0x8003;
const WIDGET: &str = "CodexLink.Network.Monitor.v2";
const PANEL: &str = "CodexLink.Network.Details.v1";
const INTERVAL: Duration = Duration::from_secs(8);
const DEFAULT_ANCHOR: i32 = 148;
const SHOW_NOACTIVATE: u32 = 0x50;
const HWND_TOPMOST: H = -1;
const STYLES: [(i32, &str, Style); 3] = [
    (20, "双行仪表", Style::Dashboard),
    (21, "大字延迟", Style::Large),
    (22, "延迟趋势", Style::Trend),
];
const THEMES: [(i32, &str, Theme); 3] = [
    (30, "跟随系统", Theme::System),
    (31, "浅色", Theme::Light),
    (32, "深色", Theme::Dark),
];

const INTERVALS: [(i32, Interval); 4] = [
    (40, Interval::Fast),
    (41, Interval::Normal),
    (42, Interval::Slow),
    (43, Interval::Manual),
];
const VPN: i32 = 44;
const LOGGING: i32 = 45;

enum Event {
    Cleaned(Outcome),
    Http(probe::Measurement),
    Ws(probe::Measurement),
    Layout(H, Vec<Rect>),
    Dialogue(dialog::Outcome, Duration, SystemTime),
}

struct App {
    journal: Option<Journal>,
    widget_visible: Option<bool>,
    detail_dpi: i32,
    widget: H,
    panel: H,
    taskbar_msg: u32,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    view: View,
    dpi: i32,
    buttons: Vec<Rect>,
    shell: H,
    next_net: Instant,
    next_scan: Instant,
    next_ws: Instant,
    scan_busy: bool,
    net_started: Option<Instant>,
    tray_installed: bool,
    overlay: bool,
    anchor: i32,
    drag: Option<i32>,
    pressed: i32,
    in_menu: bool,
    double_click: bool,
    hover_at: Option<Instant>,
    leave_at: Option<Instant>,
    pinned: bool,
    foreground: taskbar::Foreground,
    layout_grace: taskbar::LayoutGrace,
    last_bar: Rect,
    last_position: Option<Rect>,
    last_tick: Instant,
    shown_at: Instant,
    offline: bool,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}

fn repaint(hwnd: H) {
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}
fn visible(hwnd: H) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}
fn hide(hwnd: H) {
    unsafe {
        ShowWindow(hwnd, 0);
    }
}
fn place(hwnd: H, r: Rect) {
    unsafe {
        SetWindowPos(hwnd, HWND_TOPMOST, r.l, r.t, r.w(), r.h(), SHOW_NOACTIVATE);
    }
}

fn icon(level: Level, dark: bool) -> H {
    let mut mask = [0xffu8; 32];
    let mut pixels = [0u32; 256];
    let color = paint::accent(level, dark);
    let bgra = 0xff000000 | ((color & 0xff) << 16) | (color & 0xff00) | ((color >> 16) & 255);
    for y in 0..16 {
        for x in 0..16 {
            let d = (2 * x as i32 - 15).pow(2) + (2 * y as i32 - 15).pow(2);
            if d <= 185 {
                pixels[y * 16 + x] = if d > 148 {
                    if dark {
                        0xffeef3ff
                    } else {
                        0xfffcfcfc
                    }
                } else {
                    bgra
                };
                mask[2 * y + x / 8] &= !(128 >> (x % 8));
            }
        }
    }
    unsafe {
        CreateIcon(
            GetModuleHandleW(null()),
            16,
            16,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr().cast(),
        )
    }
}

impl App {
    fn new(widget: H, panel: H, offline: bool, appearance: Appearance) -> Self {
        let now = Instant::now();
        let (tx, rx) = mpsc::channel();

        Self {
            journal: (!offline).then(|| {
                let j = Journal::start(!appearance.pause_logs, appearance.vpn);
                j.retain(appearance.retention);
                j
            }),
            widget_visible: None,
            detail_dpi: 96,
            widget,
            panel,
            tx,
            rx,
            view: View {
                dark: dark_mode(),
                appearance,
                ..View::default()
            },
            dpi: 96,
            buttons: vec![],
            shell: 0,
            taskbar_msg: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
            next_net: now,
            next_scan: now,
            next_ws: now,
            scan_busy: false,
            net_started: None,
            tray_installed: false,
            overlay: true,
            anchor: DEFAULT_ANCHOR,
            drag: None,
            pressed: 0,
            in_menu: false,
            double_click: false,
            hover_at: None,
            leave_at: None,
            pinned: false,
            foreground: Default::default(),
            layout_grace: Default::default(),
            last_bar: Rect::default(),
            last_position: None,
            last_tick: now,
            shown_at: now,
            offline,
        }
    }

    fn tray(&mut self, notice: Option<&str>) {
        let level = self.view.history.summary().level;
        let mut d = Tray::new(self.widget);
        d.flags = 1 | 2 | 4; // callback, icon, tooltip
        d.icon = icon(level, self.view.dark);
        d.msg = TRAY;
        copy_text(&mut d.tip, &self.view.tip());
        if let Some(msg) = notice {
            d.flags |= 16;
            d.info_flags = 1 | 0x10;
            copy_text(&mut d.title, tr("Codex 连接助手", "Codex Link"));
            copy_text(&mut d.info, msg);
        }
        unsafe {
            let ok = Shell_NotifyIconW(u32::from(self.tray_installed), &d) != 0;
            self.tray_installed = ok || (self.tray_installed && Shell_NotifyIconW(0, &d) != 0);
            DestroyIcon(d.icon);
        }
    }

    fn update(&mut self, notice: Option<&str>) {
        self.tray(notice);
        repaint(self.widget);
        repaint(self.panel);
    }

    fn log(&self, entry: Log) {
        if let Some(j) = &self.journal {
            j.send(entry);
        }
    }

    fn visibility(&mut self, reason: &'static str) {
        let shown = visible(self.widget);
        if self.widget_visible == Some(shown) {
            return;
        }
        let name = match (self.widget_visible, shown) {
            (None, true) => "悬窗显示",
            (Some(_), true) => "悬窗恢复",
            (_, false) => "悬窗隐藏",
        };
        self.log(Log::new(name, reason));
        self.widget_visible = Some(shown);
    }

    fn network(&mut self, manual: bool) {
        if self.offline || self.view.probing || self.view.ws_busy {
            return;
        }
        let now = Instant::now();
        if manual
            && self
                .net_started
                .is_some_and(|s| s.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        let ws = manual || now >= self.next_ws;
        self.view.probing = true;
        self.view.ws_busy = ws;
        self.net_started = Some(now);
        if let Some(period) = self.view.appearance.interval.period() {
            self.next_net = now + period;
        }
        if ws {
            self.next_ws = now + WINDOW;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Http(probe::measure(false)));
            if ws {
                let _ = tx.send(Event::Ws(probe::measure(true)));
            }
        });
        repaint(self.panel);
        repaint(self.widget);
    }

    fn verify(&mut self) {
        if self.offline || self.view.verifying {
            return;
        }
        self.view.verifying = true;
        self.log(Log::new("对话验证开始", "手动触发"));
        self.view.dialogue = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let now = Instant::now();
            let result = dialog::verify();
            let _ = tx.send(Event::Dialogue(result, now.elapsed(), SystemTime::now()));
        });
        self.update(None);
    }

    fn receive(&mut self) {
        if let Some(report) = self.journal.as_ref().and_then(Journal::latest) {
            self.view.report = report;
            repaint(self.panel);
        }
        while let Ok(event) = self.rx.try_recv() {
            let mut notice = None;
            match event {
                Event::Cleaned(result) => {
                    self.tray(Some(&cleanup_notice(result)));
                    continue;
                }
                Event::Layout(shell, buttons) => {
                    self.scan_busy = false;
                    if shell == self.shell {
                        if buttons.is_empty() {
                            // A transient UIA failure should not cost an entire scan interval.
                            self.next_scan = Instant::now()
                                + if self.buttons.is_empty() {
                                    Duration::from_secs(2)
                                } else {
                                    Duration::from_millis(100)
                                };
                        }
                        self.buttons = buttons;
                    }
                    continue;
                }
                Event::Http(reading) => {
                    let sample = reading.sample;
                    self.view.probing = false;
                    let previous = self.view.history.summary();
                    let down = previous.level == Level::Down;
                    self.view.history.push(sample);
                    let current = self.view.history.summary();
                    let changed = previous.title != current.title;
                    let title = current.title;
                    if !down && current.level == Level::Down {
                        notice = Some(tr(
                            "连续 3 次无法连接 ChatGPT，请检查网络和代理。",
                            "Three ChatGPT checks failed. Check your network and proxy.",
                        ));
                    } else if down && sample.success() {
                        notice = Some(tr(
                            "ChatGPT 网络连接已恢复。",
                            "ChatGPT is reachable again.",
                        ));
                    }
                    self.log(Log::measurement(&reading, Some(current)));
                    if changed {
                        self.log(Log::new("网络状态变化", title));
                    }
                }
                Event::Ws(reading) => {
                    self.log(Log::measurement(&reading, None));
                    self.view.ws = Some(reading.sample);
                    self.view.ws_busy = false;
                }
                Event::Dialogue(status, elapsed, finished) => {
                    self.log(Log::dialogue(status, elapsed, finished));
                    self.view.dialogue = Some((status, elapsed, Instant::now()));
                    self.view.verifying = false;
                    if !visible(self.panel) {
                        notice = Some(localized(status.label()));
                    }
                }
            }
            self.update(notice);
        }
    }

    fn position(&mut self, now: Instant) {
        let (shell, bar, dpi) = match taskbar::geometry(&mut self.foreground) {
            Ok(layout) => layout,
            Err(reason) => {
                if visible(self.widget) {
                    hide(self.widget);
                }
                self.visibility(reason);
                self.foreground.suspend(self.last_position.take());
                if !self.pinned {
                    self.close();
                }
                return;
            }
        };
        let layout_changed = shell != self.shell || self.dpi != dpi || bar != self.last_bar;
        if shell != self.shell {
            // GWLP_HWNDPARENT assigns an owner to our WS_POPUP. It stays
            // top-level, keeps screen coordinates and never modifies Explorer.
            unsafe {
                SetWindowLongPtrW(self.widget, -8, shell);
            }
        }
        if layout_changed {
            self.next_scan = now;
            self.buttons.clear();
            self.shell = shell;
            self.last_bar = bar;
            self.last_position = None;
            self.dpi = dpi;
            self.close();
        }
        let restored = self.foreground.resume(now, layout_changed);
        if restored.is_some() {
            self.last_position = restored;
        }
        if !layout_changed
            && (restored.is_some() || (self.foreground.changed && !self.foreground.popup))
        {
            self.next_scan = now + Duration::from_millis(500);
        }
        let enabled = self.overlay;
        let locked = if enabled && self.drag.is_none() {
            self.foreground.locked_slot(now, bar, self.last_position)
        } else {
            None
        };
        let scan = locked.is_none() && now >= self.next_scan && !self.scan_busy;
        if scan {
            self.scan_busy = true;
            self.next_scan = now + INTERVAL;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let _ = tx.send(Event::Layout(shell, taskbar::buttons(shell)));
            });
            if !self.tray_installed {
                self.tray(None);
            }
        }
        if let Some(off) = self.drag {
            self.anchor = ((cursor().x - bar.l - off) * 96 / dpi).clamp(0, bar.w());
            if unsafe { GetAsyncKeyState(1) } >= 0 {
                self.drag = None;
                unsafe {
                    ReleaseCapture();
                }
            }
        }
        let missing = enabled && self.buttons.is_empty() && locked.is_none();
        let target = if !enabled {
            None
        } else if locked.is_some() {
            locked
        } else if self.layout_grace.retain(now, missing) {
            self.last_position.filter(|&r| taskbar::in_bar(bar, r))
        } else {
            taskbar::fit(bar, dpi, &self.buttons, self.anchor)
        };
        if let Some(r) = target {
            if self.last_position != Some(r) || !visible(self.widget) {
                place(self.widget, r);
                if self.last_position != Some(r) {
                    repaint(self.widget);
                }
            } else if self.foreground.hold(now) || scan {
                // A second topmost popup can leave the taskbar above its
                // owned widgets. Repair only the Z order, without activation.
                let hit = unsafe {
                    WindowFromPoint(Point {
                        x: r.l + r.w() / 2,
                        y: r.t + r.h() / 2,
                    })
                };
                let blocked = hit == shell || (hit != 0 && unsafe { IsChild(shell, hit) } != 0);
                if self.foreground.retry_z_order(blocked) {
                    const KEEP_POSITION_AND_FOCUS: u32 = 0x0001 | 0x0002 | 0x0010;
                    unsafe {
                        SetWindowPos(
                            self.widget,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            KEEP_POSITION_AND_FOCUS,
                        );
                    }
                }
            }
        } else if visible(self.widget) {
            hide(self.widget);
        }
        self.visibility(if !self.overlay {
            "用户关闭任务栏显示"
        } else if target.is_some() && visible(self.widget) {
            "任务栏空间可用"
        } else if target.is_some() {
            "窗口未能显示"
        } else if self.buttons.is_empty() && self.scan_busy {
            "等待任务栏布局"
        } else if self.buttons.is_empty() {
            "未获取到任务栏按钮"
        } else {
            "任务栏空间不足"
        });
        self.last_position = target;
    }

    fn open(&mut self, pin: bool) {
        let bar = rect(taskbar::handle());
        let margin = px(8, self.dpi);
        let screen_w = unsafe { GetSystemMetrics(0) };
        let screen_h = unsafe { GetSystemMetrics(1) };
        let bottom = if bar.t > 0 {
            bar.t.min(screen_h)
        } else {
            screen_h
        };
        self.detail_dpi = self
            .dpi
            .min((bottom - 2 * margin) * 96 / paint::HEIGHT)
            .min((screen_w - 2 * margin) * 96 / paint::WIDTH)
            .max(48);
        let w = px(paint::WIDTH, self.detail_dpi);
        let h = px(paint::HEIGHT, self.detail_dpi);
        let pos = cursor();
        let x = match self.last_position {
            Some(r) if r.contains(pos) => r.l,
            _ => pos.x - w / 2,
        }
        .clamp(margin, (screen_w - w - margin).max(margin));
        let y = (bottom - margin - h).max(margin);
        self.pinned = pin;
        self.shown_at = Instant::now();
        self.leave_at = None;
        self.view.hover = 0;
        place(self.panel, Rect::xywh(x, y, w, h));
        repaint(self.panel);
        if pin {
            unsafe {
                SetForegroundWindow(self.panel);
            }
        }
    }

    fn close(&mut self) {
        self.pressed = 0;
        if visible(self.panel) {
            hide(self.panel);
        }
        self.pinned = false;
        self.leave_at = None;
        self.hover_at = None;
    }

    fn hover(&mut self, now: Instant) {
        if self.in_menu || self.foreground.popup {
            self.hover_at = None;
            return;
        }
        let p = cursor();
        let on = self.last_position.is_some_and(|r| r.contains(p));
        if !visible(self.panel) {
            if on && self.drag.is_none() {
                let at = *self.hover_at.get_or_insert(now);
                if now.duration_since(at) >= Duration::from_millis(650) {
                    self.open(false);
                }
            } else {
                self.hover_at = None;
            }
        } else {
            if !self.pinned && !on && !rect(self.panel).contains(p) {
                let at = *self.leave_at.get_or_insert(now);
                if now.duration_since(at) >= Duration::from_millis(480) {
                    self.close();
                }
            } else {
                self.leave_at = None;
            }
            if self.pinned
                && self.shown_at.elapsed() > Duration::from_millis(300)
                && unsafe { GetForegroundWindow() } != self.panel
                && !on
                && !rect(self.panel).contains(p)
            {
                self.close();
            }
            if self.last_tick.elapsed() >= Duration::from_secs(1) {
                repaint(self.panel);
                self.last_tick = now;
            }
        }
    }

    fn tick(&mut self) {
        // The independent panel owns the timer so a recreated taskbar can
        // take its owned popup away without stopping the sampler or UI.
        if self.widget == 0 || unsafe { IsWindow(self.widget) } == 0 {
            self.widget = unsafe { create(WIDGET, false) };
            if self.widget == 0 {
                return;
            }
            self.shell = 0;
            self.last_position = None;
            self.tray_installed = false;
            self.tray(None);
        }
        self.receive();
        let now = Instant::now();
        if !self.offline {
            let old = self.view.history.0.len();
            self.view.history.prune(now);
            if self.view.history.0.len() != old {
                self.update(None);
            }
            if now >= self.next_net && self.view.appearance.interval.period().is_some() {
                self.network(false);
            }
        }
        self.position(now);
        self.hover(now);
    }

    fn action(&mut self, id: i32) {
        match id {
            WEEK | MONTH | KEEP => {
                let Some(policy) = selected_retention(id) else {
                    return;
                };
                let mut next = self.view.appearance;
                next.retention = policy;
                if let Some(worker) = &self.journal {
                    if !cfg!(test) && next.save().is_err() {
                        self.tray(Some(tr(
                            "无法保存，日志保留设置未更改。",
                            "Could not save. Retention has not changed.",
                        )));
                        return;
                    }
                    worker.retain(policy);
                }
                self.view.appearance = next;
            }
            CLEAN => {
                if let Some(worker) = &self.journal {
                    let (send, recv) = mpsc::channel();
                    worker.clean(send);
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let outcome = recv.recv().unwrap_or(Outcome {
                            removed: 0,
                            failed: 1,
                        });
                        let _ = tx.send(Event::Cleaned(outcome));
                    });
                }
            }
            paint::REFRESH => self.network(true),
            paint::VERIFY => self.verify(),
            paint::CLOSE => self.close(),
            4 => self.open(true),
            5 => {
                self.overlay = !self.overlay;
                self.close();
                self.position(Instant::now());
            }
            6 => {
                self.anchor = DEFAULT_ANCHOR;
                self.overlay = true;
                self.position(Instant::now());
            }
            7 => unsafe {
                PostQuitMessage(0);
            },
            paint::LOG_DIR | paint::LOG_TODAY if !self.offline => {
                self.close();
                if !open_log(id == paint::LOG_TODAY) {
                    self.tray(Some(tr(
                        "日志暂时无法打开，请检查文件是否已生成及目录权限。",
                        "Cannot open the log. Check that the file exists and you have access.",
                    )));
                }
            }
            _ => {
                let before = self.view.appearance;
                if select_appearance(&mut self.view.appearance, id) {
                    let settings = self.view.appearance;
                    if before.language != settings.language {
                        settings.language.apply();
                        let title = wide(tr("Codex 连接助手", "Codex Link"));
                        unsafe {
                            SetWindowTextW(self.widget, title.as_ptr());
                            SetWindowTextW(self.panel, title.as_ptr());
                        }
                    }
                    if before.interval != settings.interval {
                        self.next_net = Instant::now();
                        self.next_ws = self.next_net;
                    }
                    if before.pause_logs != settings.pause_logs || before.vpn != settings.vpn {
                        if let Some(j) = &self.journal {
                            j.configure(!settings.pause_logs, settings.vpn);
                        }
                    }
                    self.update(None);
                    if !self.offline && self.view.appearance.save().is_err() {
                        self.tray(Some(tr(
                            "设置已生效，但无法保存。请检查本地目录权限。",
                            "Settings applied but could not be saved. Check folder permissions.",
                        )));
                    }
                }
            }
        }
    }

    unsafe fn message(&mut self, h: H, msg: u32, w: usize, l: isize) -> Option<isize> {
        let panel = h == self.panel;
        if msg == self.taskbar_msg && msg != 0 {
            self.shell = 0;
            self.tray_installed = false;
            self.next_scan = Instant::now();
            self.tray(None);
            return Some(0);
        }
        match msg {
            0x000f => paint::draw(
                h,
                if panel { self.detail_dpi } else { self.dpi },
                panel,
                &self.view,
            ),
            0x0014 => return Some(1),
            0x0113 if panel && w == 1 => self.tick(),
            0x0082 if h == self.widget => {
                self.widget = 0;
                return None;
            }
            0x001a | 0x031a | 0x007e | 0x02e0 => {
                self.view.dark = dark_mode();
                self.next_scan = Instant::now();
                self.update(None);
            }
            0x0010 => {
                if panel {
                    self.close()
                } else {
                    PostQuitMessage(0)
                }
            }
            0x0100 if w == 27 => self.close(),
            0x0006 if panel && w & 0xffff == 0 && self.pinned => self.close(),
            0x0201 if !panel && w & 8 != 0 => {
                self.close();
                self.drag = Some(cursor().x - rect(h).l);
                SetCapture(h);
            }
            0x0200 if !panel && self.drag.is_some() => {
                self.position(Instant::now());
            }
            0x0201 if panel => {
                self.pressed = self.hit(l);
                if self.pressed != 0 {
                    SetCapture(h);
                }
            }
            0x0202 if panel => {
                let id = self.hit(l);
                let pressed = std::mem::take(&mut self.pressed);
                ReleaseCapture();
                if id == 0 || pressed != id {
                    return Some(0);
                }
                if id == paint::VERIFY || id == paint::REFRESH {
                    self.pinned = true;
                    SetForegroundWindow(h);
                }
                self.action(id);
            }
            0x0202 if !panel => {
                if self.drag.take().is_some() {
                    ReleaseCapture();
                } else if !std::mem::take(&mut self.double_click) && w & 8 == 0 {
                    if visible(self.panel) && self.pinned {
                        self.close()
                    } else {
                        self.open(true)
                    }
                }
            }
            0x0203 if !panel => {
                self.double_click = true;
                self.close();
                self.network(true);
            }
            0x0200 if panel => {
                let hover = self.hit(l);
                if self.view.hover != hover {
                    self.view.hover = hover;
                    repaint(h);
                }
                if hover != 0 {
                    SetCursor(LoadCursorW(0, 32649));
                }
            }
            0x0205 => {
                PostMessageW(self.widget, MENU, 0, 0);
            }
            TRAY => match l as u32 {
                0x0202 => self.open(true),
                0x0205 => {
                    PostMessageW(self.widget, MENU, 0, 0);
                }
                _ => {}
            },
            OPEN => self.open(true),
            _ => return None,
        }
        Some(0)
    }
    fn hit(&self, l: isize) -> i32 {
        let p = Point {
            x: (l as i16 as i32) * 96 / self.detail_dpi,
            y: ((l >> 16) as i16 as i32) * 96 / self.detail_dpi,
        };
        paint::BUTTONS
            .iter()
            .find(|(_, r)| r.contains(p))
            .map(|(id, _)| *id)
            .unwrap_or(0)
    }
}

fn open_log(today: bool) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            owner: H,
            op: *const u16,
            file: *const u16,
            params: H,
            dir: H,
            show: i32,
        ) -> H;
    }
    let Some(dir) = journal::directory() else {
        return false;
    };
    let file = if today { journal::today(&dir) } else { dir };
    if !file.exists() {
        return false;
    }
    let path: Vec<_> = file.as_os_str().encode_wide().chain([0]).collect();
    unsafe { ShellExecuteW(0, wide("open").as_ptr(), path.as_ptr(), 0, 0, 1) > 32 }
}

fn access<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|state| state.try_borrow_mut().ok()?.as_mut().map(f))
}

fn select_appearance(a: &mut Appearance, id: i32) -> bool {
    if let Some(&(_, _, style)) = STYLES.iter().find(|item| item.0 == id) {
        a.style = style;
    } else if let Some(&(_, _, theme)) = THEMES.iter().find(|item| item.0 == id) {
        a.theme = theme;
    } else if let Some(&(_, interval)) = INTERVALS.iter().find(|item| item.0 == id) {
        a.interval = interval;
    } else if let Some(language) = language_choice(id) {
        a.language = language;
    } else if id == VPN {
        a.vpn = !a.vpn;
    } else if id == LOGGING {
        a.pause_logs = !a.pause_logs;
    } else {
        return false;
    }
    true
}

unsafe fn frequency_menu(a: Appearance) -> H {
    let m = CreatePopupMenu();
    for (id, interval) in INTERVALS {
        let flags = if interval == a.interval { 8 } else { 0 };
        AppendMenuW(m, flags, id as usize, wide(interval.label()).as_ptr());
    }
    m
}

unsafe fn appearance_menu(a: Appearance) -> H {
    let m = CreatePopupMenu();
    for (id, label, style) in STYLES {
        let flags = if a.style == style { 8 } else { 0 };
        AppendMenuW(m, flags, id as usize, wide(localized(label)).as_ptr());
    }
    AppendMenuW(m, 0x800, 0, null());
    for (id, label, theme) in THEMES {
        let flags = if a.theme == theme { 8 } else { 0 };
        AppendMenuW(m, flags, id as usize, wide(localized(label)).as_ptr());
    }
    m
}

unsafe extern "system" fn wnd_proc(h: H, msg: u32, w: usize, l: isize) -> isize {
    // Do not keep a mutable reference across a modal menu's nested message loop.
    if msg == MENU {
        let Some((enabled, appearance)) = access(|app| {
            app.close();
            app.in_menu = true;
            (app.overlay, app.view.appearance)
        }) else {
            return 0;
        };
        let m = CreatePopupMenu();
        for (id, label) in [
            (4, tr("连接详情", "Connection details")),
            (1, tr("重新检测", "Check again")),
            (11, tr("自动检测频率", "Check interval")),
            (
                VPN,
                tr(
                    "读取 GlobalProtect 状态与日志",
                    "Read GlobalProtect status and logs",
                ),
            ),
            (LOGGING, tr("写入本地日志", "Enable local logging")),
            (RETENTION, tr("日志保留", "Log retention")),
            (paint::LOG_TODAY, tr("查看今日日志", "View today's log")),
            (paint::LOG_DIR, tr("打开日志目录", "Open log folder")),
            (0, ""),
            (10, tr("外观", "Appearance")),
            (LANGUAGE, "语言 / Language"),
            (5, tr("任务栏显示", "Show on taskbar")),
            (6, tr("恢复默认位置", "Reset position")),
            (0, ""),
            (7, tr("退出 Codex Link", "Exit Codex Link")),
        ] {
            let (flags, item) = match id {
                0 => (0x800, 0),
                LANGUAGE => (0x10, language_menu(appearance.language) as usize),
                RETENTION => (0x10, retention_menu(appearance.retention) as usize),
                10 => (0x10, appearance_menu(appearance) as usize),
                11 => (0x10, frequency_menu(appearance) as usize),
                VPN if appearance.vpn => (8, id as usize),
                LOGGING if !appearance.pause_logs => (8, id as usize),
                5 if enabled => (8, id as usize),
                _ => (0, id as usize),
            };
            AppendMenuW(m, flags, item, wide(label).as_ptr());
        }
        let p = cursor();
        SetForegroundWindow(h);
        let id = TrackPopupMenu(m, 0x100 | 2 | 0x20, p.x, p.y, 0, h, null());
        DestroyMenu(m);
        let id = if confirm_cleanup(h, id, appearance.retention) {
            id
        } else {
            0
        };
        PostMessageW(h, 0, 0, 0);
        access(|a| {
            a.in_menu = false;
            a.action(id)
        });
        return 0;
    }
    access(|a| a.message(h, msg, w, l))
        .flatten()
        .unwrap_or_else(|| DefWindowProcW(h, msg, w, l))
}

unsafe fn create(class: &str, panel: bool) -> H {
    let instance = GetModuleHandleW(null());
    let name = wide(class);
    let cls = Class {
        style: 8,
        proc: wnd_proc,
        cls: 0,
        wnd: 0,
        instance,
        icon: 0,
        cursor: LoadCursorW(0, if panel { 32512 } else { 32649 }),
        bg: 0,
        menu: null(),
        name: name.as_ptr(),
    };
    RegisterClassW(&cls);
    let ex = 0x00080000 | 0x00000080 | 0x00000008 | if panel { 0 } else { 0x08000000 };
    let hwnd = CreateWindowExW(
        ex,
        name.as_ptr(),
        wide(tr("Codex 连接助手", "Codex Link")).as_ptr(),
        0x80000000,
        0,
        0,
        1,
        1,
        0,
        0,
        instance,
        0,
    );
    if hwnd != 0 {
        SetLayeredWindowAttributes(hwnd, paint::KEY, 255, 1);
    }
    hwnd
}
unsafe fn start(offline: bool) -> Option<(H, H)> {
    SetProcessDpiAwarenessContext(-4);
    let appearance = if offline {
        Appearance::default()
    } else {
        Appearance::load()
    };
    appearance.language.apply();
    let widget = create(WIDGET, false);
    let panel = create(PANEL, true);
    if widget == 0 || panel == 0 {
        return None;
    }
    let mut app = App::new(widget, panel, offline, appearance);
    app.tray(None);
    APP.with(|a| *a.borrow_mut() = Some(app));
    if SetTimer(panel, 1, 250, 0) == 0 {
        finish(widget, panel);
        return None;
    }
    access(|a| a.tick());
    Some((widget, panel))
}
unsafe fn finish(widget: H, panel: H) {
    let widget = access(|a| a.widget).unwrap_or(widget);
    Shell_NotifyIconW(2, &Tray::new(widget));
    APP.with(|a| a.borrow_mut().take());
    DestroyWindow(panel);
    DestroyWindow(widget);
}
pub fn run() {
    unsafe {
        let mutex = CreateMutexW(0, 0, wide(r"Local\CodexLink.Network.Monitor.v1").as_ptr());
        if mutex != 0 && GetLastError() == 183 {
            let other = FindWindowW(wide(WIDGET).as_ptr(), null());
            if other != 0 {
                PostMessageW(other, OPEN, 0, 0);
            } else if FindWindowW(wide("CodexLink.Network.Monitor.v1").as_ptr(), null()) != 0 {
                Appearance::load().language.apply();
                MessageBoxW(0,wide(tr("旧版 Codex Link 正在运行。请先右键单击旧版悬窗或托盘图标，选择“退出 Codex Link”，再打开新版。", "An older version is running. Exit it from the widget or tray menu before opening Codex Link.")).as_ptr(),wide(crate::VERSION_LABEL).as_ptr(),64);
            }
            CloseHandle(mutex);
            return;
        }
        if let Some((widget, panel)) = start(false) {
            let mut msg = Msg::default();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            finish(widget, panel);
        } else {
            MessageBoxW(
                0,
                wide(tr(
                    "无法创建任务栏窗口",
                    "Could not create the taskbar window.",
                ))
                .as_ptr(),
                wide("Codex Link").as_ptr(),
                16,
            );
        }
        if mutex != 0 {
            CloseHandle(mutex);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::Sample;
    #[link(name = "user32")]
    extern "system" {
        fn PeekMessageW(msg: *mut Msg, h: H, a: u32, b: u32, remove: u32) -> i32;
        fn GetMenuState(menu: H, id: u32, flags: u32) -> u32;
    }

    #[test]
    fn monitoring_choices_are_independent() {
        let mut a = Appearance::default();
        for (id, interval) in INTERVALS {
            assert!(select_appearance(&mut a, id));
            assert_eq!(a.interval, interval);
        }
        assert!(a.interval.period().is_none());
        assert!(select_appearance(&mut a, VPN));
        assert!(select_appearance(&mut a, LOGGING));
        assert!(select_appearance(&mut a, LANG_EN));
        assert_eq!(a.language, Language::English);
        assert!(a.vpn && a.pause_logs && a.interval.period().is_none());
        assert!(select_appearance(&mut a, LANG_ZH));
        assert_eq!(a.language, Language::Chinese);
        assert!(select_appearance(&mut a, 40));
        assert!(a.interval.period().is_some());
    }

    #[test]
    fn appearance_choices_are_independent_and_checked() {
        let mut a = Appearance::default();
        assert!(!select_appearance(&mut a, 0));
        for (theme_id, _, theme) in THEMES {
            let previous = a.style;
            assert!(select_appearance(&mut a, theme_id));
            assert_eq!(a.style, previous);
            for (style_id, _, style) in STYLES {
                assert!(select_appearance(&mut a, style_id));
                assert_eq!(
                    a,
                    Appearance {
                        style,
                        theme,
                        ..Default::default()
                    }
                );
                unsafe {
                    let menu = appearance_menu(a);
                    assert_ne!(menu, 0);
                    for id in STYLES.map(|s| s.0).into_iter().chain(THEMES.map(|t| t.0)) {
                        let state = GetMenuState(menu, id as u32, 0);
                        assert_ne!(state, u32::MAX);
                        assert_eq!(state & 8 != 0, id == style_id || id == theme_id);
                    }
                    DestroyMenu(menu);
                }
            }
        }
    }

    fn pump(ms: u64) {
        let start = Instant::now();
        let mut msg = Msg::default();
        while start.elapsed() < Duration::from_millis(ms) {
            unsafe {
                while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn check_window(h: H) {
        let r = rect(h);
        assert!(visible(h));
        let pt = Point {
            x: r.l + r.w() / 2,
            y: r.t + r.h() / 2,
        };
        assert_eq!(
            unsafe { WindowFromPoint(pt) },
            h,
            "window covered at {pt:?}"
        );
        println!("WINDOW {} {} {} {}", r.l, r.t, r.w(), r.h());
        pump(650);
    }

    #[test]
    #[ignore = "Interactive Windows desktop only, simulated data, no network"]
    fn desktop_smoke() {
        let (w, p) = unsafe { start(true).unwrap() };
        access(|a| {
            a.anchor = 400;
            a.view.report = journal::Report {
                ready: true,
                logging: true,
                link: crate::link::Link {
                    medium: "Wi-Fi + 有线",
                    band: "约 2.4 GHz",
                    signal: Some(96),
                    ..Default::default()
                },
                gp: crate::gateway::Status {
                    tunnel: "已连接",
                    protocol: "IPSec",
                    log_readable: true,
                },
            };
            for ms in [
                321, 286, 385, 298, 423, 566, 401, 369, 390, 355, 275, 346, 288, 348, 450, 425,
                379, 341, 298, 326,
            ] {
                a.view.history.push(Sample {
                    when: Instant::now(),
                    ms,
                    result: Ok(200),
                });
            }
            a.view.ws = Some(Sample {
                when: Instant::now(),
                ms: 680,
                result: Ok(200),
            });
            a.view.dialogue = Some((
                dialog::Outcome::Ok,
                Duration::from_millis(12357),
                Instant::now(),
            ));
            a.update(None);
        });
        pump(1200);
        access(|a| {
            a.action(WEEK);
            assert_eq!(a.view.appearance.retention, Retention::Week);
            a.action(MONTH);
            assert_eq!(a.view.appearance.retention, Retention::Month);
            a.action(KEEP);
            a.action(LANG_EN);
            assert!(crate::i18n::english());
            assert_eq!(a.view.appearance.language, Language::English);
        })
        .unwrap();
        pump(200);
        check_window(w);
        access(|a| {
            a.action(LANG_ZH);
            assert!(!crate::i18n::english());
        })
        .unwrap();
        let geometry = rect(w);
        for (style_id, _, style) in STYLES {
            for (theme_id, _, theme) in THEMES {
                access(|a| {
                    let panel_dark = a.view.dark;
                    a.action(style_id);
                    a.action(theme_id);
                    assert_eq!(
                        a.view.appearance,
                        Appearance {
                            style,
                            theme,
                            ..Default::default()
                        }
                    );
                    assert_eq!(a.view.dark, panel_dark);
                    assert_eq!(a.view.history.0.len(), 20);
                })
                .unwrap();
                pump(100);
                assert!(visible(w));
                assert_eq!(rect(w), geometry);
            }
        }
        unsafe {
            PostMessageW(w, 0x0202, 0, 0);
        }
        pump(160);
        check_window(p);
        access(|a| {
            assert!(a.tray_installed);
            assert_eq!(
                a.hit(((px(459, a.detail_dpi) as isize) << 16) | px(210, a.detail_dpi) as isize),
                paint::VERIFY
            );
            assert_eq!(
                a.hit(((px(530, a.detail_dpi) as isize) << 16) | px(270, a.detail_dpi) as isize),
                paint::LOG_DIR
            );
            a.action(paint::CLOSE);
            assert!(!visible(p));
            a.action(5);
            assert!(!visible(w));
            a.action(5);
            assert!(visible(w));
            a.view.history.0.clear();
            a.view.dialogue = None;
            a.view.history.push(Sample {
                when: Instant::now(),
                ms: 1040,
                result: Ok(200),
            });
            a.update(None);
        });
        pump(150);
        check_window(w);
        access(|a| {
            a.view.dark = true;
            for _ in 0..3 {
                a.view.history.push(Sample {
                    when: Instant::now(),
                    ms: 6500,
                    result: Err(12002),
                });
            }
            a.update(None);
        });
        pump(150);
        check_window(w);
        // Simulate losing only our own popup. Do not restart Explorer.
        let slot = rect(w);
        assert!(taskbar::in_bar(rect(taskbar::handle()), slot));
        unsafe {
            assert_eq!(GetWindow(w, 4), taskbar::handle());
            assert_ne!(DestroyWindow(w), 0);
        }
        pump(1400);
        let replacement = access(|a| a.widget).unwrap();
        assert_ne!(replacement, 0);
        assert_eq!(rect(replacement), slot);
        assert_eq!(unsafe { GetWindow(replacement, 4) }, taskbar::handle());
        check_window(replacement);
        unsafe {
            finish(w, p);
        }
    }
}
