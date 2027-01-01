use crate::dialog::{bundled, interpret, run, EmptyDirectory, Outcome, CHECK};
pub const HOST: &str = "chatgpt.com";

pub(super) fn check() -> Result<Outcome, Outcome> {
    let exe = bundled("openai.chatgpt-", "bin/windows-x86_64/codex.exe").ok_or(Outcome::Missing)?;
    let empty = EmptyDirectory::create().map_err(|_| Outcome::Local)?;
    let login = run(&exe, &empty.0, &["login", "status"], 12)?;
    if !login.success {
        return Err(Outcome::Login);
    }
    if !login.err.contains("logged in using chatgpt")
        && !login
            .out
            .to_ascii_lowercase()
            .contains("logged in using chatgpt")
    {
        return Err(Outcome::Account);
    }
    let args = [
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--sandbox",
        "read-only",
        "--skip-git-repo-check",
        "--no-read-memories",
        "--no-subagents",
        "--web-search",
        "disabled",
        "--color",
        "never",
        CHECK,
    ];
    let result = run(&exe, &empty.0, &args, 75)?;
    Ok(interpret(result))
}
