use crate::win::*;
use std::ptr::null;

pub const FULL: i32 = 208;
pub const SLIM: i32 = 128;
pub const HEIGHT: i32 = 42;

pub fn handle() -> H {
    unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) }
}

pub fn geometry() -> Result<(H, Rect, i32), &'static str> {
    let hwnd = handle();
    if hwnd == 0 || unsafe { IsWindowVisible(hwnd) } == 0 {
        return Err("系统任务栏不可见");
    }
    let mut bar = rect(hwnd);
    let screen = unsafe { Rect::xywh(0, 0, GetSystemMetrics(0), GetSystemMetrics(1)) };
    let dpi = unsafe { GetDpiForWindow(hwnd) as i32 }.max(96);
    bar.b = bar.b.min(screen.b);
    if bar.h() < px(HEIGHT, dpi) || bar.w() < px(400, dpi) {
        return Err("任务栏尺寸不足或已收起");
    }
    let fg = unsafe { GetForegroundWindow() };
    if fg != 0 && fg != hwnd {
        let r = rect(fg);
        if r.l <= 0 && r.t <= 0 && r.r >= screen.r && r.b >= screen.b {
            let mut buf = [0u16; 64];
            let n = unsafe { GetClassNameW(fg, buf.as_mut_ptr(), 64) };
            let name = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            if !matches!(name.as_str(), "Progman" | "WorkerW") {
                return Err("前台窗口全屏");
            }
        }
    }
    Ok((hwnd, bar, dpi))
}

// Keep only the geometry of the taskbar controls, never their captions.
// Find the free interval closest to the requested anchor, preferring full size.
pub fn fit(bar: Rect, dpi: i32, buttons: &[Rect], anchor: i32) -> Option<Rect> {
    if buttons.is_empty() {
        return None;
    }
    let margin = px(7, dpi);
    let left = bar.l + px(96, dpi);
    let right = bar.r - px(150, dpi);
    let mut spans: Vec<_> = buttons
        .iter()
        .filter(|b| b.b > bar.t && b.t < bar.b && b.w() > 0 && b.h() > 0 && b.w() < bar.w() * 3 / 4)
        .map(|r| (r.l - margin, r.r + margin))
        .collect();
    if spans.is_empty() {
        return None;
    }
    spans.sort_unstable();
    for width in [FULL, SLIM] {
        let w = px(width, dpi);
        let mut start = left;
        let mut best = None;
        let mut delta = i32::MAX;
        for &(end, next) in spans.iter().chain([(right, right)].iter()) {
            if end.min(right) - start >= w {
                let x = (bar.l + px(anchor, dpi)).clamp(start, end.min(right) - w);
                let d = (x - bar.l - px(anchor, dpi)).abs();
                if d < delta {
                    delta = d;
                    best = Some(Rect::xywh(
                        x,
                        bar.t + (bar.h() - px(HEIGHT, dpi)) / 2,
                        w,
                        px(HEIGHT, dpi),
                    ));
                }
            }
            start = start.max(next);
        }
        if best.is_some() {
            return best;
        }
    }
    None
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
        let b = buttons(hwnd);
        let fit = fit(bar, dpi, &b, 148);
        println!(
            "taskbar {bar:?}, DPI {dpi}, buttons {b:?}, overlay {fit:?}, visible={}",
            geometry().is_ok()
        );
        assert!(fit.is_some());
    }
}
