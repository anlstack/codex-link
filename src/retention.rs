//! Log maintenance runs on the existing journal thread, never the UI thread.
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    os::windows::fs::MetadataExt,
    path::Path,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Retention {
    #[default]
    Keep,
    Week,
    Month,
}

impl Retention {
    pub fn parse(value: &str) -> Self {
        match value {
            "7" => Self::Week,
            "30" => Self::Month,
            _ => Self::Keep,
        }
    }
    pub fn days(self) -> u32 {
        match self {
            Self::Keep => 0,
            Self::Week => 7,
            Self::Month => 30,
        }
    }
}

// Older versions may have written logs without ever saving preferences.
// Only a fresh installation gets automatic cleanup. Never overwrite an INI.
pub fn load_preferences(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(raw) => return raw,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return String::new(),
    }
    let Some(parent) = path.parent() else {
        return String::new();
    };
    if !matches!(parent.join("logs").try_exists(), Ok(false)) || fs::create_dir_all(parent).is_err()
    {
        return String::new();
    }
    let fresh = "retention_days=7\r\n";
    if let Ok(mut file) = File::create_new(path) {
        if file.write_all(fresh.as_bytes()).is_ok() {
            return fresh.to_string();
        }
    }
    String::new()
}

// Compare calendar days, including leap days, independent of DST or file mtime.
fn ordinal(s: &str) -> Option<u32> {
    if s.len() != 10
        || !s.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return None;
    }
    let y: u32 = s[..4].parse().ok()?;
    let m: usize = s[5..7].parse().ok()?;
    let d: u32 = s[8..].parse().ok()?;
    if y < 1 || !(1..=12).contains(&m) {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let lengths = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d == 0 || d > lengths[m - 1] {
        return None;
    }
    let prev = y - 1;
    Some(prev * 365 + prev / 4 - prev / 100 + prev / 400 + lengths[..m - 1].iter().sum::<u32>() + d)
}

fn header(suffix: &str) -> Option<&'static str> {
    match suffix {
        ".csv" => Some("事件时间,发现时间,时区,事件,详情,"),
        "-ai.csv" => Some(
            crate::journal::HEADER
                .trim_start_matches('\u{feff}')
                .trim_end(),
        ),
        _ => None,
    }
}

fn candidate(name: &str, today: u32, days: u32) -> Option<&'static str> {
    let date = name.get(..10)?;
    if days == 0 || today.checked_sub(ordinal(date)?)? < days {
        return None;
    }
    header(&name[10..])
}

fn normal(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & 0x400 == 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

#[derive(Default)]
pub struct Outcome {
    pub removed: usize,
    pub failed: usize,
}

fn remove_old(
    dir: &Path,
    today: &str,
    days: u32,
    busy: impl Fn(&str) -> bool,
) -> io::Result<Outcome> {
    let mut result = Outcome::default();
    let Some(day) = ordinal(today) else {
        return Err(io::Error::other("invalid local date"));
    };
    if days == 0 || !dir.try_exists()? {
        return Ok(result);
    }
    for p in [
        dir,
        dir.parent()
            .ok_or_else(|| io::Error::other("missing parent"))?,
    ] {
        let m = fs::symlink_metadata(p)?;
        if !normal(&m) || !m.is_dir() {
            return Err(io::Error::other("unsafe log directory"));
        }
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let filename = entry.file_name();
        let Some(name) = filename.to_str() else {
            continue;
        };
        let Some(prefix) = candidate(name, day, days) else {
            continue;
        };
        if busy(&name[..10]) {
            continue;
        }
        let path = entry.path();
        let attempt = || -> io::Result<bool> {
            let meta = fs::symlink_metadata(&path)?;
            if !meta.is_file() || !normal(&meta) {
                return Ok(false);
            }
            let mut first = String::new();
            BufReader::new(File::open(&path)?.take(4096)).read_line(&mut first)?;
            if !first.trim_start_matches('\u{feff}').starts_with(prefix) {
                return Ok(false);
            }
            fs::remove_file(&path)?;
            Ok(true)
        };
        match attempt() {
            Ok(true) => result.removed += 1,
            Ok(false) => {}
            Err(_) => result.failed += 1,
        }
    }
    Ok(result)
}

#[derive(Default)]
pub struct Schedule {
    pub policy: Retention,
    last: Option<(u32, Retention)>,
}
impl Schedule {
    // A manual cleanup removes previous days, even if scheduled cleanup is off.
    pub fn run(
        &mut self,
        dir: Option<&Path>,
        today: &str,
        manual: bool,
        busy: impl Fn(&str) -> bool,
    ) -> Outcome {
        let days = if manual { 1 } else { self.policy.days() };
        if !manual {
            let key = ordinal(today).map(|date| (date, self.policy));
            if key == self.last {
                return Outcome::default();
            }
            self.last = key;
        }
        if days == 0 {
            return Outcome::default();
        }
        dir.and_then(|path| remove_old(path, today, days, busy).ok())
            .unwrap_or(Outcome {
                removed: 0,
                failed: 1,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SUFFIX: &str = ".csv";
    #[test]
    fn boundaries_and_names() {
        let date = ordinal("2024-03-01").unwrap();
        let expired = format!("2024-02-23{SUFFIX}");
        assert!(candidate(&expired, date, 7).is_some());
        assert!(candidate(&expired, date, 30).is_none());
        assert!(candidate(&expired, date, 0).is_none());
        for v in [
            "2024-02-24",
            "2024-02-29",
            "2024-03-01",
            "2024-03-02",
            "2023-02-29",
            "2024-02-30",
            "2024-00-01",
            "2024-13-01",
            "2023-01-00",
            "2024-1-001",
            "2023-01-名",
        ] {
            assert!(candidate(&format!("{v}{SUFFIX}"), date, 7).is_none());
        }
        assert!(candidate("2023-03-01-private.csv", date, 7).is_none());
        assert!(candidate("2023-03-01-ai.csv", date, 7)
            .unwrap()
            .contains("AI平台"));
        assert_eq!(
            ordinal("2025-01-01").unwrap() - ordinal("2024-12-31").unwrap(),
            1
        );
        assert_eq!(Retention::parse("999"), Retention::Keep);
    }

    #[test]
    fn cleanup_preserves_unrelated_active_and_current_files() {
        let root = std::env::temp_dir().join(format!(
            "{}-retention-{}-{}",
            env!("CARGO_PKG_NAME"),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let ini = root.join("settings.ini");
        assert_eq!(load_preferences(&ini).trim(), "retention_days=7");
        fs::write(&ini, "language=en-US").unwrap();
        assert_eq!(load_preferences(&ini), "language=en-US");
        fs::remove_file(&ini).unwrap();
        let dir = root.join("logs");
        fs::create_dir(&dir).unwrap();
        assert_eq!(load_preferences(&ini), "");
        let file = |day: &str| dir.join(format!("{day}{SUFFIX}"));
        let data = format!("\u{feff}{}sample\r\n", header(SUFFIX).unwrap());
        for day in ["2025-01-01", "2025-01-02", "2025-01-07", "2025-01-08"] {
            fs::write(file(day), &data).unwrap();
        }
        fs::write(file("2024-12-01"), "unrelated").unwrap();
        let mut schedule = Schedule::default();
        assert_eq!(
            schedule
                .run(Some(&dir), "2025-01-08", false, |_| false)
                .removed,
            0
        );
        schedule.policy = Retention::Week;
        assert_eq!(
            schedule
                .run(Some(&dir), "2025-01-08", false, |_| false)
                .removed,
            1
        );
        assert!(!file("2025-01-01").exists());
        assert_eq!(
            schedule
                .run(Some(&dir), "2025-01-08", true, |s| s == "2025-01-02")
                .removed,
            1
        );
        for day in ["2025-01-08", "2025-01-02", "2024-12-01"] {
            assert!(file(day).exists());
            fs::remove_file(file(day)).unwrap();
        }
        fs::remove_dir(&dir).unwrap();
        fs::remove_dir(&root).unwrap();
    }
}
