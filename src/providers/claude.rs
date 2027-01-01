use crate::dialog::{bundled, interpret, run, EmptyDirectory, Outcome, CHECK};
use std::{env, path::PathBuf};
pub const HOST: &str = "claude.ai";

const OPTIONS: &[&str] = &[
    "--print",
    "--output-format",
    "text",
    "--safe-mode",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--tools",
    "",
    "--no-session-persistence",
    CHECK,
];

pub(super) fn check() -> Result<Outcome, Outcome> {
    let exe = bundled(
        "anthropic.claude-code-",
        "resources/native-binary/claude.exe",
    )
    .or_else(|| {
        let path = PathBuf::from(env::var_os("USERPROFILE")?).join(".local/bin/claude.exe");
        (path.is_absolute() && path.is_file()).then_some(path)
    })
    .ok_or(Outcome::Missing)?;
    let empty = EmptyDirectory::create().map_err(|_| Outcome::Local)?;
    Ok(interpret(run(&exe, &empty.0, OPTIONS, 75)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_interactive_tools_or_resume() {
        assert!(OPTIONS.windows(2).any(|x| x == ["--tools", ""]));
        assert!(OPTIONS.contains(&"--no-session-persistence"));
        assert_eq!(OPTIONS.last(), Some(&CHECK));
    }
}
