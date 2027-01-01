use crate::dialog::{interpret, run, EmptyDirectory, Outcome, CHECK};
use std::{env, path::PathBuf};
pub const HOST: &str = "gemini.google.com";

// Use the actual npm package and Node runtime, never a .cmd wrapper or shell.
fn installed() -> Option<(PathBuf, PathBuf)> {
    let node = PathBuf::from(env::var_os("ProgramFiles")?).join("nodejs/node.exe");
    if !node.is_absolute() || !node.is_file() {
        return None;
    }
    let node_dir = node.parent()?.to_owned();
    let roots = [
        env::var_os("APPDATA").map(|s| PathBuf::from(s).join("npm")),
        Some(node_dir),
    ];
    let script = roots
        .into_iter()
        .flatten()
        .map(|root| root.join("node_modules/@google/gemini-cli/dist/index.js"))
        .find(|p| p.is_absolute() && p.is_file())?;
    Some((node, script))
}

fn args(script: &str) -> [&str; 11] {
    [
        script,
        "--approval-mode",
        "plan",
        "--extensions",
        "none",
        "--allowed-mcp-server-names",
        "none",
        "--output-format",
        "text",
        "--prompt",
        CHECK,
    ]
}

pub(super) fn check() -> Result<Outcome, Outcome> {
    let (node, script) = installed().ok_or(Outcome::Missing)?;
    let empty = EmptyDirectory::create().map_err(|_| Outcome::Local)?;
    let args = args(script.to_str().ok_or(Outcome::Local)?);
    Ok(interpret(run(&node, &empty.0, &args, 75)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_shell_or_auto_approval() {
        let script = r"C:\Program Files\nodejs\example.js";
        let a = args(script);
        assert_eq!(a[0], script);
        assert!(a.windows(2).any(|p| p == ["--approval-mode", "plan"]));
        assert_eq!(a.last(), Some(&CHECK));
    }
}
