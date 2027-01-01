use crate::i18n::{tr, Language};
use std::{env, fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Dashboard,
    Large,
    Trend,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interval {
    #[default]
    Fast,
    Normal,
    Slow,
    Manual,
}
impl Interval {
    pub fn period(self) -> Option<std::time::Duration> {
        use std::time::Duration;
        match self {
            Self::Fast => Some(crate::quality::PERIOD),
            Self::Normal => Some(Duration::from_secs(60)),
            Self::Slow => Some(Duration::from_secs(300)),
            Self::Manual => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => tr("每 30 秒", "Every 30 seconds"),
            Self::Normal => tr("每 1 分钟", "Every minute"),
            Self::Slow => tr("每 5 分钟", "Every 5 minutes"),
            Self::Manual => tr("仅手动检测", "Manual only"),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub placement: crate::placement::Prefs,
    pub hidden: bool,
    pub language: Language,
    pub interval: Interval,
    pub vpn: bool,
    pub geo: bool,
    pub log_region: bool,
    pub provider: crate::providers::Provider,
    pub pause_logs: bool,
    pub retention: crate::retention::Retention,
    pub style: Style,
    pub theme: Theme,
}

impl Appearance {
    pub fn dark(self, system_dark: bool) -> bool {
        match self.theme {
            Theme::System => system_dark,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }

    fn path() -> Option<PathBuf> {
        let base = PathBuf::from(env::var_os("LOCALAPPDATA")?);
        base.is_absolute()
            .then(|| base.join("CodexLink").join("appearance.ini"))
    }

    pub fn load() -> Self {
        Self::path()
            .map(|path| crate::retention::load_preferences(&path))
            .map(|raw| Self::parse(&raw))
            .unwrap_or_default()
    }

    fn parse(raw: &str) -> Self {
        let mut settings = Self {
            placement: crate::placement::Prefs::parse(raw),
            ..Default::default()
        };
        for line in raw.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("overlay", v) => settings.hidden = v == "false",
                ("language", v) => settings.language = Language::parse(v),
                ("style", "dashboard") => settings.style = Style::Dashboard,
                ("style", "large") => settings.style = Style::Large,
                ("style", "trend") => settings.style = Style::Trend,
                ("theme", "system") => settings.theme = Theme::System,
                ("theme", "light") => settings.theme = Theme::Light,
                ("theme", "dark") => settings.theme = Theme::Dark,
                ("interval", "30") => settings.interval = Interval::Fast,
                ("interval", "60") => settings.interval = Interval::Normal,
                ("interval", "300") => settings.interval = Interval::Slow,
                ("interval", "manual") => settings.interval = Interval::Manual,
                ("vpn", v) => settings.vpn = v == "true",
                ("geo", v) => settings.geo = v == "true",
                ("log_region", v) => settings.log_region = v == "true",
                ("provider", v) => {
                    settings.provider = crate::providers::Provider::parse(v).unwrap_or_default()
                }
                ("retention_days", v) => settings.retention = crate::retention::Retention::parse(v),
                ("logging", v) => settings.pause_logs = v == "false",
                _ => {}
            }
        }
        settings
    }

    fn encode(self) -> String {
        let style = match self.style {
            Style::Dashboard => "dashboard",
            Style::Large => "large",
            Style::Trend => "trend",
        };
        let theme = match self.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let interval = self
            .interval
            .period()
            .map_or_else(|| "manual".to_string(), |d| d.as_secs().to_string());
        format!(
            "language={}\r\nstyle={style}\r\ntheme={theme}\r\ninterval={interval}\r\nvpn={}\r\ngeo={}\r\nprovider={}\r\nlog_region={}\r\nlogging={}\r\nretention_days={}\r\noverlay={}\r\n{}",
            self.language.code(), self.vpn, self.geo, self.provider.name(), self.log_region, !self.pause_logs,self.retention.days(),!self.hidden,self.placement.encode()
        )
    }

    pub fn save(self) -> io::Result<()> {
        let path = Self::path().ok_or_else(|| io::Error::other("无本地目录"))?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, self.encode())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_system_override() {
        for style in [Style::Dashboard, Style::Large, Style::Trend] {
            for theme in [Theme::System, Theme::Light, Theme::Dark] {
                let a = Appearance {
                    language: Language::English,
                    style,
                    theme,
                    ..Default::default()
                };
                assert_eq!(Appearance::parse(&a.encode()), a);
                assert_eq!(a.dark(false), theme == Theme::Dark);
                assert_eq!(a.dark(true), theme != Theme::Light);
            }
        }
    }

    #[test]
    fn monitoring_settings_migrate_and_round_trip() {
        let old = Appearance::parse("style=large\ntheme=dark\n");
        assert_eq!(old.language, Language::Chinese);
        assert_eq!(old.provider, crate::providers::Provider::Codex);
        assert!(!old.log_region);
        for provider in crate::providers::ALL {
            let a = Appearance {
                provider,
                log_region: true,
                ..old
            };
            assert_eq!(Appearance::parse(&a.encode()), a);
        }
        assert!(!old.vpn && !old.pause_logs && !old.geo);
        assert_eq!(old.interval.period(), Some(crate::quality::PERIOD));
        assert_eq!(Interval::Manual.period(), None);
        for interval in [
            Interval::Fast,
            Interval::Normal,
            Interval::Slow,
            Interval::Manual,
        ] {
            let a = Appearance {
                interval,
                hidden: true,
                placement: crate::placement::Prefs {
                    anchor: 412,
                    span: 900,
                    size: 1,
                    snap: false,
                    ..Default::default()
                },
                vpn: true,
                geo: true,
                pause_logs: true,
                retention: crate::retention::Retention::Month,
                ..old
            };
            assert_eq!(Appearance::parse(&a.encode()), a);
        }
    }

    #[test]
    fn invalid_options_do_not_discard_valid_choices() {
        assert_eq!(Appearance::parse(""), Appearance::default());
        let a = Appearance::parse("style = trend\nbad\ntheme=unknown");
        assert_eq!(a.style, Style::Trend);
        assert_eq!(a.theme, Theme::System);
        let b = Appearance::parse("style=other\r\ntheme=dark\r\n");
        assert_eq!(b.style, Style::Dashboard);
        assert_eq!(b.theme, Theme::Dark);
    }
}
