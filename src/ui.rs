use crate::i18n::{label as localized, tr, Language};
use crate::{
    appearance::{Appearance, Interval, Style, Theme},
    dialog,
    journal::{self, Event as Log, Journal},
    paint::{self, View},
    probe,
    providers::{Comparison, Provider, ALL},
    quality::{Level, WINDOW},
    taskbar,
    win::*,
};
use crate::{docking, placement::Prefs};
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

const DIAGNOSTICS: i32 = 87;
const AUTO_FIT: i32 = 88;
const STARTUP: i32 = 89;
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
const WIDGET: &str = docking::CODEX;
const PANEL: &str = "CodexLink.Network.Details.v1";
const INTERVAL: Duration = Duration::from_secs(3);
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
const GEO: i32 = 46;
const LOG_REGION: i32 = 47;
#[derive(Clone, Copy, PartialEq)]
enum Trigger {
    Scheduled,
    Manual,
    Compare,
}

enum Event {
    Cleaned(Outcome),
    Http(Provider, probe::Measurement),
    Ws(probe::Measurement),
    Location(u64, Option<crate::geo::Place>),
    Layout(u32, Vec<Rect>),
    Dialogue(Provider, dialog::Outcome, Duration, SystemTime),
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
    scan_started: Option<Instant>,
    generation: u32,
    fallback: taskbar::Fallback,
    display: taskbar::Display,
    tray_installed: bool,
    drag: Option<docking::Drag>,
    pending: Option<Point>,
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

        let mut location = crate::geo::Lookup::default();
        location.reset(
            now,
            appearance.geo && appearance.interval.period().is_some(),
            false,
        );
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
                location,
                ..View::default()
            },
            dpi: 96,
            buttons: vec![],
            shell: 0,
            taskbar_msg: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
            next_net: now,
            next_scan: now,
            next_ws: now,
            scan_started: None,
            generation: 0,
            fallback: Default::default(),
            display: Default::default(),
            tray_installed: false,
            drag: None,
            pending: None,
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
        let level = self.view.active().history.summary().level;
        let mut d = Tray::new(self.widget);
        d.flags = 1 | 2 | 4; // callback, icon, tooltip
        d.icon = icon(level, self.view.dark);
        d.msg = TRAY;
        copy_text(&mut d.tip, &self.view.tip());
        if let Some(msg) = notice {
            d.flags |= 16;
            d.info_flags = 1 | 0x10;
            copy_text(&mut d.title, tr("AI 连接助手", "AI Link Check"));
            copy_text(&mut d.info, msg);
        }
        unsafe {
            let ok = Shell_NotifyIconW(u32::from(self.tray_installed), &d) != 0;
            self.tray_installed = ok || (self.tray_installed && Shell_NotifyIconW(0, &d) != 0);
            DestroyIcon(d.icon);
        }
    }

    fn update(&mut self, notice: Option<&str>) {
        if self.offline && self.widget == 0 {
            return;
        }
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

    fn reset_location(&mut self, changed: bool) {
        let a = self.view.appearance;
        self.view.location.reset(
            Instant::now(),
            a.geo && a.interval.period().is_some(),
            changed,
        );
    }

    fn check_location(&mut self, manual: bool) {
        let a = self.view.appearance;
        if self.offline || !a.geo || (!manual && a.interval.period().is_none()) {
            return;
        }
        let Some(ticket) = self.view.location.start(Instant::now(), manual) else {
            return;
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Location(ticket, probe::exit_location()));
        });
        self.update(None);
    }

    fn log_for(&self, p: Provider, event: Log) {
        let a = self.view.appearance;
        let region = if a.geo && a.log_region {
            self.view.location.region()
        } else {
            None
        };
        self.log(event.target(p, region));
    }

    fn select_target(&mut self, p: Provider) {
        self.view.comparison = None;
        if p == self.view.appearance.provider {
            return;
        }
        self.view.appearance.provider = p;
        self.view.hover = 0;
        self.next_net = Instant::now();
        self.save();
        self.log_for(p, Log::new("切换平台", "手动选择"));
        if let Some(period) = self.view.appearance.interval.period() {
            if self.view.active().probing {
                self.next_net += period;
            } else {
                self.network(false);
            }
        }
        self.update(None);
    }

    fn compare(&mut self) {
        if self.offline
            || self
                .view
                .comparison
                .as_ref()
                .is_some_and(Comparison::pending)
        {
            return;
        }
        self.view.comparison = Some(Comparison::default());
        self.view.hover = 0;
        self.check_location(true);
        for target in ALL {
            self.request(target, Trigger::Compare);
        }
        if !visible(self.panel) {
            self.open(true);
        }
        self.update(None);
    }

    fn network(&mut self, manual: bool) {
        if manual {
            self.check_location(true);
        }
        let trigger = if manual {
            Trigger::Manual
        } else {
            Trigger::Scheduled
        };
        self.request(self.view.appearance.provider, trigger);
    }

    fn request(&mut self, p: Provider, trigger: Trigger) {
        let state = &mut self.view.monitors[p.index()];
        if self.offline || state.probing {
            return;
        }
        let now = Instant::now();
        if trigger == Trigger::Manual
            && state
                .last_started
                .is_some_and(|s| s.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        let ws = p == Provider::Codex
            && !state.ws_busy
            && trigger != Trigger::Compare
            && (trigger == Trigger::Manual || now >= self.next_ws);
        state.probing = true;
        state.last_started = Some(now);
        if p == self.view.appearance.provider && trigger != Trigger::Compare {
            if let Some(period) = self.view.appearance.interval.period() {
                self.next_net = now + period;
            }
        }
        if ws {
            state.ws_busy = true;
            self.next_ws = now + WINDOW;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Http(p, probe::measure(p, false)));
            if ws {
                let _ = tx.send(Event::Ws(probe::measure(p, true)));
            }
        });
        repaint(self.panel);
        repaint(self.widget);
    }

    fn verify(&mut self) {
        if self.offline || self.view.active().verifying || self.view.comparison.is_some() {
            return;
        }
        let p = self.view.appearance.provider;
        self.view.active_mut().verifying = true;
        self.view.active_mut().dialogue = None;
        self.log_for(p, Log::new("对话验证开始", "手动触发"));
        let tx = self.tx.clone();
        thread::spawn(move || {
            let now = Instant::now();
            let result = p.verify();
            let _ = tx.send(Event::Dialogue(p, result, now.elapsed(), SystemTime::now()));
        });
        self.update(None);
    }

    fn receive(&mut self) {
        if let Some(report) = self.journal.as_ref().and_then(Journal::latest) {
            let changed = self.view.appearance.geo
                && self.view.report.ready
                && report.network_revision != self.view.report.network_revision;
            self.view.report = report;
            if changed {
                self.reset_location(true);
                self.update(None);
            } else {
                repaint(self.panel);
            }
        }
        while let Ok(event) = self.rx.try_recv() {
            let mut notice = None;
            match event {
                Event::Cleaned(result) => {
                    self.tray(Some(&cleanup_notice(result)));
                    continue;
                }
                Event::Layout(generation, buttons) => {
                    self.scan_started = None;
                    if generation == self.generation {
                        if !buttons.is_empty() {
                            self.fallback = Default::default();
                        }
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
                Event::Location(ticket, place) => {
                    self.view.location.finish(ticket, place);
                }
                Event::Http(p, reading) => {
                    let sample = reading.sample;
                    if let Some(batch) = self.view.comparison.as_mut() {
                        batch.record(p, sample);
                    }
                    let active = p == self.view.appearance.provider;
                    let state = &mut self.view.monitors[p.index()];
                    state.probing = false;
                    let previous = state.history.summary();
                    let down = previous.level == Level::Down;
                    state.history.push(sample);
                    let current = state.history.summary();
                    if active
                        && self.view.appearance.geo
                        && self.view.appearance.interval.period().is_some()
                        && sample.success()
                        && previous.failed > 0
                        && !self.view.location.recently_started(Instant::now())
                    {
                        self.reset_location(true);
                    }
                    let changed = previous.title != current.title;
                    let title = current.title;
                    if active && !down && current.level == Level::Down {
                        notice = Some(tr(
                            "连续 3 次连接失败，请检查网络和代理。",
                            "Three checks failed. Check your network and proxy.",
                        ));
                    } else if active && down && sample.success() {
                        notice = Some(tr("网络连接已恢复。", "Site is reachable again."));
                    }
                    self.log_for(p, Log::measurement(&reading, Some(current)));
                    if changed {
                        self.log_for(p, Log::new("网络状态变化", title));
                    }
                }
                Event::Ws(reading) => {
                    self.log_for(Provider::Codex, Log::measurement(&reading, None));
                    let state = &mut self.view.monitors[Provider::Codex.index()];
                    state.ws = Some(reading.sample);
                    state.ws_busy = false;
                }
                Event::Dialogue(p, status, elapsed, finished) => {
                    self.log_for(p, Log::dialogue(status, elapsed, finished));
                    let state = &mut self.view.monitors[p.index()];
                    state.dialogue = Some((status, elapsed, Instant::now()));
                    state.verifying = false;
                    if !visible(self.panel) && p == self.view.appearance.provider {
                        notice = Some(localized(status.label()));
                    }
                }
            }
            let tagged =
                notice.map(|s| format!("{} · {}", self.view.appearance.provider.name(), s));
            self.update(tagged.as_deref());
        }
    }

    fn rescan(&mut self, now: Instant) {
        self.generation = self.generation.wrapping_add(1);
        self.buttons.clear();
        self.fallback = Default::default();
        self.layout_grace = Default::default();
        self.next_scan = now;
    }

    fn protect_widget(&mut self) {
        if self.widget != 0 {
            exclude_from_peek(self.widget);
            self.foreground.reset_z_order();
        }
    }

    fn position(&mut self, now: Instant) {
        use taskbar::State;
        let (shell, bar, dpi) = match taskbar::geometry(&mut self.foreground) {
            Ok(layout) => layout,
            Err(reason) => {
                self.clear_edit();
                docking::forget(self.widget);
                self.display.set(
                    if !self.view.appearance.hidden {
                        reason
                    } else {
                        State::Disabled
                    },
                    None,
                    false,
                );
                if visible(self.widget) {
                    hide(self.widget);
                }
                self.visibility(self.display.state.label().0);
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
            // First attachment, a replacement widget and TaskbarCreated all
            // pass here before the widget is shown.
            self.protect_widget();
        }
        if layout_changed {
            self.clear_edit();
            self.rescan(now);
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
        let enabled = !self.view.appearance.hidden;
        let locked = if enabled && self.drag.is_none() {
            self.foreground.locked_slot(now, bar, self.last_position)
        } else {
            None
        };
        // A stuck accessibility provider must not block native fallback
        // or spawn a new worker on every timer tick.
        if self
            .scan_started
            .is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(2))
        {
            self.buttons.clear();
        }
        let scan = locked.is_none() && now >= self.next_scan && self.scan_started.is_none();
        if scan {
            self.scan_started = Some(now);
            let generation = self.generation;
            self.next_scan = now + INTERVAL;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let _ = tx.send(Event::Layout(generation, taskbar::controls(shell, bar)));
            });
            if !self.tray_installed {
                self.tray(None);
            }
        }
        let prefs = self.view.appearance.placement;
        let edit = self.drag.as_mut().map(|d| d.update(bar, dpi, prefs.snap));
        let neighbors = docking::neighbors(self.widget, enabled, bar, prefs, edit);
        let missing = enabled && self.buttons.is_empty() && locked.is_none();
        let grace = self.layout_grace.retain(now, missing);
        let target = if !enabled {
            self.display.set(State::Disabled, None, false);
            None
        } else if locked.is_some() {
            locked
        } else if grace {
            if self.last_position.is_none() {
                self.display.set(State::Waiting, None, false);
            }
            self.last_position.filter(|&r| taskbar::in_bar(bar, r))
        } else {
            let plan = if missing {
                self.fallback
                    .locate(now, shell, self.widget, bar, dpi, neighbors.request)
            } else {
                taskbar::plan(bar, dpi, &self.buttons, neighbors.request)
            };
            let state = match (plan.slot, missing) {
                (Some(_), _) => State::Visible,
                (None, true) => State::Unknown,
                (None, false) => State::Crowded,
            };
            self.display.set(state, plan.gap, missing);
            plan.slot
        };
        let target = if let Some(drag) = &mut self.drag {
            let candidate = if grace { None } else { target };
            let state = drag.preview(candidate, dpi, prefs);
            if self.view.edit != state {
                self.view.edit = state;
                repaint(self.widget);
            }
            // Keep the outline on the last safe slot if the pointer is over a button.
            candidate.or_else(|| {
                self.last_position.filter(|r| {
                    self.buttons.iter().all(|b| docking::separate(*r, *b))
                        && neighbors
                            .actual
                            .is_none_or(|peer| docking::separate(*r, peer))
                })
            })
        } else {
            // The peer is being edited or has not yet reached its computed slot.
            // Avoid drawing on top of it while its own timer catches up.
            let safe = |r: &Rect| {
                neighbors
                    .actual
                    .is_none_or(|other| docking::separate(*r, other))
            };
            if enabled
                && neighbors.frozen
                && self.last_position.is_some_and(|r| {
                    taskbar::in_bar(bar, r) && self.buttons.iter().all(|b| docking::separate(r, *b))
                })
            {
                self.last_position.filter(safe)
            } else {
                target.filter(safe)
            }
        };
        if target.is_none() && self.drag.is_some() {
            self.clear_edit();
            docking::forget(self.widget);
        }
        if let Some(r) = target {
            if self.last_position != Some(r) || !visible(self.widget) {
                place(self.widget, r);
                if self.last_position != Some(r) {
                    repaint(self.widget);
                }
            } else if self.foreground.check_z_order(now, scan) {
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
                    repaint(self.widget);
                }
            }
        } else if visible(self.widget) {
            hide(self.widget);
        }
        if target.is_some() {
            self.display.state = if visible(self.widget) {
                State::Visible
            } else {
                State::Failed
            };
        }
        if !cfg!(test) && !self.in_menu && self.drag.is_none() && self.display.should_notify(now) {
            self.tray(Some(tr(
                "仅显示托盘图标。右键选择「任务栏显示诊断」查看原因并自动适配。",
                "Tray icon only. Right-click it and select Taskbar diagnostics to check and fit the widget.",
            )));
        }
        self.visibility(self.display.state.label().0);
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
        let y = if bar.t == 0 && bar.h() > 0 {
            (bar.b + margin).min((screen_h - h - margin).max(margin))
        } else {
            (bottom - margin - h).max(margin)
        };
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
        self.view.comparison = None;
        self.pressed = 0;
        if visible(self.panel) {
            hide(self.panel);
        }
        self.pinned = false;
        self.leave_at = None;
        self.hover_at = None;
    }

    fn hover(&mut self, now: Instant) {
        if self.in_menu || self.foreground.popup || self.pending.is_some() || self.drag.is_some() {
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
            let old = self.view.active().history.0.len();
            for monitor in &mut self.view.monitors {
                monitor.history.prune(now);
            }
            if self.view.active().history.0.len() != old {
                self.update(None);
            }
            if now >= self.next_net && self.view.appearance.interval.period().is_some() {
                self.network(false);
            }
            self.check_location(false);
        }
        self.position(now);
        self.hover(now);
    }

    fn save(&mut self) {
        if !self.offline && self.view.appearance.save().is_err() {
            self.tray(Some(tr(
                "设置已生效，但无法保存。请检查本地目录权限。",
                "Settings applied but could not be saved. Check folder permissions.",
            )));
        }
    }

    fn clear_edit(&mut self) {
        let captured = self.pending.take().is_some() || self.drag.is_some_and(|d| d.down);
        self.drag = None;
        if self.view.edit != 0 {
            self.view.edit = 0;
            repaint(self.widget);
        }
        if captured {
            self.double_click = true;
            unsafe {
                ReleaseCapture();
            }
        }
    }

    fn end_adjust(&mut self, commit: bool) {
        let drag = self.drag;
        self.clear_edit();
        if commit && drag.is_some_and(|d| d.moved) {
            if let Some(slot) = drag.and_then(|d| d.valid) {
                self.view.appearance.placement.remember(self.last_bar, slot);
                self.save();
            }
        }
        self.position(Instant::now());
    }

    fn begin_adjust(&mut self, start: Option<Point>) {
        let Some(slot) = self.last_position else {
            return;
        };
        self.pending = None;
        self.close();
        self.drag = Some(docking::Drag::new(slot, start));
        unsafe {
            SetForegroundWindow(self.widget);
            if start.is_some() {
                SetCapture(self.widget);
            }
        }
        self.position(Instant::now());
    }

    fn layout_action(&mut self, id: i32) {
        let was_enabled = !self.view.appearance.hidden;
        self.clear_edit();
        self.close();
        match id {
            5 => self.view.appearance.hidden = !self.view.appearance.hidden,
            6 => {
                let p = &mut self.view.appearance.placement;
                p.dock = crate::placement::FREE;
                p.anchor = Prefs::default().anchor;
                p.span = 0;
                self.view.appearance.hidden = false;
            }
            AUTO_FIT => {
                self.rescan(Instant::now());
                let p = &mut self.view.appearance.placement;
                p.size = 0;
                p.anchor = Prefs::default().anchor;
                p.span = 0;
                p.dock = crate::placement::AUTO;
                p.avoid = true;
                p.priority = 0;
                self.view.appearance.hidden = false;
            }
            docking::ADJUST => self.view.appearance.hidden = false,
            _ => {
                let prefs = &mut self.view.appearance.placement;
                if id == 40033
                    && prefs.avoid
                    && prefs.dock == crate::placement::FREE
                    && prefs.span == 0
                {
                    if let Some(slot) = self.last_position {
                        prefs.remember(self.last_bar, slot);
                    }
                }
                docking::apply(prefs, id);
                if id == docking::RESET {
                    self.view.appearance.hidden = false;
                }
            }
        }
        if id != docking::ADJUST || !was_enabled {
            self.save();
        }
        self.position(Instant::now());
        if id == docking::ADJUST && self.last_position.is_some() {
            self.begin_adjust(None);
        }
    }

    fn diagnostics(&self) -> String {
        let hwnd = taskbar::handle();
        let (bar, _, dpi) = taskbar::bounds(hwnd);
        let slot = self
            .last_position
            .filter(|_| visible(self.widget))
            .map(|_| rect(self.widget));
        let blocked = slot.is_some_and(|r| unsafe {
            WindowFromPoint(Point {
                x: r.l + r.w() / 2,
                y: r.t + r.h() / 2,
            }) != self.widget
        });
        self.display.message(bar, dpi, slot, blocked)
    }

    fn action(&mut self, id: i32) {
        if let Some(target) = paint::target(id) {
            self.select_target(target);
            return;
        }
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
            paint::COMPARE => self.compare(),
            paint::BACK => {
                self.view.comparison = None;
                self.view.hover = 0;
                repaint(self.panel);
            }
            paint::REFRESH => self.network(true),
            paint::VERIFY => self.verify(),
            paint::CLOSE => self.close(),
            4 => self.open(true),
            5 | 6 | AUTO_FIT | docking::FIRST..=docking::LAST => self.layout_action(id),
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
                        let title = wide(tr("AI 连接助手", "AI Link Check"));
                        unsafe {
                            SetWindowTextW(self.widget, title.as_ptr());
                            SetWindowTextW(self.panel, title.as_ptr());
                        }
                    }
                    if before.interval != settings.interval {
                        self.next_net = Instant::now();
                        self.next_ws = self.next_net;
                    }
                    if before.geo != settings.geo
                        || before.interval.period().is_some()
                            != settings.interval.period().is_some()
                    {
                        self.reset_location(false);
                    }
                    if before.pause_logs != settings.pause_logs || before.vpn != settings.vpn {
                        if let Some(j) = &self.journal {
                            j.configure(!settings.pause_logs, settings.vpn);
                        }
                    }
                    self.update(None);
                    self.save();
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
                docking::forget(h);
                self.clear_edit();
                self.widget = 0;
                return None;
            }
            WM_DWMCOMPOSITIONCHANGED if h == self.widget => {
                self.protect_widget();
                repaint(h);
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
            0x0100 if self.drag.is_some() && matches!(w, 13 | 27 | 37 | 39) => {
                if w == 13 || w == 27 {
                    self.end_adjust(w == 13)
                } else if let Some(d) = &mut self.drag {
                    if !d.down {
                        d.step(if w == 37 { -1 } else { 1 }, self.last_bar);
                        self.position(Instant::now());
                    }
                }
            }
            0x0100 if w == 27 => self.close(),
            0x0006 if panel && w & 0xffff == 0 && self.pinned => self.close(),
            0x0201 if !panel => {
                self.double_click = false;
                if w & 8 != 0 || self.drag.is_some() {
                    self.begin_adjust(Some(cursor()));
                } else if !self.view.appearance.placement.locked {
                    self.pending = Some(cursor());
                    SetCapture(h);
                }
            }
            0x0200 if !panel => {
                if let Some(p) = self.pending {
                    let q = cursor();
                    if (q.x - p.x).abs().max((q.y - p.y).abs()) >= px(4, self.dpi) {
                        self.begin_adjust(Some(p));
                    }
                } else if self.drag.is_some_and(|d| d.down) {
                    self.position(Instant::now());
                }
            }
            0x0215 | 0x001f | 0x0008
                if !panel && (self.drag.is_some() || self.pending.is_some()) =>
            {
                self.end_adjust(false);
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
                if matches!(
                    id,
                    paint::VERIFY | paint::REFRESH | paint::COMPARE | paint::BACK
                ) || paint::target(id).is_some()
                {
                    self.pinned = true;

                    SetForegroundWindow(h);
                }
                self.action(id);
            }
            0x0202 if !panel => {
                if self.pending.take().is_some() {
                    ReleaseCapture();
                }
                if self.drag.is_some() {
                    self.position(Instant::now());
                    if self.drag.is_some() {
                        self.end_adjust(true);
                    }
                } else if !std::mem::take(&mut self.double_click) && w & 8 == 0 {
                    if visible(self.panel) && self.pinned {
                        self.close()
                    } else {
                        self.open(true)
                    }
                }
            }
            0x0203 if !panel && (w & 8 != 0 || self.drag.is_some()) => {
                self.begin_adjust(Some(cursor()))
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
                if self.drag.is_some() {
                    self.end_adjust(false);
                }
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
        paint::hit(p, self.view.comparison.is_some())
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
    } else if id == GEO {
        a.geo = !a.geo;
        if !a.geo {
            a.log_region = false;
        }
    } else if id == LOG_REGION && a.geo {
        a.log_region = !a.log_region;
    } else if id == VPN {
        a.vpn = !a.vpn;
    } else if id == LOGGING {
        a.pause_logs = !a.pause_logs;
    } else {
        return false;
    }
    true
}

unsafe fn target_menu(current: Provider) -> H {
    let m = CreatePopupMenu();
    for p in ALL {
        AppendMenuW(
            m,
            if p == current { 8 } else { 0 },
            (paint::TAB + p.index() as i32) as usize,
            wide(p.name()).as_ptr(),
        );
    }
    m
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
            (!app.view.appearance.hidden, app.view.appearance)
        }) else {
            return 0;
        };
        let (startup_status, startup_label) = crate::startup::menu();
        let m = CreatePopupMenu();
        for (id, label) in [
            (4, tr("连接详情", "Connection details")),
            (paint::TARGET_MENU, tr("检测目标", "Monitor")),
            (1, tr("重新检测", "Check again")),
            (paint::COMPARE, tr("全平台检测", "Check all platforms")),
            (11, tr("自动检测频率", "Check interval")),
            (
                GEO,
                tr("显示网络出口位置（IP.SB）", "Show exit location (IP.SB)"),
            ),
            (
                VPN,
                tr(
                    "读取 GlobalProtect 状态与日志",
                    "Read GlobalProtect status and logs",
                ),
            ),
            (LOGGING, tr("写入本地日志", "Enable local logging")),
            (
                LOG_REGION,
                tr("日志记录出口地区代码", "Log exit country code"),
            ),
            (RETENTION, tr("日志保留", "Log retention")),
            (paint::LOG_TODAY, tr("查看今日日志", "View today's log")),
            (paint::LOG_DIR, tr("打开日志目录", "Open log folder")),
            (0, ""),
            (10, tr("外观", "Appearance")),
            (LANGUAGE, "语言 / Language"),
            (STARTUP, startup_label),
            (5, tr("任务栏显示", "Show on taskbar")),
            (DIAGNOSTICS, tr("任务栏显示诊断…", "Taskbar diagnostics…")),
            (AUTO_FIT, tr("自动适配任务栏", "Auto-fit to taskbar")),
            (6, tr("恢复默认位置", "Reset position")),
            (0, ""),
            (7, tr("退出 AI Link Check", "Exit AI Link Check")),
        ] {
            if id == 5 {
                docking::append(m, appearance.placement);
            }
            let (flags, item) = match id {
                0 => (0x800, 0),
                paint::TARGET_MENU => (0x10, target_menu(appearance.provider) as usize),
                LOG_REGION if !appearance.geo => (1, id as usize),
                LOG_REGION if appearance.log_region => (8, id as usize),
                LANGUAGE => (0x10, language_menu(appearance.language) as usize),
                RETENTION => (0x10, retention_menu(appearance.retention) as usize),
                10 => (0x10, appearance_menu(appearance) as usize),
                11 => (0x10, frequency_menu(appearance) as usize),
                VPN if appearance.vpn => (8, id as usize),
                GEO if appearance.geo => (8, id as usize),
                LOGGING if !appearance.pause_logs => (8, id as usize),
                5 if enabled => (8, id as usize),
                STARTUP if startup_status == crate::startup::Status::Current => (8, id as usize),
                STARTUP if startup_status == crate::startup::Status::Unavailable => {
                    (1, id as usize)
                }
                _ => (0, id as usize),
            };
            AppendMenuW(m, flags, item, wide(label).as_ptr());
        }
        let p = cursor();
        SetForegroundWindow(h);
        let id = TrackPopupMenu(m, 0x100 | 2 | 0x20, p.x, p.y, 0, h, null());
        DestroyMenu(m);
        let id = if id == STARTUP {
            if !cfg!(test) {
                if let Err(message) = crate::startup::toggle(startup_status) {
                    MessageBoxW(
                        h,
                        wide(message).as_ptr(),
                        wide(startup_label).as_ptr(),
                        0x30,
                    );
                }
            }
            0
        } else if id == DIAGNOSTICS {
            // Release the App borrow before entering the modal message loop.
            let summary = access(|a| a.diagnostics()).unwrap_or_default();
            let title = format!(
                "{} {} · {}",
                "AI Link Check",
                env!("CARGO_PKG_VERSION"),
                tr("任务栏显示诊断", "Taskbar diagnostics")
            );
            if MessageBoxW(h, wide(&summary).as_ptr(), wide(&title).as_ptr(), 0x124) == 6 {
                AUTO_FIT
            } else {
                0
            }
        } else if confirm_cleanup(h, id, appearance.retention) {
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
        wide(tr("AI 连接助手", "AI Link Check")).as_ptr(),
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
            } else if FindWindowW(wide("CodexLink.Network.Monitor.v2").as_ptr(), null()) != 0
                || FindWindowW(wide("CodexLink.Network.Monitor.v1").as_ptr(), null()) != 0
            {
                Appearance::load().language.apply();
                MessageBoxW(0,wide(tr("旧版 Codex Link 正在运行。请先右键单击旧版悬窗或托盘图标，选择“退出 Codex Link”，再打开新版。", "An older version is running. Exit it from the widget or tray menu before opening AI Link Check.")).as_ptr(),wide(crate::VERSION_LABEL).as_ptr(),64);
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
                wide("AI Link Check").as_ptr(),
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
    fn selection_preserves_preferences_and_separate_histories() {
        let mut app = App::new(
            0,
            0,
            true,
            Appearance {
                interval: Interval::Manual,
                geo: true,
                ..Default::default()
            },
        );
        app.view.active_mut().history.push(crate::quality::Sample {
            when: Instant::now(),
            ms: 45,
            result: Ok(200),
        });
        for p in [Provider::Claude, Provider::Gemini, Provider::Codex] {
            app.action(paint::TAB + p.index() as i32);
            assert_eq!(app.view.appearance.provider, p);
            assert!(app.view.appearance.geo);
            assert_eq!(app.view.appearance.interval, Interval::Manual);
            assert_eq!(
                app.view.active().history.0.len(),
                usize::from(p == Provider::Codex)
            );
            assert!(!app.view.active().probing && !app.view.active().verifying);
        }
    }

    #[test]
    fn late_replies_stay_with_originating_platform() {
        let mut app = App::new(
            0,
            0,
            true,
            Appearance {
                interval: Interval::Manual,
                ..Default::default()
            },
        );
        app.view.appearance.provider = Provider::Claude;
        app.view.comparison = Some(Comparison::default());
        app.view.monitors[0].probing = true;
        app.view.monitors[0].verifying = true;
        let result = |ms, result| probe::Measurement {
            sample: crate::quality::Sample {
                when: Instant::now(),
                ms,
                result,
            },
            finished: SystemTime::now(),
            via: "Wi-Fi",
        };
        app.tx
            .send(Event::Http(Provider::Codex, result(126, Ok(200))))
            .unwrap();
        app.tx
            .send(Event::Http(Provider::Claude, result(200, Ok(403))))
            .unwrap();
        app.tx
            .send(Event::Http(Provider::Gemini, result(300, Err(12002))))
            .unwrap();
        app.tx
            .send(Event::Dialogue(
                Provider::Codex,
                dialog::Outcome::Ok,
                Duration::from_secs(1),
                SystemTime::now(),
            ))
            .unwrap();
        app.tx.send(Event::Ws(result(120, Ok(101)))).unwrap();
        app.receive();
        assert_eq!(app.view.active().history.summary().title, "访问受限");
        assert!(app.view.active().dialogue.is_none() && app.view.active().ws.is_none());
        assert!(app.view.monitors[0].dialogue.is_some());
        assert!(!app.view.monitors[0].probing && !app.view.monitors[0].verifying);
        assert_eq!(app.view.monitors[0].history.summary().rate, Some(100));
        let batch = app.view.comparison.as_ref().unwrap();
        assert!(!batch.pending());
        assert_eq!(batch.reachable(), 1);
        assert_eq!(app.view.appearance.provider, Provider::Claude);
    }

    #[test]
    fn monitoring_choices_are_independent() {
        let mut a = Appearance::default();
        for (id, interval) in INTERVALS {
            assert!(select_appearance(&mut a, id));
            assert_eq!(a.interval, interval);
        }
        assert!(a.interval.period().is_none());
        assert!(!a.geo);
        assert!(select_appearance(&mut a, GEO));
        assert!(a.geo && !a.vpn && !a.pause_logs && a.interval.period().is_none());
        assert!(!a.log_region);
        assert!(select_appearance(&mut a, LOG_REGION));
        assert!(a.log_region);
        assert!(select_appearance(&mut a, GEO));
        assert!(!a.log_region && !a.geo);
        assert!(!select_appearance(&mut a, LOG_REGION));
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
    #[ignore = "Interactive Windows desktop only. No real network or saved settings."]
    fn placement_smoke() {
        let (w, p) = unsafe { start(true).unwrap() };
        pump(1550);
        access(|a| {
            assert!(visible(w), "{}", a.diagnostics());
            for (id, width) in [(40003, taskbar::MINI), (40002, taskbar::SLIM)] {
                a.action(id);
                assert!(visible(w), "{}", a.diagnostics());
                assert_eq!(taskbar::widget_width(rect(w), a.dpi), width);
            }
            a.action(40003);
            let before = rect(w);
            let prefs = a.view.appearance.placement;
            a.action(docking::ADJUST);
            assert_eq!(a.view.edit, 1);
            unsafe {
                a.message(w, 0x0100, 39, 0);
            }
            let step = if a.view.edit == 2 { 39 } else { 37 };
            unsafe {
                a.message(w, 0x0100, 27, 0);
            }
            assert!(a.drag.is_none());
            assert_eq!(a.view.appearance.placement, prefs);
            assert_eq!(rect(w), before);
            a.action(docking::ADJUST);
            unsafe {
                a.message(w, 0x0100, step, 0);
            }
            assert_eq!(a.view.edit, 2);
            let shifted = rect(w);
            assert_eq!((shifted.l - before.l).abs(), 1);
            unsafe {
                a.message(w, 0x0100, 13, 0);
            }
            assert_eq!(rect(w), shifted);
            let saved = a.view.appearance.placement;
            assert!(saved.span > 0);
            a.action(docking::ADJUST);
            a.drag.as_mut().unwrap().step(a.last_bar.w(), a.last_bar);
            a.position(Instant::now());
            assert_eq!(a.view.edit, 4);
            unsafe {
                a.message(w, 0x0100, 13, 0);
            }
            assert_eq!(a.view.appearance.placement, saved);
            assert_eq!(rect(w), shifted);
            a.action(docking::RESET);
            assert_eq!(a.view.appearance.placement, Prefs::default());
            println!("Keyboard move {before:?} -> {shifted:?}, escape and invalid drop restored.");
        })
        .unwrap();
        unsafe {
            finish(w, p);
        }
    }

    #[test]
    #[ignore = "Interactive Windows desktop, only simulated data and test windows"]
    fn peek_lifecycle() {
        fn check_calls(widget: H) {
            PEEK_CALLS.with(|calls| {
                let mut calls = calls.borrow_mut();
                assert!(!calls.is_empty(), "missing DWM request");
                for (hwnd, hr) in calls.drain(..) {
                    assert_eq!(hwnd, widget, "only the taskbar widget may opt out");
                    assert!(hr >= 0, "DWM rejected Peek exclusion: {hr:#x}");
                }
            });
        }

        PEEK_CALLS.with(|calls| calls.borrow_mut().clear());
        let (w, panel) = unsafe { start(true).unwrap() };
        pump(650);
        check_calls(w);
        access(|a| unsafe {
            a.message(panel, WM_DWMCOMPOSITIONCHANGED, 0, 0);
            PEEK_CALLS.with(|calls| assert!(calls.borrow().is_empty()));
            a.message(w, WM_DWMCOMPOSITIONCHANGED, 0, 0);
            check_calls(w);
            // Emulate a shell restart notification without touching Explorer.
            assert_ne!(a.taskbar_msg, 0);
            a.message(panel, a.taskbar_msg, 0, 0);
            a.tick();
            check_calls(w);
            a.tick();
            PEEK_CALLS.with(|calls| assert!(calls.borrow().is_empty()));
        })
        .unwrap();

        unsafe {
            assert_ne!(DestroyWindow(w), 0);
        }
        pump(1200);
        let replacement = access(|a| a.widget).unwrap();
        assert_ne!(replacement, 0);
        check_calls(replacement);
        assert_eq!(unsafe { GetWindow(replacement, 4) }, taskbar::handle());
        unsafe {
            finish(replacement, panel);
        }
    }

    #[test]
    #[ignore = "Run both projects' paired_desktop tests together on a Windows desktop"]
    fn paired_desktop() {
        let (w, p) = unsafe { start(true).unwrap() };
        let mut matched = None;
        for _ in 0..50 {
            pump(125);
            let test = access(|a| {
                let peers =
                    docking::neighbors(w, true, a.last_bar, a.view.appearance.placement, None);
                let peer = peers.actual?;
                peers.request.peer?;
                if !visible(w) {
                    return None;
                }
                let slot = rect(w);
                assert!(taskbar::in_bar(a.last_bar, slot));
                assert!(docking::separate(slot, peer), "overlap: {slot:?} {peer:?}");
                assert!(a.buttons.iter().all(|b| docking::separate(slot, *b)));
                Some((slot, peer))
            })
            .flatten();
            if let Some(pair) = test {
                matched = Some(pair);
                break;
            }
        }
        let (slot, peer) = matched.expect("Both widgets must have a safe slot");
        println!("paired: {slot:?} / {peer:?}");
        pump(850);
        assert!(visible(w));
        assert_eq!(rect(w), slot);
        pump(400);
        unsafe {
            finish(w, p);
        }
    }

    #[test]
    #[ignore = "Interactive Windows desktop only, simulated data, no network"]
    fn desktop_smoke() {
        let (w, p) = unsafe { start(true).unwrap() };
        access(|a| {
            a.view.appearance.placement.anchor = 400;
            a.view.report = journal::Report {
                network_revision: 1,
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
                a.view.active_mut().history.push(Sample {
                    when: Instant::now(),
                    ms,
                    result: Ok(200),
                });
            }
            a.view.active_mut().ws = Some(Sample {
                when: Instant::now(),
                ms: 680,
                result: Ok(200),
            });
            a.view.active_mut().dialogue = Some((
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
            assert!(a.diagnostics().contains("DPI"));
            a.action(5);
            assert!(!visible(w));
            assert!(a.diagnostics().contains("Show on taskbar is off"));
            a.action(AUTO_FIT);
            assert!(!a.view.appearance.hidden);
            assert_eq!(a.view.appearance.placement.anchor, Prefs::default().anchor);
            a.view.appearance.placement = Prefs {
                anchor: 400,
                ..Default::default()
            };
        })
        .unwrap();
        pump(1100);
        check_window(w);
        access(|a| {
            a.action(LANG_ZH);
            assert!(!crate::i18n::english());
            a.action(GEO);
            assert!(a.view.appearance.geo);
            let ticket = a.view.location.start(Instant::now(), true).unwrap();
            let place = crate::geo::parse(
                br#"{"country_code":"SG","country":"Singapore","city":"Singapore"}"#,
            );
            a.tx.send(Event::Location(ticket, place)).unwrap();
            a.receive();
            assert!(a.view.tip().contains("新加坡"));
        })
        .unwrap();
        let geometry = rect(w);
        for (style_id, _, style) in STYLES {
            for (theme_id, _, theme) in THEMES {
                access(|a| {
                    let system_dark = a.view.dark;
                    a.action(style_id);
                    a.action(theme_id);
                    assert_eq!(
                        a.view.appearance,
                        Appearance {
                            style,
                            theme,
                            geo: true,
                            placement: Prefs {
                                anchor: 400,
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    );
                    assert_eq!(a.view.dark, system_dark);
                    assert_eq!(a.view.active().history.0.len(), 20);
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
            a.action(GEO);
            assert!(!a.view.tip().contains("IP.SB"));
            assert!(!a.view.tip().contains("新加坡"));
            a.action(5);
            assert!(!visible(w));
            a.action(5);
            assert!(visible(w));
            a.view.active_mut().history.0.clear();
            a.view.active_mut().dialogue = None;
            a.view.active_mut().history.push(Sample {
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
                a.view.active_mut().history.push(Sample {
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
