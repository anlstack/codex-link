use crate::quality::Sample;
use std::ptr::{null, null_mut};
use std::time::{Instant, SystemTime};

type Http = isize;
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Http;
    fn WinHttpSetTimeouts(h: Http, dns: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(h: Http, host: *const u16, port: u16, reserved: u32) -> Http;
    fn WinHttpOpenRequest(
        h: Http,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> Http;
    fn WinHttpSetOption(h: Http, option: u32, data: *const u32, len: u32) -> i32;
    fn WinHttpSendRequest(
        h: Http,
        headers: *const u16,
        len: u32,
        body: *const u8,
        size: u32,
        total: u32,
        ctx: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(h: Http, reserved: *mut u8) -> i32;
    fn WinHttpReadData(h: Http, buf: *mut u8, size: u32, read: *mut u32) -> i32;
    fn WinHttpQueryOption(h: Http, option: u32, buf: *mut Connection, size: *mut u32) -> i32;
    fn WinHttpQueryHeaders(
        h: Http,
        info: u32,
        name: *const u16,
        data: *mut u32,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpWebSocketCompleteUpgrade(h: Http, ctx: usize) -> Http;
    fn WinHttpWebSocketShutdown(h: Http, status: u16, reason: *const u8, len: u32) -> u32;
    fn WinHttpCloseHandle(h: Http) -> i32;
}

struct Handle(Http);
fn last_error() -> u32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(-1) as u32
}
fn checked(ok: i32) -> Result<(), u32> {
    if ok == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}
impl Handle {
    fn new(raw: Http) -> Result<Self, u32> {
        if raw == 0 {
            Err(last_error())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

// Probe a small public resource. Do not follow redirects to a captive portal,
// reuse login cookies, disable certificate verification or call inference APIs.
fn fetch<T>(
    host: &str,
    path: &str,
    ws: bool,
    receive: impl FnOnce(Http, u16) -> Result<T, u32>,
) -> Result<T, u32> {
    const AUTOMATIC_PROXY: u32 = 4;
    const SECURE: u32 = 0x0080_0000;
    const DISABLE_FEATURE: u32 = 63;
    const DISABLE_COOKIES_AND_REDIRECTS: u32 = 1 | 2;
    const UPGRADE_TO_WEB_SOCKET: u32 = 114;
    const STATUS_CODE_AS_NUMBER: u32 = 19 | 0x2000_0000;
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide(concat!("AILinkCheck/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        checked(WinHttpSetTimeouts(session.0, 3500, 4000, 4000, 6500))?;
        let conn = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let path = wide(path);
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            SECURE,
        ))?;
        checked(WinHttpSetOption(
            req.0,
            DISABLE_FEATURE,
            &DISABLE_COOKIES_AND_REDIRECTS,
            4,
        ))?;
        if ws {
            checked(WinHttpSetOption(req.0, UPGRADE_TO_WEB_SOCKET, null(), 0))?;
        }
        checked(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0))?;
        checked(WinHttpReceiveResponse(req.0, null_mut()))?;
        let (mut code, mut size) = (0, 4);
        checked(WinHttpQueryHeaders(
            req.0,
            STATUS_CODE_AS_NUMBER,
            null(),
            &mut code,
            &mut size,
            null_mut(),
        ))?;
        receive(req.0, code as u16)
    }
}

fn request(
    target: crate::providers::Provider,
    ws: bool,
    local: &mut Option<[u8; 128]>,
) -> Result<u16, u32> {
    let path = if ws { "/" } else { "/robots.txt" };
    fetch(target.host(), path, ws, |req, code| unsafe {
        const CONNECTION_INFO: u32 = 93;
        let mut size = std::mem::size_of::<Connection>() as u32;
        let mut info: Connection = std::mem::zeroed();
        info.size = size;
        if WinHttpQueryOption(req, CONNECTION_INFO, &mut info, &mut size) != 0 {
            *local = Some(info.local);
        }
        if ws && code == 101 {
            let upgraded = Handle::new(WinHttpWebSocketCompleteUpgrade(req, 0))?;
            WinHttpWebSocketShutdown(upgraded.0, 1000, null(), 0);
        }
        Ok(code)
    })
}

// The response can contain the caller's IP. Only return the display fields.
pub fn exit_location() -> Option<crate::geo::Place> {
    fetch("api.ip.sb", "/geoip", false, |req, status| {
        if status != 200 {
            return Ok(None);
        }
        let start = Instant::now();
        let mut buf = [0u8; 2048];
        let mut body = Vec::new();
        while start.elapsed().as_secs() < 8 {
            let mut n = 0;
            checked(unsafe { WinHttpReadData(req, buf.as_mut_ptr(), buf.len() as u32, &mut n) })?;
            if n == 0 {
                return Ok(crate::geo::parse(&body));
            }
            if body.len() + n as usize > 16 * 1024 {
                break;
            }
            body.extend_from_slice(&buf[..n as usize]);
        }
        Ok(None)
    })
    .ok()
    .flatten()
}

// WINHTTP_CONNECTION_INFO, including SOCKADDR_STORAGE alignment on Windows.
#[repr(C, align(8))]
struct Connection {
    size: u32,
    pad: u32,
    local: [u8; 128],
    remote: [u8; 128],
}
pub struct Measurement {
    pub sample: Sample,
    pub finished: SystemTime,
    pub via: &'static str,
}
pub fn measure(target: crate::providers::Provider, ws: bool) -> Measurement {
    let start = Instant::now();
    let mut local = None;
    let result = request(target, ws, &mut local);
    let finished = SystemTime::now();
    let sample = Sample {
        when: Instant::now(),
        ms: start.elapsed().as_millis().min(u32::MAX as u128) as u32,
        result,
    };
    let via = local
        .as_ref()
        .and_then(crate::link::source)
        .unwrap_or("未知");
    Measurement {
        sample,
        finished,
        via,
    }
}

pub fn ws_label(sample: Sample) -> String {
    if sample.result == Ok(101) {
        "握手成功".to_string()
    } else {
        format!("未确认 · {}", sample.reason())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "IP.SB will see the public exit IP. Run only with permission."]
    fn public_exit() {
        let place = exit_location().expect("No usable IP.SB location");
        let mut lookup = crate::geo::Lookup::default();
        let id = lookup.start(Instant::now(), true).unwrap();
        lookup.finish(id, Some(place));
        println!("Exit: {}", lookup.detail());
    }

    #[test]
    #[ignore = "Contacts all three public AI sites"]
    fn public_network() {
        for target in crate::providers::ALL {
            let s = measure(target, false).sample;
            println!("{}: {} in {} ms", target.name(), s.reason(), s.ms);
            assert!(s.result.is_ok(), "no HTTPS response from {}", target.name());
        }
    }
    #[test]
    #[ignore = "Contacts the public ChatGPT WebSocket endpoint"]
    fn public_ws() {
        let w = measure(crate::providers::Provider::Codex, true).sample;
        println!("WS: {} in {} ms", ws_label(w), w.ms);
    }
}
