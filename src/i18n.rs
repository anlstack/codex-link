use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Chinese,
    English,
}

// Each app has one UI thread. Workers keep their existing CSV vocabulary.
thread_local! {
    static CURRENT: Cell<Language> = const { Cell::new(Language::Chinese) };
}

impl Language {
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "en-US" => Self::English,
            _ => Self::Chinese,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh-CN",
            Self::English => "en-US",
        }
    }

    pub fn apply(self) {
        CURRENT.set(self);
    }
}

pub fn english() -> bool {
    CURRENT.get() == Language::English
}

pub fn tr<'a>(zh: &'a str, en: &'a str) -> &'a str {
    if english() {
        en
    } else {
        zh
    }
}

// Let format! check both templates while evaluating the arguments only once.
macro_rules! tr_format {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() {
            format!($en $(, $arg)*)
        } else {
            format!($zh $(, $arg)*)
        }
    };
}
pub(crate) use tr_format;

// Translate only known status tokens at presentation time. Preserve user data.
pub fn label(value: &str) -> &str {
    if !english() {
        return value;
    }
    match value {
        "等待手动检测" => "Manual only",
        "检测中" => "Checking",
        "连接中断" => "Offline",
        "连接异常" => "Network error",
        "访问受限" => "Restricted",
        "服务异常" => "Service error",
        "可达" => "Reachable",
        "不稳定" => "Unstable",
        "有波动" => "Fair",
        "稳定" => "Good",
        "待确认" => "Unverified",
        "连接超时" => "Timed out",
        "域名解析失败" => "DNS lookup failed",
        "无法建立连接" => "Connection failed",
        "TLS 校验失败" => "TLS check failed",
        "代理配置异常" => "Proxy error",
        "已收到完整回复" => "Reply verified",
        "未找到 VS Code 版 Codex" => "VS Code Codex not found",
        "请先登录 Codex" => "Sign in to Codex first",
        "未确认 ChatGPT 登录方式" => "ChatGPT sign-in unconfirmed",
        "额度不足或请求限流" => "Quota or rate limit reached",
        "对话连接失败" => "Chat connection failed",
        "验证超时" => "Verification timed out",
        "已回复，但内容与预期不符" => "Unexpected reply",
        "验证未完成，请检查 Codex" => "Check Codex and retry",
        "本机无法运行 Codex" => "Cannot run Codex",
        "未知" => "Unknown",
        "读取中…" => "Reading…",
        "有线" => "Ethernet",
        "Wi-Fi + 有线" => "Wi-Fi + Ethernet",
        "本机代理" => "Local proxy",
        "其他" => "Other",
        "未连接" => "Disconnected",
        "已连接" => "Connected",
        "连接中" => "Connecting",
        "重连中" => "Reconnecting",
        "已停止" => "Stopped",
        "未安装" => "Not installed",
        "多频段" => "Multiple bands",
        "约 2.4 GHz" => "~2.4 GHz",
        "约 5 GHz" => "~5 GHz",
        "双行仪表" => "Dashboard",
        "大字延迟" => "Large latency",
        "延迟趋势" => "Latency trend",
        "跟随系统" => "Use system theme",
        "浅色" => "Light",
        "深色" => "Dark",
        _ => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_is_local_to_rendering_thread() {
        assert_eq!(Language::parse(""), Language::Chinese);
        assert_eq!(Language::parse("xx"), Language::Chinese);
        Language::parse("en-US").apply();
        assert_eq!(tr("内存", "Memory"), "Memory");
        assert!(!std::thread::spawn(english).join().unwrap());
        Language::Chinese.apply();
        assert_eq!(tr("内存", "Memory"), "内存");
    }
}
