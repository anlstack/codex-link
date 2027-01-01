// Small subset of the Windows SDK used by this x64 desktop application.
#![allow(non_snake_case)]
use std::mem::{size_of, zeroed};

pub type H = isize;
pub type Color = u32;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[repr(C)]
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl Rect {
    pub fn xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            l: x,
            t: y,
            r: x + w,
            b: y + h,
        }
    }
    pub fn w(self) -> i32 {
        self.r - self.l
    }
    pub fn h(self) -> i32 {
        self.b - self.t
    }
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.l && p.x < self.r && p.y >= self.t && p.y < self.b
    }
}
#[repr(C)]
pub struct Class {
    pub style: u32,
    pub proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    pub cls: i32,
    pub wnd: i32,
    pub instance: H,
    pub icon: H,
    pub cursor: H,
    pub bg: H,
    pub menu: *const u16,
    pub name: *const u16,
}
#[repr(C)]
#[derive(Default)]
pub struct Msg {
    pub hwnd: H,
    pub id: u32,
    pub w: usize,
    pub l: isize,
    pub time: u32,
    pub point: Point,
    pub private: u32,
}
#[repr(C)]
pub struct Paint {
    pub dc: H,
    pub erase: i32,
    pub rect: Rect,
    pub restore: i32,
    pub update: i32,
    pub reserve: [u8; 32],
}
#[repr(C)]
pub struct Tray {
    pub size: u32,
    pub hwnd: H,
    pub id: u32,
    pub flags: u32,
    pub msg: u32,
    pub icon: H,
    pub tip: [u16; 128],
    pub state: u32,
    pub mask: u32,
    pub info: [u16; 256],
    pub version: u32,
    pub title: [u16; 64],
    pub info_flags: u32,
    pub guid: [u32; 4],
    pub balloon_icon: H,
}
impl Tray {
    pub fn new(hwnd: H) -> Self {
        let mut d: Self = unsafe { zeroed() };
        d.size = size_of::<Self>() as u32;
        d.hwnd = hwnd;
        d.id = 1;
        d
    }
}
pub fn copy_text(dst: &mut [u16], s: &str) {
    for (a, b) in dst.iter_mut().zip(s.encode_utf16()) {
        *a = b;
    }
    if let Some(last) = dst.last_mut() {
        *last = 0;
    }
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> H;
    fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> H;
    fn GetProcAddress(module: H, name: *const u8) -> *const ();
    fn FreeLibrary(module: H) -> i32;
    pub fn CreateMutexW(attributes: H, owner: i32, name: *const u16) -> H;
    pub fn GetLastError() -> u32;
    pub fn CloseHandle(h: H) -> i32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    pub fn QueryFullProcessImageNameW(process: H, flags: u32, path: *mut u16, len: *mut u32)
        -> i32;
}
#[link(name = "user32")]
extern "system" {
    pub fn SetProcessDpiAwarenessContext(ctx: H) -> i32;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn GetWindowRect(h: H, rect: *mut Rect) -> i32;
    pub fn GetClientRect(h: H, rect: *mut Rect) -> i32;
    pub fn GetClassNameW(h: H, name: *mut u16, count: i32) -> i32;
    pub fn IsWindowVisible(h: H) -> i32;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> H;
    pub fn SetWindowTextW(hwnd: H, title: *const u16) -> i32;
    pub fn GetWindowThreadProcessId(window: H, pid: *mut u32) -> u32;
    pub fn EnumChildWindows(
        parent: H,
        callback: unsafe extern "system" fn(H, isize) -> i32,
        data: isize,
    ) -> i32;
    pub fn WindowFromPoint(pt: Point) -> H;
    pub fn SetWindowLongPtrW(h: H, index: i32, value: H) -> H;
    pub fn IsChild(parent: H, child: H) -> i32;
    #[cfg(test)]
    pub fn GetWindow(h: H, cmd: u32) -> H;
    pub fn IsWindow(h: H) -> i32;
    pub fn GetForegroundWindow() -> H;
    pub fn GetCursorPos(p: *mut Point) -> i32;
    pub fn GetAsyncKeyState(key: i32) -> i16;
    pub fn SetCapture(hwnd: H) -> H;
    pub fn ReleaseCapture() -> i32;
    pub fn LoadCursorW(inst: H, name: usize) -> H;
    pub fn SetCursor(cursor: H) -> H;
    pub fn RegisterClassW(class: *const Class) -> u16;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        inst: H,
        args: H,
    ) -> H;
    pub fn SetLayeredWindowAttributes(hwnd: H, key: Color, alpha: u8, flags: u32) -> i32;
    pub fn DefWindowProcW(h: H, msg: u32, w: usize, l: isize) -> isize;
    pub fn ShowWindow(hwnd: H, how: i32) -> i32;
    pub fn SetForegroundWindow(hwnd: H) -> i32;
    pub fn SetWindowPos(hwnd: H, after: H, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub fn InvalidateRect(hwnd: H, r: *const Rect, erase: i32) -> i32;
    pub fn DestroyWindow(h: H) -> i32;
    pub fn PostQuitMessage(exit: i32);
    pub fn SetTimer(h: H, id: usize, ms: u32, callback: H) -> usize;
    pub fn PostMessageW(h: H, msg: u32, w: usize, l: isize) -> i32;
    pub fn GetMessageW(msg: *mut Msg, h: H, a: u32, b: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
    pub fn CreatePopupMenu() -> H;
    pub fn AppendMenuW(menu: H, flags: u32, id: usize, label: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: H,
        flags: u32,
        x: i32,
        y: i32,
        unused: i32,
        hwnd: H,
        rect: *const Rect,
    ) -> i32;
    pub fn DestroyMenu(menu: H) -> i32;
    pub fn MessageBoxW(owner: H, text: *const u16, title: *const u16, flags: u32) -> i32;
    pub fn BeginPaint(hwnd: H, p: *mut Paint) -> H;
    pub fn EndPaint(hwnd: H, p: *const Paint) -> i32;
    pub fn FillRect(hdc: H, r: *const Rect, brush: H) -> i32;
    pub fn DrawTextW(hdc: H, text: *const u16, len: i32, r: *mut Rect, flags: u32) -> i32;
    pub fn CreateIcon(
        inst: H,
        w: i32,
        h: i32,
        planes: u8,
        bpp: u8,
        and: *const u8,
        xor: *const u8,
    ) -> H;
    pub fn DestroyIcon(h: H) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(message: u32, data: *const Tray) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(src: H) -> H;
    pub fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H;
    pub fn SelectObject(dc: H, obj: H) -> H;
    pub fn DeleteDC(dc: H) -> i32;
    pub fn DeleteObject(obj: H) -> i32;
    pub fn CreateSolidBrush(color: Color) -> H;
    pub fn CreatePen(style: i32, width: i32, color: Color) -> H;
    pub fn SetBkMode(dc: H, mode: i32) -> i32;
    pub fn SetTextColor(dc: H, color: Color) -> Color;
    pub fn RoundRect(dc: H, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> i32;
    pub fn Ellipse(dc: H, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn MoveToEx(dc: H, x: i32, y: i32, old: *mut Point) -> i32;
    pub fn LineTo(dc: H, x: i32, y: i32) -> i32;
    pub fn BitBlt(dst: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, op: u32)
        -> i32;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> H;
}
#[link(name = "advapi32")]
extern "system" {
    pub(crate) fn RegGetValueW(
        key: H,
        path: *const u16,
        val: *const u16,
        flags: u32,
        ty: H,
        data: *mut u32,
        size: *mut u32,
    ) -> i32;
}
// Peek exclusion is per HWND. Do not change the system setting or the
// preview behavior of the details panel.
pub const WM_DWMCOMPOSITIONCHANGED: u32 = 0x031e;

#[cfg(test)]
thread_local! {
    // This attribute is set-only. Inspect calls made on the test UI thread.
    pub static PEEK_CALLS: std::cell::RefCell<Vec<(H, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn exclude_from_peek(hwnd: H) {
    const DWMWA_EXCLUDED_FROM_PEEK: u32 = 12;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    type SetAttribute = unsafe extern "system" fn(H, u32, *const std::ffi::c_void, u32) -> i32;

    // Optional, like the other dynamically loaded Windows services. No
    // dependency on a DWM import library, and no work on ordinary ticks.
    unsafe {
        let module = LoadLibraryExW(wide("dwmapi.dll").as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module == 0 {
            return;
        }
        let addr = GetProcAddress(module, c"DwmSetWindowAttribute".as_ptr().cast());
        if !addr.is_null() {
            // Win32 DwmSetWindowAttribute signature. The DLL stays loaded for this call.
            let set: SetAttribute = std::mem::transmute(addr);
            let enabled: i32 = 1; // Win32 BOOL
            let _hr = set(
                hwnd,
                DWMWA_EXCLUDED_FROM_PEEK,
                std::ptr::from_ref(&enabled).cast(),
                size_of::<i32>() as u32,
            );
            #[cfg(test)]
            PEEK_CALLS.with(|calls| calls.borrow_mut().push((hwnd, _hr)));
        }
        FreeLibrary(module);
    }
}

pub fn dark_mode() -> bool {
    let mut light = 1;
    unsafe {
        RegGetValueW(
            -2147483647,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("SystemUsesLightTheme").as_ptr(),
            0x10,
            0,
            &mut light,
            &mut 4,
        );
    }
    light == 0
}
pub fn rect(hwnd: H) -> Rect {
    let mut r = Rect::default();
    unsafe {
        GetWindowRect(hwnd, &mut r);
    }
    r
}
pub fn cursor() -> Point {
    let mut p = Point::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}
pub fn px(n: i32, dpi: i32) -> i32 {
    (n * dpi + 48) / 96
}
