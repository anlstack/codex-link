use crate::win::*;
use std::ptr::null;

pub const FULL: i32 = 208;
pub const SLIM: i32 = 128;
pub const HEIGHT: i32 = 42;
pub const ROW: i32 = 24;
pub const MINI: i32 = 76;
const TWO_ROWS: i32 = 36;

// Only the widget scales down. Its details panel always uses the display DPI.
pub fn widget_dpi(height: i32, dpi: i32) -> i32 {
    if height < px(TWO_ROWS, dpi) {
        dpi
    } else {
        ((height * 96 + HEIGHT / 2) / HEIGHT).min(dpi)
    }
}

pub fn widget_width(r: Rect, dpi: i32) -> i32 {
    let scale = widget_dpi(r.h(), dpi);
    [FULL, SLIM]
        .into_iter()
        .find(|&w| r.w() >= px(w, scale))
        .unwrap_or(MINI)
}

pub fn handle() -> H {
    unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) }
}

// Start and Search may use a screen-sized input surface even when only
// part of it is visible. Check the owner, never a caption or keyboard state.
fn shell_surface(class: &str, image: &str) -> bool {
    matches!(class, "Progman" | "WorkerW")
        || [
            "StartMenuExperienceHost.exe",
            "SearchHost.exe",
            "SearchApp.exe",
            "SearchUI.exe",
        ]
        .iter()
        .any(|name| image.eq_ignore_ascii_case(name))
        || (image.eq_ignore_ascii_case("ShellExperienceHost.exe")
            && matches!(
                class,
                "Windows.UI.Core.CoreWindow" | "Windows.UI.Composition.DesktopWindowContentBridge"
            ))
}

fn process_name(pid: u32) -> String {
    unsafe {
        let handle = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if handle == 0 {
            return String::new();
        }
        let mut path = [0u16; 512];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return String::new();
        }
        let name = path[..len as usize]
            .rsplit(|&c| c == b'\\' as u16)
            .next()
            .unwrap_or_default();
        String::from_utf16_lossy(name)
    }
}

fn covers_screen(r: Rect, screen: Rect) -> bool {
    r.l <= screen.l && r.t <= screen.t && r.r >= screen.r && r.b >= screen.b
}

#[derive(Default)]
pub struct Foreground {
    owner: Option<(H, u32, bool, bool)>,
    pub popup: bool,
    pub changed: bool,
    z_attempts: u8,
    suspended_slot: Option<Rect>,
    closed_at: Option<std::time::Instant>,
}

impl Foreground {
    const MAX_Z_ATTEMPTS: u8 = 3;

    pub fn check_z_order(&self, now: std::time::Instant, scan: bool) -> bool {
        // After a confirmed obstruction, retry on existing ticks instead of
        // waiting several seconds for the next taskbar scan.
        scan || self.hold(now) || (1..Self::MAX_Z_ATTEMPTS).contains(&self.z_attempts)
    }

    pub fn reset_z_order(&mut self) {
        self.z_attempts = 0;
    }

    fn fullscreen(&mut self, fg: H, tray: H, screen: Rect) -> bool {
        let bounds = rect(fg);
        let full = covers_screen(bounds, screen);
        let mut pid = 0;
        if fg != 0 && fg != tray {
            unsafe {
                GetWindowThreadProcessId(fg, &mut pid);
            }
        }
        let (desktop, popup) = match self.owner {
            Some((h, id, desktop, popup)) if h == fg && id == pid => (desktop, popup),
            _ if pid == 0 => (false, false),
            _ => {
                let mut buf = [0u16; 128];
                let n = unsafe { GetClassNameW(fg, buf.as_mut_ptr(), buf.len() as i32) };
                let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                let desktop = matches!(class.as_str(), "Progman" | "WorkerW");
                let popup = !desktop
                    && (full
                        || class == "Windows.UI.Core.CoreWindow"
                        || class == "Windows.UI.Composition.DesktopWindowContentBridge")
                    && shell_surface(&class, &process_name(pid));
                (desktop, popup)
            }
        };
        self.owner = Some((fg, pid, desktop, popup));
        self.transition(popup, std::time::Instant::now());
        fg != 0 && fg != tray && full && !desktop && !popup
    }

    fn transition(&mut self, popup: bool, now: std::time::Instant) {
        self.changed = self.popup != popup;
        self.popup = popup;
        if self.changed {
            self.z_attempts = 0;
            self.closed_at = (!popup).then_some(now);
        }
    }

    // The widgets wake up on separate timers. Keep their distinct slots
    // while a fullscreen window or a hidden taskbar suspends both of them.
    pub fn suspend(&mut self, slot: Option<Rect>) {
        if slot.is_some() {
            self.suspended_slot = slot;
        }
    }

    pub fn resume(&mut self, now: std::time::Instant, layout_changed: bool) -> Option<Rect> {
        let slot = self.suspended_slot.take()?;
        if layout_changed {
            return None;
        }
        self.closed_at = Some(now);
        self.z_attempts = 0;
        Some(slot)
    }

    // Never fight a persistent system overlay. A successful hit-test
    // rearms this for a subsequent, independent obstruction.
    pub fn retry_z_order(&mut self, blocked: bool) -> bool {
        if !blocked {
            self.z_attempts = 0;
            return false;
        }
        if self.z_attempts >= Self::MAX_Z_ATTEMPTS {
            return false;
        }
        self.z_attempts += 1;
        true
    }

    // Keep the last screen-space slot while Start/Search animates. The two
    // apps tick independently, so a transient UIA gap must not free a slot.
    pub fn locked_slot(
        &self,
        now: std::time::Instant,
        bar: Rect,
        previous: Option<Rect>,
    ) -> Option<Rect> {
        previous.filter(|&slot| self.hold(now) && in_bar(bar, slot))
    }

    pub fn hold(&self, now: std::time::Instant) -> bool {
        self.popup
            || self.closed_at.is_some_and(|t| {
                now.saturating_duration_since(t) < std::time::Duration::from_millis(500)
            })
    }
}

pub fn in_bar(bar: Rect, slot: Rect) -> bool {
    slot.l >= bar.l && slot.r <= bar.r && slot.t >= bar.t && slot.b <= bar.b
}

// Bridge one short UI Automation outage, but never cover known controls,
// revive a disabled widget, or keep it on a hidden or resized taskbar.
#[derive(Default)]
pub struct LayoutGrace {
    since: Option<std::time::Instant>,
}
impl LayoutGrace {
    pub fn retain(&mut self, now: std::time::Instant, missing: bool) -> bool {
        if !missing {
            self.since = None;
            return false;
        }
        now.saturating_duration_since(*self.since.get_or_insert(now))
            < std::time::Duration::from_millis(450)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Waiting,
    Disabled,
    Missing,
    Unsupported,
    Collapsed,
    Fullscreen,
    Unknown,
    Crowded,
    Failed,
    Visible,
}

impl State {
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Waiting => ("正在检测任务栏布局", "Checking the taskbar layout"),
            Self::Disabled => ("已关闭任务栏显示", "Show on taskbar is off"),
            Self::Missing => ("未找到可见的系统任务栏", "No visible system taskbar"),
            Self::Unsupported => (
                "主屏任务栏过窄或为竖向，请使用横向任务栏",
                "Use a wider horizontal taskbar on the primary display",
            ),
            Self::Collapsed => (
                "任务栏已收起或高度不足，请展开任务栏",
                "Taskbar hidden or too short. Expand the taskbar",
            ),
            Self::Fullscreen => (
                "前台应用全屏，退出全屏后自动恢复",
                "Fullscreen app active. Exit fullscreen to restore",
            ),
            Self::Unknown => (
                "无法确认安全空位，请关闭任务栏美化工具后重试",
                "Cannot verify a free slot. Try disabling taskbar customizations",
            ),
            Self::Crowded => (
                "连续空位不足，尝试减少固定图标或收起搜索框",
                "Not enough space. Unpin some apps or collapse the search box",
            ),
            Self::Failed => (
                "小窗未正常显示，请重新适配",
                "Widget not shown. Try fitting again",
            ),
            Self::Visible => ("小窗已显示", "Widget visible"),
        }
    }
}

#[derive(Default)]
pub struct Display {
    pub state: State,
    gap: Option<i32>,
    native: bool,
    unavailable_since: Option<std::time::Instant>,
    notified: bool,
}

impl Display {
    pub fn set(&mut self, state: State, gap: Option<i32>, native: bool) {
        self.state = state;
        self.gap = gap;
        self.native = native;
        if state != State::Failed {
            self.unavailable_since = None;
        }
    }

    pub fn should_notify(&mut self, now: std::time::Instant) -> bool {
        if self.notified || self.state != State::Failed {
            return false;
        }
        let since = *self.unavailable_since.get_or_insert(now);
        self.notified = now.saturating_duration_since(since) >= std::time::Duration::from_secs(4);
        self.notified
    }

    // Only numeric geometry and fixed labels. Do not collect window titles,
    // paths, process names or logs for a diagnostic report.
    pub fn message(&self, bar: Rect, dpi: i32, slot: Option<Rect>, blocked: bool) -> String {
        use crate::i18n::tr;
        let (zh, en) = self.state.label();
        let reason = if blocked {
            tr(
                "小窗可能被其他窗口遮挡",
                "Another window may be covering the widget",
            )
        } else {
            tr(zh, en)
        };
        let mut lines = vec![
            reason.to_owned(),
            format!(
                "{}  {} × {} px  ·  {} DPI ({}%)",
                tr("主屏任务栏", "Primary taskbar"),
                bar.w(),
                bar.h(),
                dpi,
                (dpi * 100 + 48) / 96
            ),
        ];
        if self.native || self.gap.is_some() {
            lines.push(
                if self.native {
                    tr("定位方式  系统窗口备用检测", "Detection  Native fallback")
                } else {
                    tr("定位方式  系统辅助功能", "Detection  UI Automation")
                }
                .to_owned(),
            );
        }
        if let Some(gap) = self.gap {
            lines.push(format!(
                "{}  {} px",
                tr("最大连续空位", "Largest free gap"),
                gap
            ));
        }
        lines.push(format!(
            "{}  {} × {} px",
            tr("最小小窗", "Minimum widget"),
            px(MINI, dpi),
            px(ROW, dpi)
        ));
        if let Some(r) = slot {
            let mode = if widget_width(r, dpi) == MINI {
                tr("单行 · 极简", "Single row · Minimal")
            } else if r.h() == px(ROW, dpi) {
                tr("单行", "Single row")
            } else if widget_width(r, dpi) == SLIM {
                tr("紧凑", "Compact")
            } else {
                tr("完整", "Full")
            };
            lines.push(format!("{}  {} × {} px", mode, r.w(), r.h()));
        }
        lines.push(String::new());
        lines.push(tr(
        "是否自动适配？将开启任务栏显示、重置位置并重新检测空位。",
        "Auto-fit now? This enables the widget, resets its position and checks for free space again.",
        ).to_owned());
        lines.join("\r\n")
    }
}

fn dimensions(bar: Rect, dpi: i32) -> Result<(), State> {
    if bar.w() < px(400, dpi) || bar.w() <= bar.h() {
        return Err(State::Unsupported);
    }
    if bar.h() < px(ROW, dpi) {
        return Err(State::Collapsed);
    }
    Ok(())
}

pub fn bounds(hwnd: H) -> (Rect, Rect, i32) {
    let mut bar = rect(hwnd);
    let screen = unsafe { Rect::xywh(0, 0, GetSystemMetrics(0), GetSystemMetrics(1)) };
    let dpi = unsafe { GetDpiForWindow(hwnd) as i32 }.max(96);
    bar.t = bar.t.clamp(0, screen.b);
    bar.b = bar.b.clamp(bar.t, screen.b);
    bar.l = bar.l.clamp(0, screen.r);
    bar.r = bar.r.clamp(bar.l, screen.r);
    (bar, screen, dpi)
}

pub fn geometry(foreground: &mut Foreground) -> Result<(H, Rect, i32), State> {
    let hwnd = handle();
    if hwnd == 0 || unsafe { IsWindowVisible(hwnd) } == 0 {
        return Err(State::Missing);
    }
    let (bar, screen, dpi) = bounds(hwnd);
    dimensions(bar, dpi)?;
    let fg = unsafe { GetForegroundWindow() };
    if foreground.fullscreen(fg, hwnd, screen) {
        return Err(State::Fullscreen);
    }
    Ok((hwnd, bar, dpi))
}

pub fn on_bar(bar: Rect, b: Rect) -> bool {
    b.b > bar.t && b.t < bar.b && b.r > bar.l && b.l < bar.r && b.w() > 0 && b.h() > 0
}

pub fn controls(hwnd: H, bar: Rect) -> Vec<Rect> {
    let mut items = buttons(hwnd);
    items.retain(|&b| on_bar(bar, b) && b.w() < bar.w() * 3 / 4);
    if items.is_empty() {
        host_controls(hwnd, bar)
    } else {
        // Win10 can expose only a subset of tray buttons through UIA.
        // Include the complete native notification area when available.
        for (child, bounds) in native_children(hwnd, bar) {
            let mut class = [0u16; 64];
            let n = unsafe { GetClassNameW(child, class.as_mut_ptr(), class.len() as i32) };
            if n > 0
                && matches!(
                    String::from_utf16_lossy(&class[..n as usize]).as_str(),
                    "TrayNotifyWnd" | "Start" | "TrayShowDesktopButtonWClass"
                )
            {
                items.push(bounds);
            }
        }
        items
    }
}

#[derive(Default, Debug)]
pub struct Plan {
    pub slot: Option<Rect>,
    pub gap: Option<i32>,
}

pub fn plan(
    bar: Rect,
    dpi: i32,
    controls: &[Rect],
    request: impl Into<crate::placement::Request>,
) -> Plan {
    if dimensions(bar, dpi).is_err() {
        return Plan::default();
    }
    crate::placement::solve(bar, dpi, controls, request.into())
}

// If UI Automation is unavailable, exclude every visible native child,
// including opaque task lists and XAML hosts. Never infer blank space
// from an empty scan or from a container's class name.
unsafe extern "system" fn collect_child(hwnd: H, data: isize) -> i32 {
    if IsWindowVisible(hwnd) != 0 {
        let children = &mut *(data as *mut Vec<(H, Rect)>);
        children.push((hwnd, rect(hwnd)));
    }
    1
}

fn native_children(shell: H, bar: Rect) -> Vec<(H, Rect)> {
    if shell == 0 {
        return Vec::new();
    }
    let mut children: Vec<(H, Rect)> = Vec::new();
    unsafe {
        EnumChildWindows(shell, collect_child, &mut children as *mut _ as isize);
    }
    children.retain(|&(_, r)| on_bar(bar, r));
    children
}

// A shell-level UIA traversal may fail even when the task list's own
// provider still responds. Probe wide hosts on the existing worker only.
fn host_controls(shell: H, bar: Rect) -> Vec<Rect> {
    let children = native_children(shell, bar);
    for &(host, r) in children
        .iter()
        .filter(|(_, r)| r.w() >= bar.w() / 2)
        .take(4)
    {
        if unsafe { IsChild(shell, host) } == 0 {
            continue;
        }
        let mut items = buttons(host);
        items.retain(|&b| on_bar(bar, b) && on_bar(r, b) && b.w() < bar.w() * 3 / 4);
        #[cfg(test)]
        println!("host {r:?}, {} controls", items.len());
        if items.len() < 2 {
            continue;
        }
        // Do not infer free space outside the part actually inspected.
        if r.l > bar.l {
            items.push(Rect::xywh(bar.l, bar.t, r.l - bar.l, bar.h()));
        }
        if r.r < bar.r {
            items.push(Rect::xywh(r.r, bar.t, bar.r - r.r, bar.h()));
        }
        for &(other, rect) in &children {
            if other != host && unsafe { IsChild(other, host) } == 0 {
                items.push(rect);
            }
        }
        return items;
    }
    Vec::new()
}

fn native_controls(shell: H, widget: H, bar: Rect, dpi: i32) -> Vec<Rect> {
    let mut items: Vec<_> = native_children(shell, bar)
        .into_iter()
        .map(|(_, r)| r)
        .collect();
    if items.is_empty() || items.iter().any(|b| b.l <= bar.l && b.r >= bar.r) {
        return items;
    }
    // Other top-level windows may also be above the shell. Only consider
    // exposed background or the slot already occupied by our own widget.
    let step = px(8, dpi);
    let mut x = bar.l;
    while x < bar.r {
        let width = step.min(bar.r - x);
        if [bar.t + 2, bar.t + bar.h() / 2, bar.b - 3]
            .into_iter()
            .any(|y| {
                let hit = unsafe {
                    WindowFromPoint(Point {
                        x: x + width / 2,
                        y,
                    })
                };
                hit != shell && (widget == 0 || hit != widget)
            })
        {
            items.push(Rect::xywh(x, bar.t, width, bar.h()));
        }
        x += width;
    }
    items
}

#[derive(Default)]
pub struct Fallback {
    checked: Option<std::time::Instant>,
    items: Vec<Rect>,
}

impl Fallback {
    pub fn locate(
        &mut self,
        now: std::time::Instant,
        shell: H,
        widget: H,
        bar: Rect,
        dpi: i32,
        request: impl Into<crate::placement::Request>,
    ) -> Plan {
        if self
            .checked
            .is_none_or(|t| now.saturating_duration_since(t) >= std::time::Duration::from_secs(2))
        {
            self.items = native_controls(shell, widget, bar, dpi);
            self.checked = Some(now);
        }
        let mut result = plan(bar, dpi, &self.items, request);
        if result.slot.is_none() {
            result.gap = None;
        }
        result
    }
}

#[cfg(test)]
fn fit(bar: Rect, dpi: i32, buttons: &[Rect], anchor: i32) -> Option<Rect> {
    plan(bar, dpi, buttons, anchor).slot
}

// Windows UI Automation SDK, x64 COM ABI. Run on a separate MTA thread,
// restricted to descendants of Shell_TrayWnd. No hooks into Explorer.
mod automation {
    use super::*;
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const CLASS: Guid = Guid(
        0xff48dba4,
        0x60ef,
        0x4201,
        [0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e],
    );
    const IID: Guid = Guid(
        0x30cbe57d,
        0xd9d0,
        0x452a,
        [0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee],
    );
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: H, flags: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            class: *const Guid,
            outer: H,
            context: u32,
            iid: *const Guid,
            out: *mut H,
        ) -> i32;
    }

    struct Com(H);
    impl Com {
        fn from(f: impl FnOnce(*mut H) -> i32) -> Option<Self> {
            let mut obj = 0;
            (f(&mut obj) >= 0 && obj != 0).then(|| Com(obj))
        }
        unsafe fn slot(&self, index: usize) -> *const () {
            let vtable = *(self.0 as *const *const *const ());
            *vtable.add(index)
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe {
                let release: unsafe extern "system" fn(H) -> u32 =
                    std::mem::transmute(self.slot(2));
                release(self.0);
            }
        }
    }

    unsafe fn read(hwnd: H) -> Option<Vec<Rect>> {
        let uia = Com::from(|p| CoCreateInstance(&CLASS, 0, 1, &IID, p))?;
        type Out = unsafe extern "system" fn(H, *mut H) -> i32;
        type ElementFromHandle = unsafe extern "system" fn(H, H, *mut H) -> i32;
        type FindAll = unsafe extern "system" fn(H, i32, H, *mut H) -> i32;
        type Int = unsafe extern "system" fn(H, *mut i32) -> i32;
        type At = unsafe extern "system" fn(H, i32, *mut H) -> i32;
        type Bounds = unsafe extern "system" fn(H, *mut Rect) -> i32;
        let root = Com::from(|p| {
            std::mem::transmute::<_, ElementFromHandle>(uia.slot(6))(uia.0, hwnd, p)
        })?;
        let any = Com::from(|p| std::mem::transmute::<_, Out>(uia.slot(21))(uia.0, p))?;
        let items =
            Com::from(|p| std::mem::transmute::<_, FindAll>(root.slot(6))(root.0, 4, any.0, p))?;
        let mut n = 0;
        if std::mem::transmute::<_, Int>(items.slot(3))(items.0, &mut n) < 0 {
            return None;
        }
        let mut result = Vec::new();
        for i in 0..n.min(512) {
            let Some(el) =
                Com::from(|p| std::mem::transmute::<_, At>(items.slot(4))(items.0, i, p))
            else {
                continue;
            };
            let mut kind = 0;
            if std::mem::transmute::<_, Int>(el.slot(21))(el.0, &mut kind) < 0 {
                continue;
            }
            // Buttons, checkboxes, search boxes, list items, menu items and tabs.
            if !matches!(
                kind,
                50000 | 50002 | 50003 | 50004 | 50007 | 50011 | 50019 | 50031
            ) {
                continue;
            }
            let mut r = Rect::default();
            if std::mem::transmute::<_, Bounds>(el.slot(43))(el.0, &mut r) >= 0
                && r.w() > 0
                && r.h() > 0
            {
                result.push(r);
            }
        }
        Some(result)
    }

    pub fn buttons(hwnd: H) -> Vec<Rect> {
        unsafe {
            if CoInitializeEx(0, 0) < 0 {
                return Vec::new();
            }
            let result = read(hwnd);
            CoUninitialize();
            result.unwrap_or_default()
        }
    }
}
pub use automation::buttons;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_surfaces_and_real_fullscreen_are_distinct() {
        let screen = Rect::xywh(0, 0, 1920, 1080);
        assert!(covers_screen(screen, screen));
        assert!(!covers_screen(Rect::xywh(0, 0, 1920, 1032), screen));
        assert!(!covers_screen(Rect::xywh(1920, 0, 1920, 1080), screen));
        for host in [
            "StartMenuExperienceHost.exe",
            "searchhost.EXE",
            "SearchApp.exe",
            "ShellExperienceHost.exe",
        ] {
            assert!(shell_surface("Windows.UI.Core.CoreWindow", host));
        }
        assert!(shell_surface("WorkerW", "explorer.exe"));
        assert!(!shell_surface("Windows.UI.Core.CoreWindow", "game.exe"));
        assert!(!shell_surface("Chrome_WidgetWin_1", "chrome.exe"));
        assert!(!shell_surface("OtherWindow", "ShellExperienceHost.exe"));
        assert!(!shell_surface("OtherWindow", ""));
    }
    #[test]
    fn start_and_search_preserve_two_distinct_slots() {
        use std::time::{Duration, Instant};
        for dpi in [96, 120, 144, 192] {
            let bar = Rect::xywh(0, px(1152, dpi), px(1920, dpi), px(48, dpi));
            let first = Rect::xywh(px(165, dpi), bar.t + px(3, dpi), px(208, dpi), px(42, dpi));
            let second = Rect::xywh(first.r + px(7, dpi), first.t, px(188, dpi), first.h());
            let mut fg = Foreground::default();
            let start = Instant::now();
            let mut slots = [first, second];
            for (ms, open) in [
                (0, true),
                (250, true),
                (1000, true),
                (1250, false),
                (1500, false),
                (1550, true),
                (2000, false),
            ] {
                let now = start + Duration::from_millis(ms);
                fg.transition(open, now);
                for slot in &mut slots {
                    *slot = fg
                        .locked_slot(now, bar, Some(*slot))
                        .expect("lost taskbar position");
                }
                assert_eq!(slots, [first, second]);
                assert!(slots[0].r < slots[1].l);
                assert!(fg
                    .locked_slot(now, Rect::xywh(0, 0, 500, 40), Some(first))
                    .is_none());
            }
            assert!(!fg.hold(start + Duration::from_millis(2500)));
        }
    }
    #[test]
    fn fullscreen_resume_keeps_slot_only_for_unchanged_layout() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let bar = Rect::xywh(0, 1152, 1920, 48);
        let slot = Rect::xywh(380, 1155, 188, 42);
        let mut fg = Foreground::default();
        fg.suspend(Some(slot));
        fg.suspend(None);
        let restored = fg.resume(now, false);
        assert_eq!(restored, Some(slot));
        assert_eq!(
            fg.locked_slot(now + Duration::from_millis(250), bar, restored),
            Some(slot)
        );
        assert!(!fg.hold(now + Duration::from_millis(500)));
        assert_eq!(fg.resume(now, false), None);
        fg.suspend(Some(slot));
        assert_eq!(fg.resume(now, true), None);
        assert_eq!(fg.resume(now, false), None);
    }

    #[test]
    fn z_order_repair_is_bounded_and_can_rearm() {
        let mut fg = Foreground::default();
        let now = std::time::Instant::now();
        assert!(!fg.check_z_order(now, false));
        assert!(fg.check_z_order(now, true));
        for attempt in 1..=3 {
            assert!(fg.retry_z_order(true));
            assert_eq!(fg.check_z_order(now, false), attempt < 3);
        }
        assert!(!fg.retry_z_order(true));
        assert!(!fg.retry_z_order(false));
        assert!(fg.retry_z_order(true));
        fg.reset_z_order();
        assert!(!fg.check_z_order(now, false));
        assert!(fg.retry_z_order(true));
    }

    #[test]
    fn layout_grace_expires_and_resets() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut gap = LayoutGrace::default();
        assert!(gap.retain(now, true));
        assert!(gap.retain(now + Duration::from_millis(300), true));
        assert!(!gap.retain(now + Duration::from_millis(450), true));
        assert!(!gap.retain(now + Duration::from_millis(600), false));
        assert!(gap.retain(now + Duration::from_millis(700), true));
    }

    #[test]
    fn short_bars_keep_widgets_inside_at_fractional_scales() {
        for dpi in [96, 110, 120, 132, 144, 168, 192, 216, 240, 288] {
            for height in px(ROW, dpi)..=px(52, dpi) {
                let bar = Rect::xywh(0, -900, px(1280, dpi), height);
                let controls = [
                    Rect::xywh(0, bar.t, px(160, dpi), height),
                    Rect::xywh(px(640, dpi), bar.t, px(640, dpi), height),
                ];
                let r = fit(bar, dpi, &controls, 148).unwrap();
                assert!(
                    in_bar(bar, r)
                        && r.l >= controls[0].r + px(7, dpi)
                        && r.r <= controls[1].l - px(7, dpi)
                );
                assert_eq!(widget_width(r, dpi), FULL);
                assert_eq!(r.w(), px(FULL, widget_dpi(r.h(), dpi)));
                let expected = if height < px(TWO_ROWS, dpi) {
                    px(ROW, dpi)
                } else {
                    height.min(px(HEIGHT, dpi))
                };
                assert_eq!(r.h(), expected);
            }
        }
        assert_eq!(
            dimensions(Rect::xywh(0, 0, 1920, 23), 96),
            Err(State::Collapsed)
        );
        assert_eq!(
            dimensions(Rect::xywh(0, 0, 40, 1080), 96),
            Err(State::Unsupported)
        );
    }

    #[test]
    fn mini_slot_requires_verified_space() {
        for dpi in [96, 120, 144, 168, 192] {
            let bar = Rect::xywh(0, -900, px(1200, dpi), px(40, dpi));
            let x = px(170, dpi);
            let margin = px(7, dpi);
            let w = px(MINI, dpi);
            let mut controls = [
                Rect::xywh(0, bar.t, x - margin, bar.h()),
                Rect::xywh(x + w + margin, bar.t, px(900, dpi), bar.h()),
            ];
            let slot = fit(bar, dpi, &controls, 8).unwrap();
            assert_eq!(slot.w(), w);
            assert_eq!(slot.h(), px(ROW, dpi));
            assert_eq!(widget_width(slot, dpi), MINI);
            controls[1].l -= 1;
            let tiny = plan(bar, dpi, &controls, 8);
            assert_eq!(tiny.gap, Some(w - 1));
            assert!(tiny.slot.is_none());
            assert!(fit(bar, dpi, &[bar], 8).is_none());
            assert!(fit(bar, dpi, &[Rect::xywh(0, 100, 150, 40)], 8).is_none());
        }
    }

    #[test]
    fn native_fallback_rejects_empty_and_opaque_layouts() {
        let bar = Rect::xywh(0, -900, 1280, 30);
        let now = std::time::Instant::now();
        let mut f = Fallback::default();
        assert!(f.locate(now, 0, 0, bar, 96, 148).slot.is_none());
        f.items = vec![bar];
        assert!(f.locate(now, 0, 0, bar, 96, 148).slot.is_none());
        f.items = vec![Rect::xywh(0, -900, 160, 30), Rect::xywh(600, -900, 680, 30)];
        let r = f.locate(now, 0, 0, bar, 96, 148).slot.unwrap();
        assert!(in_bar(bar, r) && r.l >= 167 && r.r <= 593);
        assert!(f
            .locate(now + std::time::Duration::from_secs(2), 0, 0, bar, 96, 148)
            .slot
            .is_none());
    }

    #[test]
    fn layout_problems_stay_quiet_and_diagnostics_remain_available() {
        use crate::i18n::Language;
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut d = Display::default();
        let bar = Rect::xywh(0, 0, 1920, 40);
        for state in [
            State::Waiting,
            State::Disabled,
            State::Fullscreen,
            State::Collapsed,
            State::Crowded,
            State::Unknown,
            State::Unsupported,
        ] {
            d.set(state, None, false);
            assert!(!d.should_notify(now));
            assert!(!d.should_notify(now + Duration::from_secs(10)));
        }
        d.set(State::Crowded, Some(12), false);
        Language::Chinese.apply();
        let summary = d.message(bar, 96, None, false);
        assert!(summary.contains("连续空位不足") && summary.contains("12 px"));
        Language::English.apply();
        assert!(d.message(bar, 96, None, false).contains("Not enough space"));
        assert!(!d.should_notify(now));
        assert!(!d.should_notify(now + Duration::from_secs(30)));
        d.set(State::Failed, None, false);
        assert!(!d.should_notify(now));
        assert!(!d.should_notify(now + Duration::from_secs(3)));
        assert!(d.should_notify(now + Duration::from_secs(4)));
        d.set(State::Unknown, None, true);
        assert!(d.message(bar, 96, None, false).contains("Native fallback"));
        assert!(!d.should_notify(now + Duration::from_secs(20)));
        d.set(State::Visible, Some(240), true);
        assert!(d
            .message(bar, 96, Some(Rect::xywh(200, 0, MINI, ROW)), false)
            .contains("Single row"));
        assert!(d.message(bar, 96, None, true).contains("covering"));
        Language::Chinese.apply();
    }

    #[test]
    fn scaled_buttons_are_avoided() {
        for dpi in [96, 120, 144, 192] {
            let bar = Rect::xywh(0, 0, px(1920, dpi), px(48, dpi));
            let a = Rect::xywh(0, 0, px(166, dpi), bar.h());
            let b = Rect::xywh(px(700, dpi), 0, px(980, dpi), bar.h());
            let r = fit(bar, dpi, &[a, b], 148).unwrap();
            assert!(r.l >= a.r + px(7, dpi) && r.r < b.l);
            assert_eq!(r.w(), px(FULL, dpi));
            assert!(r.t >= 0 && r.b <= bar.b);
        }
    }
    #[test]
    fn taskbar_space() {
        let bar = Rect::xywh(0, 1152, 1920, 48);
        let a = Rect::xywh(0, 1152, 135, 48);
        let b = Rect::xywh(700, 1152, 1080, 48);
        let r = fit(bar, 96, &[a, b], 148).unwrap();
        assert_eq!((r.l, r.w()), (148, FULL));
        let c = Rect::xywh(300, 1152, 1100, 48);
        let d = Rect::xywh(1380, 1152, 540, 48);
        assert_eq!(fit(bar, 96, &[a, c, d], 148).unwrap().w(), SLIM);
        assert_eq!(
            fit(bar, 96, &[a, Rect::xywh(205, 1152, 1200, 48), d], 148),
            None
        );
        assert_eq!(fit(bar, 96, &[], 148), None);
    }
    #[test]
    #[ignore = "Read-only shell layout check on an interactive desktop"]
    fn inspect_taskbar() {
        unsafe {
            SetProcessDpiAwarenessContext(-4);
        }
        let hwnd = handle();
        let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
        let bar = rect(hwnd);
        let b = controls(hwnd, bar);
        let host = host_controls(hwnd, bar);
        let alt = fit(bar, dpi, &host, 148);
        println!("host fallback {alt:?}, total {} rectangles", host.len());
        if let Some(slot) = alt {
            assert!(in_bar(bar, slot));
            assert!(b.iter().all(|b| b.r <= slot.l || b.l >= slot.r));
        }
        let backup = Fallback::default().locate(std::time::Instant::now(), hwnd, 0, bar, dpi, 148);
        println!("native fallback {backup:?}");
        if let Some(slot) = backup.slot {
            assert!(in_bar(bar, slot));
            assert!(b.iter().all(|b| b.r <= slot.l || b.l >= slot.r));
        }
        let fit = fit(bar, dpi, &b, 148);
        println!(
            "taskbar {bar:?}, DPI {dpi}, {} controls, overlay {fit:?}, visible={}",
            b.len(),
            geometry(&mut Foreground::default()).is_ok()
        );
        assert!(fit.is_some());
    }
}
