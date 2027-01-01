//! The exit observed by IP.SB. This is independent of AI site reachability.
use crate::i18n::{english, tr};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(300);
const SETTLE: Duration = Duration::from_secs(4);

#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    code: String,
    country: String,
    city: String,
}

impl Place {
    fn country(&self) -> &str {
        if english() {
            return &self.country;
        }
        match self.code.as_str() {
            "SG" => "新加坡",
            "JP" => "日本",
            "KR" => "韩国",
            "CN" => "中国",
            "HK" => "香港",
            "MO" => "澳门",
            "TW" => "台湾",
            "US" => "美国",
            "CA" => "加拿大",
            "GB" => "英国",
            "DE" => "德国",
            "FR" => "法国",
            "NL" => "荷兰",
            "AU" => "澳大利亚",
            "NZ" => "新西兰",
            "IN" => "印度",
            "TH" => "泰国",
            "MY" => "马来西亚",
            "PH" => "菲律宾",
            "ID" => "印度尼西亚",
            "VN" => "越南",
            "CH" => "瑞士",
            "SE" => "瑞典",
            "IT" => "意大利",
            "ES" => "西班牙",
            "IE" => "爱尔兰",
            "BR" => "巴西",
            _ => &self.country,
        }
    }

    fn city(&self) -> &str {
        if english() {
            return &self.city;
        }
        match (self.code.as_str(), self.city.as_str()) {
            ("SG", "Singapore") => "新加坡",
            ("HK", "Hong Kong") => "香港",
            ("JP", "Tokyo") => "东京",
            ("JP", "Osaka") => "大阪",
            ("KR", "Seoul") => "首尔",
            ("CN", "Shanghai") => "上海",
            ("CN", "Beijing") => "北京",
            ("CN", "Shenzhen") => "深圳",
            ("CN", "Guangzhou") => "广州",
            ("TW", "Taipei") => "台北",
            ("US", "Los Angeles") => "洛杉矶",
            ("US", "New York") => "纽约",
            ("US", "San Jose") => "圣何塞",
            ("US", "San Francisco") => "旧金山",
            ("US", "Seattle") => "西雅图",
            ("GB", "London") => "伦敦",
            ("DE", "Frankfurt am Main" | "Frankfurt") => "法兰克福",
            ("FR", "Paris") => "巴黎",
            ("NL", "Amsterdam") => "阿姆斯特丹",
            ("AU", "Sydney") => "悉尼",
            _ => &self.city,
        }
    }
}

#[derive(Default)]
pub struct Lookup {
    place: Option<Place>,
    revision: u64,
    busy: Option<u64>,
    due: Option<Instant>,
    last: Option<Instant>,
    failed: bool,
}

impl Lookup {
    pub fn recently_started(&self, now: Instant) -> bool {
        self.last
            .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(3))
    }

    // Discard delayed replies from another connection, even after an off/on cycle.
    pub fn reset(&mut self, now: Instant, automatic: bool, changed: bool) {
        self.revision = self.revision.wrapping_add(1);
        self.place = None;
        self.failed = false;
        self.due = automatic.then_some(if changed { now + SETTLE } else { now });
    }

    pub fn start(&mut self, now: Instant, manual: bool) -> Option<u64> {
        if self.busy.is_some()
            || (!manual && !self.due.is_some_and(|d| now >= d))
            || self.recently_started(now)
        {
            return None;
        }
        self.busy = Some(self.revision);
        self.last = Some(now);
        self.due = self.due.map(|_| now + REFRESH);
        self.failed = false;
        Some(self.revision)
    }

    pub fn finish(&mut self, ticket: u64, place: Option<Place>) {
        if self.busy != Some(ticket) {
            return;
        }
        self.busy = None;
        if ticket == self.revision {
            self.failed = place.is_none();
            self.place = place;
        }
    }

    pub fn region(&self) -> Option<&str> {
        self.place
            .as_ref()
            .filter(|_| self.busy.is_none())
            .map(|p| p.code.as_str())
    }

    pub fn short(&self, compact: bool) -> &str {
        let Some(p) = &self.place else {
            return if compact
                || (!self.failed && self.busy != Some(self.revision) && self.due.is_none())
            {
                "--"
            } else if self.failed {
                tr("未知", "N/A")
            } else {
                "…"
            };
        };
        let name = p.country();
        if compact || name.chars().count() > if name.is_ascii() { 5 } else { 3 } {
            &p.code
        } else {
            name
        }
    }

    pub fn detail(&self) -> String {
        if let Some(p) = &self.place {
            let (country, city) = (p.country(), p.city());
            if city.is_empty()
                || city.eq_ignore_ascii_case(country)
                || p.country.eq_ignore_ascii_case(&p.city)
            {
                return if country.eq_ignore_ascii_case(&p.code) {
                    country.to_owned()
                } else {
                    format!("{} · {}", country, p.code)
                };
            }
            return format!("{country} · {city}");
        }
        if self.failed {
            tr("位置未知", "Unavailable")
        } else if self.busy == Some(self.revision) || self.due.is_some() {
            tr("查询中…", "Checking…")
        } else {
            tr("待手动检测", "Manual check pending")
        }
        .into()
    }
}

// IP.SB documents a flat object of strings, numbers and optional fields.
// Reject nested structures, invalid escapes, repeated keys of interest and
// partial responses instead of searching for field names in arbitrary text.
struct Fields<'a>(std::iter::Peekable<std::str::Chars<'a>>);
impl Fields<'_> {
    fn space(&mut self) {
        while self
            .0
            .next_if(|c| matches!(c, ' ' | '\r' | '\n' | '\t'))
            .is_some()
        {}
    }

    fn quoted(&mut self) -> Option<String> {
        self.0.next_if_eq(&'"')?;
        let mut units = Vec::new();
        loop {
            match self.0.next()? {
                '"' => return String::from_utf16(&units).ok(),
                '\\' => units.push(match self.0.next()? {
                    c @ ('"' | '\\' | '/') => c as u16,
                    'b' => 8,
                    'f' => 12,
                    'n' => 10,
                    'r' => 13,
                    't' => 9,
                    'u' => {
                        let mut n = 0;
                        for _ in 0..4 {
                            n = n * 16 + self.0.next()?.to_digit(16)? as u16;
                        }
                        n
                    }
                    _ => return None,
                }),
                c if c < ' ' => return None,
                c => units.extend_from_slice(c.encode_utf16(&mut [0; 2])),
            }
        }
    }

    fn digits(&mut self) -> Option<()> {
        self.0.next_if(char::is_ascii_digit)?;
        while self.0.next_if(char::is_ascii_digit).is_some() {}
        Some(())
    }

    fn value(&mut self) -> Option<Option<String>> {
        if self.0.peek() == Some(&'"') {
            return self.quoted().map(Some);
        }
        for literal in ["true", "false", "null"] {
            if self.0.peek().copied() == literal.chars().next() {
                for c in literal.chars() {
                    self.0.next_if_eq(&c)?;
                }
                return Some(None);
            }
        }
        // Skip well-formed numbers (e.g. coordinates) without retaining them.
        self.0.next_if_eq(&'-');
        if self.0.next_if_eq(&'0').is_none() {
            self.digits()?;
        }
        if self.0.next_if_eq(&'.').is_some() {
            self.digits()?;
        }
        if self.0.next_if(|c| matches!(c, 'e' | 'E')).is_some() {
            self.0.next_if(|c| matches!(c, '+' | '-'));
            self.digits()?;
        }
        Some(None)
    }
}

fn display_name(s: &str) -> Option<String> {
    let s = s.trim();
    (s.chars().count() <= 64
        && s.chars().any(char::is_alphabetic)
        && s.chars()
            .all(|c| c.is_alphabetic() || " .-'’(),".contains(c)))
    .then(|| s.to_owned())
}

pub fn parse(bytes: &[u8]) -> Option<Place> {
    let raw = std::str::from_utf8(bytes).ok()?;
    let mut f = Fields(raw.trim_start_matches('\u{feff}').chars().peekable());
    let (mut code, mut country, mut city) = (None, None, None);
    f.space();
    f.0.next_if_eq(&'{')?;
    loop {
        f.space();
        let name = f.quoted()?;
        f.space();
        f.0.next_if_eq(&':')?;
        f.space();
        let value = f.value()?;
        let field = match name.as_str() {
            "country_code" => Some(&mut code),
            "country" => Some(&mut country),
            "city" => Some(&mut city),
            _ => None,
        };
        if let Some(field) = field {
            if field.replace(value).is_some() {
                return None;
            }
        }
        f.space();
        match f.0.next()? {
            '}' => break,
            ',' => continue,
            _ => return None,
        }
    }
    f.space();
    let code = code??.to_ascii_uppercase();
    if f.0.next().is_some() || code.len() != 2 || !code.bytes().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let country = country
        .flatten()
        .as_deref()
        .and_then(display_name)
        .unwrap_or_else(|| code.clone());
    let city = city
        .flatten()
        .as_deref()
        .and_then(display_name)
        .unwrap_or_default();
    Some(Place {
        code,
        country,
        city,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    fn singapore() -> Option<Place> {
        parse(br#"{"ip":"192.0.2.7","country_code":"sg","country":"Singapore","city":"Singapore","longitude":103.8,"asn":123}"#)
    }

    #[test]
    fn only_display_fields_reach_the_ui() {
        let location = singapore().unwrap();
        assert!(!format!("{location:?}").contains("192.0.2.7"));
        let mut state = Lookup::default();
        let ticket = state.start(Instant::now(), true).unwrap();
        state.finish(ticket, Some(location));
        assert_eq!(state.short(false), "新加坡");
        assert_eq!(state.short(true), "SG");
        assert_eq!(state.detail(), "新加坡 · SG");
        Language::English.apply();
        assert_eq!(state.short(false), "SG");
        assert_eq!(state.detail(), "Singapore · SG");
        Language::Chinese.apply();
    }

    #[test]
    fn optional_fields_escapes_and_fallbacks() {
        let place =
            parse(br#"{"country_code":"JP","city":"T\u006fkyo","country":"Japan","extra":"a\"b"}"#)
                .unwrap();
        assert_eq!(place.city(), "东京");
        let escaped = parse(br#"{"city":"S\u00e3o Paulo","country_code":"BR"}"#).unwrap();
        assert_eq!(escaped.city(), "São Paulo");
        let partial = parse(br#"{"country_code":"NZ","city":null}"#).unwrap();
        assert_eq!(partial.country(), "新西兰");
        assert!(partial.city().is_empty());
        let untrusted = parse(br#"{"city":"a\nb","country_code":"US"}"#).unwrap();
        assert!(untrusted.city().is_empty());
    }

    #[test]
    fn malformed_unknown_and_nested_fields_cannot_supply_an_exit() {
        for text in [
            "",
            "<html>Denied</html>",
            "{}",
            r#"{"country_code":"USA"}"#,
            r#"{"country_code":"US","country_code":"SG"}"#,
            r#"{"country_code":"SG","city":"\ud800"}"#,
            r#"{"country_code":"SG","asn":001}"#,
            r#"{"country_code":"SG","latitude":3.}"#,
            r#"{"country_code":"US"}tail"#,
            r#"{"country_code":"SG""#,
            r#"{"error":{"country_code":"SG"}}"#,
            r#"{"country_code":null}"#,
        ] {
            assert!(parse(text.as_bytes()).is_none(), "{text}");
        }
        assert!(parse(&[0xff, 0xfe]).is_none());
    }

    #[test]
    fn stable_refresh_is_independent_and_failures_remove_the_old_location() {
        let t = Instant::now();
        let mut state = Lookup::default();
        state.reset(t, true, false);
        let first = state.start(t, false).unwrap();
        assert!(state.start(t, true).is_none());
        state.finish(first, singapore());
        assert!(state.start(t + Duration::from_secs(299), false).is_none());
        let next = state.start(t + REFRESH, false).unwrap();
        state.finish(next, None);
        assert_eq!(state.detail(), "位置未知");
        assert_eq!(state.short(true), "--");
    }

    #[test]
    fn switch_invalidates_late_results_and_coalesces_network_events() {
        let t = Instant::now();
        let mut state = Lookup::default();
        state.reset(t, true, false);
        let first = state.start(t, false).unwrap();
        state.reset(t, true, true);
        state.reset(t + Duration::from_secs(1), true, true);
        state.finish(first, singapore());
        assert_eq!(state.detail(), "查询中…");
        assert!(state.start(t + SETTLE, false).is_none());
        let second = state.start(t + Duration::from_secs(5), false).unwrap();
        state.reset(t, false, false);
        state.finish(second, singapore());
        assert!(state.place.is_none());
        assert!(state.start(t + REFRESH, false).is_none());
    }

    #[test]
    fn manual_checks_never_arm_a_timer() {
        let t = Instant::now();
        let mut state = Lookup::default();
        state.reset(t, false, false);
        assert!(state.start(t, false).is_none());
        let id = state.start(t, true).unwrap();
        state.finish(id, singapore());
        assert!(state.start(t + REFRESH, false).is_none());
        state.reset(t, false, true);
        assert_eq!(state.detail(), "待手动检测");
        assert!(state.start(t + REFRESH, false).is_none());
    }
}
