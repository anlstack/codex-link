// Follow only known PanGPS lifecycle messages. Never pass a vendor log line,
// hostname, user or arbitrary substring to the journal.
use crate::link::Link;
use std::{
    env,
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Connecting,
    Up,
    Down,
    Restoring,
    Timeout,
    Fallback,
    Ipsec,
    Ssl,
}
impl Marker {
    fn label(self) -> &'static str {
        match self {
            Self::Connecting => "隧道连接中",
            Self::Up => "隧道已连接",
            Self::Down => "隧道已断开",
            Self::Restoring => "隧道恢复中",
            Self::Timeout => "网关保活超时",
            Self::Fallback => "IPSec 失败后回退",
            Self::Ipsec => "IPSec 通道建立",
            Self::Ssl => "SSL 通道建立",
        }
    }
}

fn parse(line: &str) -> Option<(String, Marker)> {
    // PanGPS format: MM/DD/YY HH:mm:ss:SSS. Validate all positions before
    // extracting, so a change of vendor log format cannot leak raw text.
    let bytes = line.as_bytes();
    let stamp = bytes.windows(21).take(100).find(|c| {
        c.iter().enumerate().all(|(i, b)| match i {
            2 | 5 => *b == b'/',
            8 => *b == b' ',
            11 | 14 | 17 => *b == b':',
            _ => b.is_ascii_digit(),
        })
    })?;
    let t = std::str::from_utf8(stamp).ok()?;
    let l = line.to_ascii_lowercase();
    let mark = if l.contains("too many outstanding keepalive") && l.contains("no response") {
        Marker::Timeout
    } else if l.contains("tunnel downtime after keep-alive timeout") {
        Marker::Timeout
    } else if l.contains("ipsec fallback reason") && l.contains("failed") {
        Marker::Fallback
    } else if l.contains("connected ipsec to") {
        Marker::Ipsec
    } else if l.contains("connected ssl tunnel to") {
        Marker::Ssl
    } else if l.contains("restoring vpn connection") {
        Marker::Restoring
    } else if l.contains("tunnel state = disconnected") {
        Marker::Down
    } else if l.contains("tunnel state = connecting") {
        Marker::Connecting
    } else if l.contains("tunnel state = connected") || l.contains("vpn tunnel is connected") {
        Marker::Up
    } else {
        return None;
    };
    Some((
        format!(
            "20{}-{}-{} {}.{}",
            &t[6..8],
            &t[..2],
            &t[3..5],
            &t[9..17],
            &t[18..]
        ),
        mark,
    ))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Status {
    pub tunnel: &'static str,
    pub protocol: &'static str,
    pub log_readable: bool,
}

#[derive(Default)]
pub struct Tracker {
    path: PathBuf,
    cursor: Option<(u64, u64)>,
    protocol: &'static str,
    transition: Option<(&'static str, Instant)>,
    last: Option<(String, Marker)>,
    initialized: bool,
    readable: bool,
}
impl Tracker {
    pub fn new() -> Self {
        let dir = env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into());
        Self {
            path: PathBuf::from(dir).join("Palo Alto Networks/GlobalProtect/PanGPS.log"),
            ..Self::default()
        }
    }

    fn digest(&mut self, chunk: &[u8], historical: bool) -> Vec<(String, &'static str)> {
        let mut events = Vec::new();
        for row in chunk.split(|&v| v == b'\n') {
            let Some((source, kind)) = parse(&String::from_utf8_lossy(row)) else {
                continue;
            };
            if self
                .last
                .as_ref()
                .is_some_and(|(t, k)| *k == kind && t.get(..19) == source.get(..19))
            {
                continue;
            }
            self.last = Some((source.clone(), kind));
            if !historical {
                events.push((source, kind.label()));
            }
            let change = match kind {
                Marker::Ipsec => {
                    self.protocol = "IPSec";
                    None
                }
                Marker::Ssl => {
                    self.protocol = "SSL";
                    None
                }
                Marker::Up => None,
                Marker::Down => {
                    self.protocol = "";
                    Some("未连接")
                }
                Marker::Connecting => {
                    self.protocol = "";
                    Some("连接中")
                }
                Marker::Timeout | Marker::Restoring | Marker::Fallback => {
                    self.protocol = "";
                    Some("重连中")
                }
            };
            self.transition = if historical {
                None
            } else {
                change.map(|s| (s, Instant::now()))
            };
        }
        events
    }

    fn follow(&mut self) -> std::io::Result<Vec<(String, &'static str)>> {
        // Re-open with sharing on each read to allow rotation. Leave a partial
        // final line unread until the writer has finished it.
        const LIMIT: u64 = 512 * 1024;
        let mut file = File::open(&self.path)?;
        let meta = file.metadata()?;
        let key = meta.creation_time();
        let size = meta.len();
        let start = match self.cursor {
            Some((id, pos)) if id == key && pos <= size => pos,
            _ if !self.initialized => size.saturating_sub(LIMIT),
            _ => 0,
        }
        .max(size.saturating_sub(LIMIT));
        if start == size {
            self.cursor = Some((key, start));
            return Ok(vec![]);
        }
        file.seek(SeekFrom::Start(start))?;
        let mut buf = Vec::new();
        file.take(size - start).read_to_end(&mut buf)?;
        let count = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        self.cursor = Some((key, start + count as u64));
        Ok(self.digest(&buf[..count], !self.initialized))
    }

    pub fn poll(&mut self) -> Vec<(String, &'static str)> {
        let result = self.follow();
        self.readable = result.is_ok();
        self.initialized |= self.readable;
        if !self.readable {
            self.protocol = "";
        }
        result.unwrap_or_default()
    }

    pub fn status(&mut self, link: Link) -> Status {
        let transition = self
            .transition
            .filter(|(_, when)| when.elapsed() < Duration::from_secs(20));
        let state = if matches!(link.service, "已停止" | "未安装") {
            "未连接"
        } else if let Some((s, _)) = transition {
            s
        } else {
            match link.gp_up {
                Some(true) => "已连接",
                Some(false) => "未连接",
                None => "未知",
            }
        };
        if state == "未连接" {
            self.protocol = "";
        }
        let protocol = match state {
            "已连接" if !self.protocol.is_empty() => self.protocol,
            "未连接" => "",
            _ => "未知",
        };
        Status {
            tunnel: state,
            protocol,
            log_readable: self.readable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_partial_lines_and_truncation_without_replaying_history() {
        use std::{fs, io::Write};
        let file = env::temp_dir().join(format!("CodexLink-gp-{}.test", std::process::id()));
        let mut output = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&file)
            .unwrap();
        let mut gp = Tracker {
            path: file.clone(),
            ..Tracker::default()
        };
        writeln!(output, "12/30/26 15:00:00:000 Connected ipsec to example").unwrap();
        assert!(gp.poll().is_empty());
        write!(output, "12/30/26 15:01:00:123 tunnel state = Disco").unwrap();
        assert!(gp.poll().is_empty());
        writeln!(output, "nnected").unwrap();
        assert_eq!(
            gp.poll(),
            vec![("2026-12-30 15:01:00.123".into(), "隧道已断开")]
        );
        assert!(gp.poll().is_empty());
        drop(output);
        fs::write(&file, b"12/30/26 15:03:00:009 tunnel state = Connecting\n").unwrap();
        assert_eq!(
            gp.poll(),
            vec![("2026-12-30 15:03:00.009".into(), "隧道连接中")]
        );
        fs::remove_file(file).unwrap();
    }
    #[test]
    fn only_known_events_leave_the_parser() {
        let mut gp = Tracker::default();
        let mut link = Link {
            service: "运行中",
            gp_up: Some(true),
            ..Link::default()
        };
        let records = gp.digest(
            b"(proc) 12/30/26 16:45:39:012 Connected ipsec to private-host\n",
            true,
        );
        assert!(records.is_empty());
        assert_eq!(gp.status(link).protocol, "IPSec");
        let records=gp.digest(b"12/30/26 16:46:31:002 Too many outstanding keepalive and no response from GP gateway, disconnect tunnel\n12/30/26 16:46:31:003 Tunnel downtime after keep-alive timeout is 51000 ms\n12/30/26 16:46:31:005 unknown\n",false);
        assert_eq!(
            records,
            vec![("2026-12-30 16:46:31.002".into(), "网关保活超时")]
        );
        assert_eq!(gp.status(link).tunnel, "重连中");
        gp.digest(
            b"12/30/26 16:46:34:100 tunnel state = Disconnected\n",
            false,
        );
        link.gp_up = Some(false);
        assert_eq!(gp.status(link).tunnel, "未连接");
        gp.digest(b"12/30/26 16:48:31:400 Connected ssl tunnel to host\n12/30/26 16:48:31:555 tunnel state = Connected\n",false);
        link.gp_up = Some(true);
        assert_eq!(gp.status(link).protocol, "SSL");
        assert!(parse("invalid timestamp, tunnel state = Connecting").is_none());
    }
    #[test]
    fn service_alone_is_not_a_tunnel() {
        let mut gp = Tracker::default();
        assert_eq!(
            gp.status(Link {
                service: "运行中",
                gp_up: Some(false),
                ..Link::default()
            })
            .tunnel,
            "未连接"
        );
        assert_eq!(
            gp.status(Link {
                service: "运行中",
                ..Link::default()
            })
            .tunnel,
            "未知"
        );
    }
}
