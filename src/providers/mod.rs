//! Fixed public destinations. No account credentials are used for site checks.
mod claude;
mod codex;
mod gemini;

use crate::{
    dialog::Outcome,
    quality::{History, Sample},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Provider {
    #[default]
    Codex,
    Claude,
    Gemini,
}

pub const ALL: [Provider; 3] = [Provider::Codex, Provider::Claude, Provider::Gemini];

impl Provider {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::Gemini => "Gemini",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Self::Codex => "CX",
            Self::Claude => "CL",
            Self::Gemini => "GM",
        }
    }
    pub fn host(self) -> &'static str {
        match self {
            Self::Codex => codex::HOST,
            Self::Claude => claude::HOST,
            Self::Gemini => gemini::HOST,
        }
    }
    pub fn client(self) -> &'static str {
        match self {
            Self::Codex => "Codex CLI",
            Self::Claude => "Claude Code",
            Self::Gemini => "Gemini CLI",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        ALL.into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(value))
    }
    pub fn verify(self) -> Outcome {
        let result = match self {
            Self::Codex => codex::check(),
            Self::Claude => claude::check(),
            Self::Gemini => gemini::check(),
        };
        result.unwrap_or_else(|e| e)
    }
}

#[derive(Default)]
pub struct Monitor {
    pub history: History,
    pub ws: Option<Sample>,
    pub probing: bool,
    pub ws_busy: bool,
    pub dialogue: Option<(Outcome, Duration, Instant)>,
    pub verifying: bool,
    pub last_started: Option<Instant>,
}

// One immutable result per platform per comparison. An in-flight HTTPS check
// may satisfy both the regular sampler and a comparison.
pub struct Comparison {
    pub started: String,
    pub rows: [Option<Sample>; ALL.len()],
}
impl Default for Comparison {
    fn default() -> Self {
        Self {
            started: crate::journal::local_time(),
            rows: [None; ALL.len()],
        }
    }
}
impl Comparison {
    pub fn record(&mut self, target: Provider, sample: Sample) {
        self.rows[target.index()].get_or_insert(sample);
    }
    pub fn pending(&self) -> bool {
        self.rows.iter().any(Option::is_none)
    }
    pub fn reachable(&self) -> usize {
        self.rows.iter().flatten().filter(|s| s.success()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_targets_and_fixed_comparison() {
        let mut batch = Comparison::default();
        for (i, p) in ALL.into_iter().enumerate() {
            assert_eq!(p.index(), i);
            assert_eq!(Provider::parse(p.name()), Some(p));
            assert_eq!(
                p.host(),
                ["chatgpt.com", "claude.ai", "gemini.google.com"][i]
            );
            assert!(batch.pending());
            batch.record(
                p,
                Sample {
                    when: Instant::now(),
                    ms: 100,
                    result: if i == 0 { Ok(200) } else { Ok(403) },
                },
            );
        }
        assert!(!batch.pending());
        batch.record(
            Provider::Gemini,
            Sample {
                when: Instant::now(),
                ms: 200,
                result: Ok(200),
            },
        );
        assert_eq!(batch.reachable(), 1);
        assert!(Provider::parse("untrusted.example").is_none());
    }
}
