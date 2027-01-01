use crate::i18n::{tr, tr_format};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const WINDOW: Duration = Duration::from_secs(600);
pub const PERIOD: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Waiting,
    Good,
    Fair,
    Poor,
    Down,
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub when: Instant,
    pub ms: u32,
    pub result: Result<u16, u32>, // HTTP status or WinHTTP error
}

impl Sample {
    pub fn success(self) -> bool {
        matches!(self.result, Ok(200..=299))
    }

    pub fn site_status(self) -> &'static str {
        match self.result {
            Ok(200..=299) => "可达",
            Ok(401 | 403 | 407 | 429 | 451) => "访问受限",
            Ok(500..=599) => "服务异常",
            Ok(_) => "待确认",
            Err(_) => "连接异常",
        }
    }
    pub fn display_reason(self) -> String {
        self.describe(true)
    }
    pub fn reason(self) -> String {
        self.describe(false)
    }
    fn describe(self, display: bool) -> String {
        let detail = match self.result {
            Ok(code) => return format!("HTTP {code}"),
            Err(12002) => "连接超时",
            Err(12007) => "域名解析失败",
            Err(12029) => "无法建立连接",
            Err(12030 | 12031) => "连接中断",
            Err(12037 | 12038 | 12045 | 12175 | 12157) => "TLS 校验失败",
            Err(12166 | 12167 | 12178 | 12180) => "代理配置异常",
            Err(n) if display => return tr_format!("网络错误 {n}", "Network error {n}"),
            Err(n) => return format!("网络错误 {n}"),
        };
        (if display {
            crate::i18n::label(detail)
        } else {
            detail
        })
        .to_owned()
    }
}

#[derive(Debug)]
pub struct Summary {
    pub level: Level,
    pub title: &'static str,
    pub median: Option<u32>,
    pub jitter: Option<u32>,
    pub rate: Option<u32>,
    pub failed: usize,
}

#[derive(Default)]
pub struct History(pub VecDeque<Sample>);

fn median(mut v: Vec<u32>) -> Option<u32> {
    v.sort_unstable();
    let mid = v.len() / 2;
    let top = *v.get(mid)?;
    Some(if v.len() % 2 == 0 {
        v[mid - 1] + (top - v[mid - 1]) / 2
    } else {
        top
    })
}

impl History {
    pub fn prune(&mut self, now: Instant) {
        while self
            .0
            .front()
            .is_some_and(|s| now.saturating_duration_since(s.when) >= WINDOW)
        {
            self.0.pop_front();
        }
    }

    pub fn push(&mut self, s: Sample) {
        self.prune(s.when);
        self.0.push_back(s);
    }

    pub fn summary(&self) -> Summary {
        use Level::*;
        let n = self.0.len();
        let ok: Vec<_> = self
            .0
            .iter()
            .filter(|s| s.success())
            .map(|s| s.ms)
            .collect();
        let rate = (n > 0).then(|| (ok.len() * 100 / n) as u32);
        let jitter = median(ok.windows(2).map(|p| p[0].abs_diff(p[1])).collect());
        let median = median(ok);
        let failed = self.0.iter().rev().take_while(|s| !s.success()).count();
        let offline = self
            .0
            .iter()
            .rev()
            .take_while(|s| s.result.is_err())
            .count();
        let r = rate.unwrap_or_default();
        let j = jitter.unwrap_or_default();
        let m = median.unwrap_or_default();
        let (level, title) = match self.0.back().map(|s| s.result) {
            None => (Waiting, "检测中"),
            Some(Err(_)) if offline >= 3 => (Down, "连接中断"),
            Some(Err(_)) => (Poor, "连接异常"),
            Some(Ok(401 | 403 | 407 | 429 | 451)) => (Poor, "访问受限"),
            Some(Ok(500..=599)) => (Poor, "服务异常"),
            Some(Ok(200..=299)) if n < 3 => (Waiting, "可达"),
            Some(Ok(200..=299)) if r < 90 || j > 300 || m > 1200 => (Poor, "不稳定"),
            Some(Ok(200..=299)) if r < 95 || j > 150 || m > 600 => (Fair, "有波动"),
            Some(Ok(200..=299)) => (Good, "稳定"),
            _ => (Fair, "待确认"),
        };
        Summary {
            level,
            title,
            median,
            jitter,
            rate,
            failed,
        }
    }
}

pub fn elapsed_label(when: Instant) -> String {
    let secs = when.elapsed().as_secs();
    match secs {
        0..=4 => tr("刚刚", "Just now").into(),
        5..=59 => tr_format!("{secs} 秒前", "{secs}s ago"),
        60..=3599 => tr_format!("{} 分钟前", "{}m ago", secs / 60),
        _ => tr_format!("{} 小时前", "{}h ago", secs / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(ms: u32, result: Result<u16, u32>) -> Sample {
        Sample {
            ms,
            result,
            when: Instant::now(),
        }
    }
    #[test]
    fn sampling_and_spikes() {
        let mut h = History::default();
        assert_eq!(h.summary().rate, None);
        h.push(sample(300, Ok(200)));
        assert_eq!(h.summary().level, Level::Waiting);
        for ms in [350, 310, 340] {
            h.push(sample(ms, Ok(200)));
        }
        let s = h.summary();
        assert_eq!(
            (s.median, s.jitter, s.rate, s.level),
            (Some(325), Some(40), Some(100), Level::Good)
        );
        for ms in [800, 200, 900, 200] {
            h.push(sample(ms, Ok(200)));
        }
        assert_eq!(h.summary().level, Level::Poor);
    }
    #[test]
    fn http_errors_are_not_a_disconnection() {
        let mut h = History::default();
        for code in [403, 429, 451] {
            h.push(sample(42, Ok(code)));
        }
        assert_eq!(h.summary().title, "访问受限");
        assert_eq!(h.summary().median, None);
        for _ in 0..3 {
            h.push(sample(5000, Err(12002)));
        }
        assert_eq!(h.summary().level, Level::Down);
        h.push(sample(200, Ok(200)));
        assert_ne!(h.summary().level, Level::Down);
        assert_eq!(h.summary().failed, 0);
        h.prune(Instant::now() + WINDOW);
        assert_eq!(h.summary().rate, None);
    }
}
