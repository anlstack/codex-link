// Local interface observations. No device names, network names or addresses
// leave this module, including in the debug output used by offline tests.
use crate::win::{wide, H};
use std::{
    mem::size_of,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::SystemTime,
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub medium: &'static str,
    pub signal: Option<u32>,
    pub band: &'static str,
    pub receive: Option<u64>,
    pub transmit: Option<u64>,
    pub wired_receive: Option<u64>,
    pub wired_transmit: Option<u64>,
    pub service: &'static str,
    pub gp_up: Option<bool>,
}

#[repr(C)]
struct Interface {
    luid: u64,
    index: u32,
    guid: [u32; 4],
    alias: [u16; 257],
    description: [u16; 257],
    mac_len: u32,
    addresses: [u8; 64],
    mtu: u32,
    kind: u32,
    tunnel: u32,
    media: u32,
    physical: u32,
    access: u32,
    direction: u32,
    flags: u8,
    status: u32,
    admin: u32,
    media_state: u32,
    network: [u32; 4],
    connection: u32,
    tx: u64,
    rx: u64,
    counters: [u64; 18],
}
#[repr(C)]
struct Unicast {
    address: [u8; 28],
    luid: u64,
    index: u32,
    prefix: u32,
    suffix: u32,
    valid: u32,
    preferred: u32,
    bits: u8,
    skip: u8,
    dad: u32,
    scope: u32,
    created: u64,
}
const _: () = assert!(size_of::<Interface>() == 1352 && size_of::<Unicast>() == 80);

#[link(name = "iphlpapi")]
extern "system" {
    fn GetIfTable2(table: *mut *mut u8) -> u32;
    fn GetUnicastIpAddressTable(family: u16, table: *mut *mut u8) -> u32;
    fn FreeMibTable(table: *mut u8);
    fn NotifyIpInterfaceChange(
        family: u16,
        callback: extern "system" fn(H, H, u32),
        ctx: H,
        initial: u8,
        handle: *mut H,
    ) -> u32;
    fn CancelMibChangeNotify2(handle: H) -> u32;
}
struct Table(*mut u8);
impl Drop for Table {
    fn drop(&mut self) {
        unsafe { FreeMibTable(self.0) }
    }
}
impl Table {
    // Both MIB tables have a DWORD count followed by 8-byte aligned rows.
    unsafe fn rows<T>(&self) -> &[T] {
        let n = *self.0.cast::<u32>() as usize;
        std::slice::from_raw_parts(self.0.add(8).cast(), n)
    }
}
fn interfaces() -> Option<Table> {
    let mut p = null_mut();
    (unsafe { GetIfTable2(&mut p) } == 0 && !p.is_null()).then(|| Table(p))
}
impl Interface {
    fn medium(&self) -> &'static str {
        let end = self.description.iter().position(|&x| x == 0).unwrap_or(257);
        let desc = String::from_utf16_lossy(&self.description[..end]).to_ascii_lowercase();
        if desc.contains("pangp") || desc.contains("globalprotect") {
            return "GlobalProtect";
        }
        if self.kind == 24 {
            return "本机代理";
        }
        if self.flags & 3 != 1 {
            return "其他";
        }
        match self.kind {
            71 => "Wi-Fi",
            6 => "有线",
            _ => "其他",
        }
    }
}

fn ip(addr: &[u8]) -> Option<&[u8]> {
    match u16::from_ne_bytes([addr[0], addr[1]]) {
        2 => Some(&addr[4..8]),
        23 => Some(&addr[8..24]),
        _ => None,
    }
}

// WinHTTP's local socket address, not the preferred default route. It may
// represent a proxy. Never assume a successful probe used the VPN.
pub fn source(local: &[u8; 128]) -> Option<&'static str> {
    let target = ip(local)?;
    let mut p = null_mut();
    if unsafe { GetUnicastIpAddressTable(0, &mut p) } != 0 || p.is_null() {
        return None;
    }
    let table = Table(p);
    let mut matches = unsafe { table.rows::<Unicast>() }
        .iter()
        .filter(|a| ip(&a.address) == Some(target));
    let idx = matches.next()?.index;
    if matches.next().is_some() {
        return None;
    }
    let list = interfaces()?;
    unsafe { list.rows::<Interface>() }
        .iter()
        .find(|i| i.index == idx)
        .map(Interface::medium)
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenSCManagerW(machine: H, db: H, access: u32) -> H;
    fn OpenServiceW(manager: H, name: *const u16, access: u32) -> H;
    fn QueryServiceStatus(service: H, status: *mut [u32; 7]) -> i32;
    fn CloseServiceHandle(h: H) -> i32;
}
fn service() -> &'static str {
    unsafe {
        let mgr = OpenSCManagerW(0, 0, 1);
        if mgr == 0 {
            return "未知";
        }
        let svc = OpenServiceW(mgr, wide("PanGPS").as_ptr(), 4);
        let err = crate::win::GetLastError();
        CloseServiceHandle(mgr);
        if svc == 0 {
            return if err == 1060 { "未安装" } else { "未知" };
        }
        let mut s = [0; 7];
        let ok = QueryServiceStatus(svc, &mut s);
        CloseServiceHandle(svc);
        match (ok, s[1]) {
            (0, _) => "未知",
            (_, 4) => "运行中",
            (_, 1) => "已停止",
            _ => "切换中",
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> H;
    fn GetProcAddress(lib: H, name: *const u8) -> *const ();
    fn FreeLibrary(lib: H) -> i32;
}
struct Library(H);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
type Notify = unsafe extern "system" fn(*const u32, H);
struct Wlan {
    _library: Library,
    handle: H,
    close: unsafe extern "system" fn(H, H) -> u32,
    query: unsafe extern "system" fn(H, *const [u32; 4], u32, H, *mut u32, *mut *mut u32, H) -> u32,
    free: unsafe extern "system" fn(*mut u32),
}
impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle, 0);
        }
    }
}
impl Wlan {
    fn open() -> Option<Self> {
        unsafe {
            let module = LoadLibraryExW(wide("wlanapi.dll").as_ptr(), 0, 0x800);
            if module == 0 {
                return None;
            }
            let library = Library(module);
            macro_rules! function {
                ($name:literal,$ty:ty) => {{
                    let p = GetProcAddress(module, concat!($name, "\0").as_ptr());
                    if p.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*const (), $ty>(p)
                }};
            }
            let open = function!(
                "WlanOpenHandle",
                unsafe extern "system" fn(u32, H, *mut u32, *mut H) -> u32
            );
            let close = function!("WlanCloseHandle", unsafe extern "system" fn(H, H) -> u32);
            let query = function!(
                "WlanQueryInterface",
                unsafe extern "system" fn(
                    H,
                    *const [u32; 4],
                    u32,
                    H,
                    *mut u32,
                    *mut *mut u32,
                    H,
                ) -> u32
            );
            let free = function!("WlanFreeMemory", unsafe extern "system" fn(*mut u32));
            let register = function!(
                "WlanRegisterNotification",
                unsafe extern "system" fn(H, u32, i32, Notify, H, H, H) -> u32
            );
            let mut handle = 0;
            if open(2, 0, &mut 0, &mut handle) != 0 {
                return None;
            }
            register(handle, 8, 1, wifi_changed, 0, 0, 0);
            Some(Self {
                _library: library,
                handle,
                close,
                query,
                free,
            })
        }
    }
}

static CHANGED: AtomicBool = AtomicBool::new(false);
static WIFI_EVENTS: Mutex<Vec<(SystemTime, &'static str)>> = Mutex::new(Vec::new());
extern "system" fn ip_changed(_: H, _: H, _: u32) {
    CHANGED.store(true, Ordering::Release);
}
unsafe extern "system" fn wifi_changed(info: *const u32, _: H) {
    if info.is_null() || *info != 8 {
        return;
    }
    let label = match *info.add(1) {
        10 => "Wi-Fi 连接完成",
        11 => "Wi-Fi 连接尝试失败",
        21 => "Wi-Fi 已断开",
        _ => return,
    };
    if let Ok(mut queue) = WIFI_EVENTS.lock() {
        if queue.len() < 256 {
            queue.push((SystemTime::now(), label));
        }
    }
    CHANGED.store(true, Ordering::Release);
}
pub fn wifi_events() -> Vec<(SystemTime, &'static str)> {
    WIFI_EVENTS
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}
pub fn changed() -> bool {
    CHANGED.swap(false, Ordering::AcqRel)
}

pub struct Watch {
    wlan: Option<Wlan>,
    listener: H,
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            if self.listener != 0 {
                CancelMibChangeNotify2(self.listener);
            }
        }
    }
}
impl Watch {
    pub fn new() -> Self {
        let wlan = Wlan::open();
        let mut listener = 0;
        unsafe {
            if NotifyIpInterfaceChange(0, ip_changed, 0, 0, &mut listener) != 0 {
                listener = 0;
            }
        }
        Self { wlan, listener }
    }
    // Query signal metadata only. Don't request SSID, BSSID or a WLAN scan.
    fn query(&self, guid: &[u32; 4], opcode: u32) -> Option<Vec<u32>> {
        let wlan = self.wlan.as_ref()?;
        let (mut n, mut p) = (0, null_mut());
        unsafe {
            if (wlan.query)(wlan.handle, guid, opcode, 0, &mut n, &mut p, 0) != 0 || p.is_null() {
                return None;
            }
            let words = std::slice::from_raw_parts(p, (n as usize / 4).min(8)).to_vec();
            (wlan.free)(p);
            Some(words)
        }
    }
    fn radio(&self, guid: &[u32; 4], out: &mut Link) {
        if let Some(q) = self.query(guid, 19) {
            out.signal = q.get(1).copied().filter(|&v| v <= 100);
            if q.get(5) == Some(&1) {
                if let Some(&v) = q.get(7) {
                    out.band = frequency(v);
                }
            } else if q.get(5).is_some_and(|&n| n > 1) {
                out.band = "多频段";
            }
        }
        if out.signal.is_none() {
            if let Some(rssi) = self
                .query(guid, 0x10000102)
                .and_then(|v| v.first().copied())
            {
                let dbm = rssi as i32;
                if (-120..=-1).contains(&dbm) {
                    out.signal = Some(((dbm + 100) * 2).clamp(0, 100) as u32);
                }
            }
        }
        if out.band.is_empty() {
            // Older WLAN drivers expose a channel, not the center frequency.
            out.band = match self.query(guid, 8).and_then(|v| v.first().copied()) {
                Some(1..=14) => "约 2.4 GHz",
                Some(32..=177) => "约 5 GHz",
                _ => "未知",
            };
        }
    }
    pub fn read(&self, vpn: bool) -> Link {
        let mut out = Link {
            medium: "未知",
            service: if vpn { service() } else { "" },
            ..Link::default()
        };
        let Some(table) = interfaces() else {
            return out;
        };
        let (mut wifi, mut wired) = (None, None);
        let mut others = false;
        for i in unsafe { table.rows::<Interface>() } {
            let active = i.status == 1 && i.media_state != 2;
            match i.medium() {
                "GlobalProtect" if vpn => out.gp_up = Some(active || out.gp_up == Some(true)),
                "Wi-Fi" if active => wifi = Some(i),
                "有线" if active => wired = Some(i),
                "其他" if active && i.flags & 1 != 0 => others = true,
                _ => {}
            }
        }
        out.medium = match (wifi, wired) {
            (Some(_), Some(_)) => "Wi-Fi + 有线",
            (Some(_), None) => "Wi-Fi",
            (None, Some(_)) => "有线",
            _ if others => "其他",
            _ => "未连接",
        };
        let speed = |v: u64| (v > 0 && v != u64::MAX).then_some(v / 1000);
        if let Some(i) = wifi {
            self.radio(&i.guid, &mut out);
            out.receive = speed(i.rx);
            out.transmit = speed(i.tx);
        }
        if let Some(i) = wired {
            out.wired_receive = speed(i.rx);
            out.wired_transmit = speed(i.tx);
        }
        out
    }
}
fn frequency(value: u32) -> &'static str {
    match if value > 100000 { value / 1000 } else { value } {
        2400..=2500 => "2.4 GHz",
        4900..=5924 => "5 GHz",
        5925..=7125 => "6 GHz",
        _ => "未知",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_reconnection_retains_both_events() {
        unsafe {
            wifi_changed([8, 21].as_ptr(), 0);
            wifi_changed([8, 10].as_ptr(), 0);
        }
        assert!(changed());
        let events = wifi_events();
        assert_eq!(
            events.iter().map(|e| e.1).collect::<Vec<_>>(),
            ["Wi-Fi 已断开", "Wi-Fi 连接完成"]
        );
        assert!(events[0].0 <= events[1].0);
        assert!(wifi_events().is_empty());
    }
    #[test]
    fn adapters() {
        let mut i: Interface = unsafe { std::mem::zeroed() };
        i.kind = 6;
        assert_eq!(i.medium(), "其他");
        i.flags = 1;
        assert_eq!(i.medium(), "有线");
        i.kind = 71;
        assert_eq!(i.medium(), "Wi-Fi");
        crate::win::copy_text(&mut i.description, "PANGP Virtual Ethernet Adapter Secure");
        assert_eq!(i.medium(), "GlobalProtect");
        assert_eq!(frequency(2462000), "2.4 GHz");
        assert_eq!(frequency(5885), "5 GHz");
        assert_eq!(frequency(6055), "6 GHz");
    }
    #[test]
    #[ignore = "Read-only local network interfaces, no external traffic"]
    fn local_interfaces() {
        let observed = Watch::new().read(true);
        println!("{observed:?}");
        assert_ne!(observed.medium, "未知");
        let mut addr = [0; 128];
        addr[0] = 2;
        addr[4] = 127;
        addr[7] = 1;
        assert_eq!(source(&addr), Some("本机代理"));
    }
}
