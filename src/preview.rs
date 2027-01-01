//! Render the same GDI panels used in the app, without reading the desktop.
//! Run explicitly from the repository root with cargo test preview_png -- --ignored.
use super::*;

#[repr(C)]
struct Startup {
    version: u32,
    callback: usize,
    suppress_thread: i32,
    suppress_codecs: i32,
}
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> H;
    fn GetProcAddress(module: H, name: *const u8) -> *const ();
    fn FreeLibrary(module: H) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: H) -> H;
    fn ReleaseDC(hwnd: H, dc: H) -> i32;
}
// CLSID of the built-in Windows PNG encoder, as little-endian DWORDs.
const PNG: [u32; 4] = [0x557cf406, 0x11d31a04, 0x0000739a, 0x2ef31ef8];
fn render(view: &View, panel: bool, name: &str) {
    let (w, h) = if panel {
        (WIDTH, HEIGHT)
    } else {
        (taskbar::FULL, taskbar::HEIGHT)
    };
    let dpi = 192;
    let r = Rect::xywh(0, 0, px(w, dpi), px(h, dpi));
    let suffix = crate::i18n::tr("", "-en");
    let path = wide(&format!("assets/{name}{suffix}.png"));
    unsafe {
        let module = LoadLibraryExW(wide("gdiplus.dll").as_ptr(), 0, 0x800);
        assert_ne!(module, 0);
        macro_rules! function {
            ($name:literal,$ty:ty) => {{
                let ptr = GetProcAddress(module, concat!($name, "\0").as_ptr());
                assert!(!ptr.is_null());
                std::mem::transmute::<*const (), $ty>(ptr)
            }};
        }
        let init = function!(
            "GdiplusStartup",
            unsafe extern "system" fn(*mut usize, *const Startup, usize) -> i32
        );
        let create = function!(
            "GdipCreateBitmapFromHBITMAP",
            unsafe extern "system" fn(H, H, *mut H) -> i32
        );
        let save = function!(
            "GdipSaveImageToFile",
            unsafe extern "system" fn(H, *const u16, *const [u32; 4], usize) -> i32
        );
        let dispose = function!("GdipDisposeImage", unsafe extern "system" fn(H) -> i32);
        let shutdown = function!("GdiplusShutdown", unsafe extern "system" fn(usize));
        let start = Startup {
            version: 1,
            callback: 0,
            suppress_thread: 0,
            suppress_codecs: 0,
        };
        let mut token = 0;
        assert_eq!(init(&mut token, &start, 0), 0);
        let screen = GetDC(0);
        assert_ne!(screen, 0);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, r.w(), r.h());
        ReleaseDC(0, screen);
        assert_ne!(dc, 0);
        assert_ne!(bmp, 0);
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, 1);
        let brush = CreateSolidBrush(if view.dark { 0x001b1510 } else { 0x00fffdfb });
        FillRect(dc, &r, brush);
        DeleteObject(brush);
        let c = Canvas::new(dc, dpi, panel, view);
        if panel {
            c.panel(view)
        } else {
            c.widget(w, view)
        }
        SelectObject(dc, old);
        DeleteDC(dc);
        let mut image = 0;
        let result = create(bmp, 0, &mut image);
        let saved = if result == 0 {
            let code = save(image, path.as_ptr(), &PNG, 0);
            dispose(image);
            code
        } else {
            result
        };
        DeleteObject(bmp);
        shutdown(token);
        FreeLibrary(module);
        assert_eq!(saved, 0, "could not save {name}");
    }
}

#[test]
#[ignore = "Writes documentation screenshots from synthetic data only"]
fn preview_png() {
    for language in [
        crate::i18n::Language::Chinese,
        crate::i18n::Language::English,
    ] {
        language.apply();
        preview_language();
    }
    crate::i18n::Language::Chinese.apply();
}
fn preview_language() {
    let mut v = View::default();

    v.report.ready = true;
    v.report.logging = true;
    v.report.link.medium = "Wi-Fi";
    v.report.link.band = "5 GHz";
    v.report.link.signal = Some(96);
    let now = Instant::now();
    for (i, ms) in [
        125, 146, 153, 132, 165, 161, 184, 147, 153, 112, 118, 123, 128, 157, 141, 158, 168, 132,
        141, 128,
    ]
    .into_iter()
    .enumerate()
    {
        v.active_mut().history.push(Sample {
            when: now - Duration::from_secs((19 - i) as u64 * 30),
            result: Ok(200),
            ms,
        });
    }
    v.active_mut().ws = Some(Sample {
        when: now,
        result: Ok(101),
        ms: 153,
    });
    render(&v, true, "overview");
    render(&v, false, "taskbar");
    v.dark = true;
    v.appearance.vpn = true;
    v.report.link.service = "运行中";
    v.report.gp.tunnel = "已连接";
    v.report.gp.protocol = "IPSec";
    v.active_mut().dialogue = Some((Outcome::Ok, Duration::from_millis(3920), now));
    v.appearance.geo = true;
    let id = v.location.start(Instant::now(), true).unwrap();
    v.location.finish(
        id,
        crate::geo::parse(br#"{"country_code":"SG","country":"Singapore"}"#),
    );
    render(&v, true, "verification");
    let mut batch = Comparison {
        started: "16:32:08".into(),
        ..Default::default()
    };
    for p in ALL {
        batch.record(
            p,
            Sample {
                when: Instant::now(),
                ms: [326, 418, 6000][p.index()],
                result: if p == Provider::Gemini {
                    Err(12002)
                } else {
                    Ok(200)
                },
            },
        );
    }
    v.comparison = Some(batch);
    render(&v, true, "comparison");
}
