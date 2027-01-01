// One local writer owns the log and network monitors. Neither disk access nor
// collecting interface metadata runs on the window thread.
use crate::{
    gateway::{Status, Tracker},
    link::{self, Link, Watch},
    probe::Measurement,
    quality::Summary,
};
use std::{
    collections::VecDeque,
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[repr(C)]
#[derive(Default)]
struct Calendar {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}
#[link(name = "kernel32")]
extern "system" {
    fn FileTimeToSystemTime(ft: *const u64, time: *mut Calendar) -> i32;
    fn SystemTimeToFileTime(time: *const Calendar, ft: *mut u64) -> i32;
    fn SystemTimeToTzSpecificLocalTime(
        tz: isize,
        utc: *const Calendar,
        local: *mut Calendar,
    ) -> i32;
}
struct Clock {
    day: String,
    time: String,
    zone: String,
}
fn clock(at: SystemTime) -> Clock {
    let ticks = at
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
        * 10_000
        + 116444736000000000;
    let (mut utc, mut local, mut shifted) = (Calendar::default(), Calendar::default(), 0u64);
    unsafe {
        FileTimeToSystemTime(&ticks, &mut utc);
        SystemTimeToTzSpecificLocalTime(0, &utc, &mut local);
        SystemTimeToFileTime(&local, &mut shifted);
    }
    let minutes = (shifted as i64 - ticks as i64) / 600_000_000;
    let c = local;
    let day = format!("{:04}-{:02}-{:02}", c.year, c.month, c.day);
    let time = format!(
        "{day} {:02}:{:02}:{:02}.{:03}",
        c.hour, c.minute, c.second, c.millis
    );
    let zone = format!(
        "UTC{}{:02}:{:02}",
        if minutes < 0 { '-' } else { '+' },
        minutes.abs() / 60,
        minutes.abs() % 60
    );
    Clock { day, time, zone }
}
pub fn local_time() -> String {
    clock(SystemTime::now()).time[11..19].to_owned()
}

pub fn directory() -> Option<PathBuf> {
    let base = PathBuf::from(env::var_os("LOCALAPPDATA")?);
    base.is_absolute()
        .then(|| base.join("CodexLink").join("logs"))
}
pub fn today(dir: &Path) -> PathBuf {
    dir.join(format!("{}-ai.csv", clock(SystemTime::now()).day))
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    // In-memory only. Distinguish reconnections to another Wi-Fi with the same band.
    pub network_revision: u64,
    pub link: Link,
    pub gp: Status,
    pub logging: bool,
    pub ready: bool,
}
impl Report {
    pub fn network(&self) -> String {
        let mut s = crate::i18n::label(self.link.medium).to_owned();
        if !self.link.band.is_empty() && self.link.band != "未知" {
            s.push_str(" · ");
            s.push_str(crate::i18n::label(self.link.band));
        }
        if let Some(p) = self.link.signal {
            s.push_str(&format!(" · {p}%"));
        }
        if s.is_empty() {
            crate::i18n::label("读取中…").into()
        } else {
            s
        }
    }
    pub fn vpn(&self) -> String {
        match self.gp.protocol {
            "IPSec" | "SSL" => format!(
                "{} · {}",
                crate::i18n::label(self.gp.tunnel),
                self.gp.protocol
            ),
            _ if !self.ready => crate::i18n::label("读取中…").into(),
            _ => crate::i18n::label(self.gp.tunnel).into(),
        }
    }
}

pub struct Event {
    at: SystemTime,
    source: Option<String>,
    kind: &'static str,
    detail: String,
    via: &'static str,
    ms: Option<u128>,
    http: Option<u16>,
    error: Option<u32>,
    quality: Option<Summary>,
    platform: &'static str,
    region: String,
}
impl Event {
    pub fn new(kind: &'static str, detail: &'static str) -> Self {
        Self {
            at: SystemTime::now(),
            source: None,
            kind,
            detail: detail.into(),
            via: "",
            ms: None,
            http: None,
            error: None,
            quality: None,
            platform: "",
            region: String::new(),
        }
    }
    pub fn target(mut self, target: crate::providers::Provider, region: Option<&str>) -> Self {
        self.platform = target.name();
        if let Some(code) =
            region.filter(|code| code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()))
        {
            self.region = code.to_owned();
        }
        self
    }
    pub fn measurement(m: &Measurement, quality: Option<Summary>) -> Self {
        let mut e = Self::new(
            if quality.is_some() {
                "HTTPS 检测"
            } else {
                "WebSocket 握手"
            },
            "",
        );
        e.at = m.finished;
        e.via = m.via;
        e.ms = Some(m.sample.ms.into());
        e.detail = if quality.is_some() {
            m.sample.reason()
        } else {
            crate::probe::ws_label(m.sample)
        };
        e.http = m.sample.result.ok();
        e.error = m.sample.result.err();
        e.quality = quality;
        e
    }
    pub fn dialogue(
        status: crate::dialog::Outcome,
        elapsed: Duration,
        finished: SystemTime,
    ) -> Self {
        let mut e = Self::new("对话验证", status.label());
        e.ms = Some(elapsed.as_millis());
        e.at = finished;
        e
    }
}

pub(crate) const HEADER:&str="\u{feff}事件时间,发现时间,时区,事件,详情,接入方式,Wi-Fi信号百分比,Wi-Fi频段,Wi-Fi接收速率Kbps,Wi-Fi发送速率Kbps,GP服务,GP虚拟网卡,GP隧道,GP协议,GP日志可读,请求接口,耗时ms,HTTP状态码,WinHTTP错误码,网络状态,响应中位数ms,延迟波动ms,成功率百分比,连续失败次数,有线接收速率Kbps,有线发送速率Kbps,AI平台,出口地区IP.SB\r\n";
fn num<T: ToString>(v: Option<T>) -> String {
    v.map_or_else(String::new, |x| x.to_string())
}
fn yn(b: bool) -> &'static str {
    if b {
        "是"
    } else {
        "否"
    }
}
fn cell(s: String) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}
struct Row {
    day: String,
    body: String,
}
fn encode(e: Event, report: Report, detected: &Clock) -> Row {
    let l = report.link;
    let g = report.gp;
    let q = e.quality.as_ref();
    let at = clock(e.at);
    let fields = [
        e.source.unwrap_or(at.time),
        detected.time.clone(),
        at.zone,
        e.kind.into(),
        e.detail,
        l.medium.into(),
        num(l.signal),
        l.band.into(),
        num(l.receive),
        num(l.transmit),
        l.service.into(),
        match l.gp_up {
            Some(true) => "在线",
            Some(false) => "离线",
            None => "未知",
        }
        .into(),
        g.tunnel.into(),
        g.protocol.into(),
        yn(g.log_readable).into(),
        e.via.into(),
        num(e.ms),
        num(e.http),
        num(e.error),
        q.map_or("", |q| q.title).into(),
        num(q.and_then(|q| q.median)),
        num(q.and_then(|q| q.jitter)),
        num(q.and_then(|q| q.rate)),
        num(q.map(|q| q.failed)),
        num(l.wired_receive),
        num(l.wired_transmit),
        e.platform.into(),
        e.region,
    ];
    // File day is the observation day. A late vendor event retains its own time.
    Row {
        day: detected.day.clone(),
        body: fields.map(cell).join(",") + "\r\n",
    }
}

fn append(dir: &Path, row: &Row) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}-ai.csv", row.day));
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if file.metadata()?.len() == 0 {
        file.write_all(HEADER.as_bytes())?;
    }
    file.write_all(row.body.as_bytes())
}

#[derive(Default)]
struct Writer {
    pending: VecDeque<Row>,
}
impl Writer {
    fn enqueue(&mut self, row: Row) {
        // Bounded retry buffer for a CSV temporarily locked by a spreadsheet.
        if self.pending.len() >= 4096 {
            self.pending.pop_front();
        }
        self.pending.push_back(row);
    }
    fn flush(&mut self, dir: Option<&Path>) -> bool {
        let Some(dir) = dir else { return false };
        while let Some(row) = self.pending.front() {
            if append(dir, row).is_err() {
                return false;
            }
            self.pending.pop_front();
        }
        true
    }
}

enum Request {
    Retain(crate::retention::Retention),
    Clean(Sender<crate::retention::Outcome>),
    Record(Event),
    Settings { logging: bool, vpn: bool },
}

pub struct Journal {
    tx: Sender<Request>,
    reports: Receiver<Report>,
    worker: Option<JoinHandle<()>>,
}
impl Journal {
    pub fn start(logging: bool, vpn: bool) -> Self {
        Self::at(directory(), logging, vpn)
    }
    pub fn retain(&self, policy: crate::retention::Retention) {
        let _ = self.tx.send(Request::Retain(policy));
    }
    pub fn clean(&self, reply: Sender<crate::retention::Outcome>) {
        let _ = self.tx.send(Request::Clean(reply));
    }
    pub fn configure(&self, logging: bool, vpn: bool) {
        let _ = self.tx.send(Request::Settings { logging, vpn });
    }
    fn at(dir: Option<PathBuf>, logging: bool, vpn: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let (reply, reports) = mpsc::channel();
        let worker = thread::spawn(move || monitor(rx, reply, dir, logging, vpn));
        Self {
            tx,
            reports,
            worker: Some(worker),
        }
    }
    pub fn send(&self, event: Event) {
        let _ = self.tx.send(Request::Record(event));
    }
    pub fn latest(&self) -> Option<Report> {
        self.reports.try_iter().last()
    }
}
impl Drop for Journal {
    fn drop(&mut self) {
        self.send(Event::new("程序退出", "正常退出"));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn monitor(
    rx: Receiver<Request>,
    reply: Sender<Report>,
    dir: Option<PathBuf>,
    mut logging: bool,
    mut vpn: bool,
) {
    let watch = Watch::new();
    let mut gp = Tracker::new();
    let mut writer = Writer::default();
    let mut schedule = crate::retention::Schedule::default();
    let mut last = Report::default();
    let mut next = Instant::now();
    let mut incoming = Some(Event::new("程序启动", crate::VERSION_LABEL));
    loop {
        let stop = incoming.as_ref().is_some_and(|e| e.kind == "程序退出");
        let dirty = link::changed();
        if dirty || Instant::now() >= next || incoming.is_some() {
            let l = watch.read(vpn);
            let (alerts, g) = if vpn && l.service != "未安装" {
                (gp.poll(), gp.status(l))
            } else {
                (Vec::new(), Status::default())
            };
            let wifi = link::wifi_events();
            let changed = dirty
                || !wifi.is_empty()
                || last.link.medium != l.medium
                || last.link.gp_up != l.gp_up
                || last.gp.tunnel != g.tunnel;
            let mut current = Report {
                network_revision: last.network_revision.wrapping_add(u64::from(changed)),
                link: l,
                gp: g,
                logging: true,
                ready: true,
            };
            let now = clock(SystemTime::now());
            schedule.run(dir.as_deref(), &now.day, false, |day| {
                writer.pending.iter().any(|r| r.day == day)
            });
            let mut record = |e| {
                if logging {
                    writer.enqueue(encode(e, current, &now));
                }
            };
            for (at, label) in wifi {
                let mut e = Event::new("无线网络事件", label);
                e.at = at;
                record(e);
            }
            for (at, label) in alerts {
                let mut e = Event::new("GlobalProtect 事件", label);
                e.source = Some(at);
                record(e);
            }
            if last.ready {
                if last.link.medium != l.medium || last.link.band != l.band {
                    record(Event::new("网络变化", "接入方式或频段变化"));
                }
                if vpn
                    && (last.link.service != l.service
                        || last.link.gp_up != l.gp_up
                        || last.gp != g)
                {
                    record(Event::new("GlobalProtect 状态变化", g.tunnel));
                }
            }
            if let Some(event) = incoming.take() {
                record(event);
            }
            current.logging = logging && writer.flush(dir.as_deref());
            if current != last {
                let _ = reply.send(current);
                last = current;
            }
            next = Instant::now() + Duration::from_secs(2);
        }
        if stop {
            break;
        }
        incoming = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Request::Record(e)) => Some(e),
            Ok(Request::Retain(policy)) => {
                schedule.policy = policy;
                next = Instant::now();
                None
            }
            Ok(Request::Clean(reply)) => {
                let today = clock(SystemTime::now()).day;
                let _ = reply.send(schedule.run(dir.as_deref(), &today, true, |day| {
                    writer.pending.iter().any(|r| r.day == day)
                }));
                None
            }
            Ok(Request::Settings {
                logging: enabled,
                vpn: inspect,
            }) => {
                if inspect != vpn {
                    gp = Tracker::new();
                }
                vpn = inspect;
                logging = enabled;
                next = Instant::now();
                None
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::{History, Sample};

    fn footprint() -> (u64, u64, usize, usize) {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetProcessTimes(
                process: crate::win::H,
                born: *mut u64,
                end: *mut u64,
                k: *mut u64,
                u: *mut u64,
            ) -> i32;
            fn GetSystemTimes(idle: *mut u64, k: *mut u64, u: *mut u64) -> i32;
            fn K32GetProcessMemoryInfo(
                process: crate::win::H,
                metrics: *mut usize,
                size: u32,
            ) -> i32;
        }
        let (mut birth, mut end, mut kernel, mut user) = (0, 0, 0, 0);
        // PROCESS_MEMORY_COUNTERS_EX2, x64, including private working set.
        let mut memory = [0usize; 12];
        unsafe {
            assert_ne!(
                GetProcessTimes(-1, &mut birth, &mut end, &mut kernel, &mut user),
                0
            );
            let ticks = kernel + user;
            assert_ne!(GetSystemTimes(&mut birth, &mut kernel, &mut user), 0);
            assert_ne!(
                K32GetProcessMemoryInfo(
                    -1,
                    memory.as_mut_ptr(),
                    std::mem::size_of_val(&memory) as u32
                ),
                0
            );
            (ticks, kernel + user, memory[2], memory[10])
        }
    }
    #[test]
    #[ignore = "20-second worker profile on local hardware, no GUI, no logs or HTTP requests"]
    fn local_worker_profile() {
        let worker = Journal::at(None, false, false);
        thread::sleep(Duration::from_secs(2));
        let (cpu, total, _, _) = footprint();
        let mut reports = 0;
        for _ in 0..20 {
            thread::sleep(Duration::from_secs(1));
            if worker.latest().is_some() {
                reports += 1;
            }
        }
        let (used, all, working, private) = footprint();
        assert!(reports > 0 && all > total);
        println!("20s local worker CPU {:.4}% of machine, working set {:.2} MiB, private working set {:.2} MiB",
             100. * (used - cpu) as f64 / (all-total) as f64,
             working as f64/1048576.,private as f64/1048576.);
    }

    #[test]
    fn columns_and_day() {
        let mut h = History::default();
        let s = Sample {
            when: Instant::now(),
            ms: 245,
            result: Ok(200),
        };
        h.push(s);
        let m = Measurement {
            sample: s,
            finished: SystemTime::now(),
            via: "Wi-Fi",
        };
        let row = encode(
            Event::measurement(&m, Some(h.summary()))
                .target(crate::providers::Provider::Claude, Some("SG")),
            Report::default(),
            &clock(SystemTime::now()),
        );
        let cols: Vec<_> = row.body.trim_end().split(',').collect();
        assert_eq!(cols.len(), HEADER.split(',').count());
        assert_eq!(&cols[15..19], &["Wi-Fi", "245", "200", ""]);
        assert_eq!(cols[22], "100");
        assert_eq!(&cols[26..], &["Claude", "SG"]);
        assert!(Event::new("", "")
            .target(crate::providers::Provider::Codex, Some("1.2.3.4"))
            .region
            .is_empty());
        assert!(cols[2].starts_with("UTC"));
        assert_eq!(row.day.len(), 10);
        assert_eq!(cols[0].len(), 23);
        assert_eq!(cell("a,\"b\"".into()), "\"a,\"\"b\"\"\"");
    }
    #[test]
    fn event_time_is_not_detection_time() {
        let mut e = Event::new("GlobalProtect 事件", "网关保活超时");
        e.source = Some("2026-01-02 23:59:59.999".into());
        let next = Clock {
            day: "2026-01-03".into(),
            time: "2026-01-03 00:00:00.001".into(),
            zone: "UTC+08:00".into(),
        };
        let row = encode(e, Report::default(), &next);
        assert!(row
            .body
            .starts_with("2026-01-02 23:59:59.999,2026-01-03 00:00:00.001,"));
        assert_eq!(row.day, "2026-01-03");
    }
    #[test]
    fn failure_is_not_a_zero_latency_success() {
        let m = Measurement {
            sample: Sample {
                when: Instant::now(),
                ms: 6500,
                result: Err(12002),
            },
            finished: SystemTime::now(),
            via: "未知",
        };
        let row = encode(
            Event::measurement(&m, None),
            Report::default(),
            &clock(SystemTime::now()),
        );
        assert!(row.body.contains("未知,6500,,12002,"));
        let mut w = Writer::default();
        w.enqueue(row);
        assert!(!w.flush(None));
        assert_eq!(w.pending.len(), 1);
    }
    #[test]
    #[ignore = "Temporary local CSV, no external traffic"]
    fn roundtrip() {
        let dir = env::temp_dir().join(format!("CodexLink-offline-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let legacy = dir.join(format!("{}.csv", clock(SystemTime::now()).day));
        fs::write(&legacy, "legacy content").unwrap();
        let j = Journal::at(Some(dir.clone()), true, false);
        let sample = Sample {
            when: Instant::now(),
            ms: 418,
            result: Ok(200),
        };
        let mut h = History::default();
        h.push(sample);
        j.send(Event::measurement(
            &Measurement {
                sample,
                via: "未知",
                finished: SystemTime::now(),
            },
            Some(h.summary()),
        ));
        j.configure(false, false);
        j.send(Event::new("暂停期间", "不应保存"));
        j.configure(true, false);
        j.send(Event::new("悬窗隐藏", "任务栏空间不足"));
        j.send(Event::new("悬窗恢复", "任务栏可用"));
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            if let Some(r) = j.latest() {
                println!("{r:?}");
                if r.logging {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(40));
        }
        drop(j);
        let file = today(&dir);
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(HEADER));
        assert_eq!(text.matches(HEADER).count(), 1);
        for term in ["程序启动", "HTTPS 检测", "悬窗隐藏", "悬窗恢复", "程序退出"]
        {
            assert!(text.contains(term));
        }
        assert!(text
            .lines()
            .all(|l| l.split(',').count() == HEADER.split(',').count()));
        assert!(!text.contains("暂停期间"));
        assert!(!text.contains("PANGP") && !text.contains("PanGPS.log"));
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "legacy content");
        fs::remove_file(legacy).unwrap();
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
