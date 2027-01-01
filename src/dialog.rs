use std::{
    env, fs,
    io::{self, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Missing,
    Login,
    Account,
    Quota,
    Network,
    Timeout,
    Reply,
    Failed,
    Local,
}
impl Outcome {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "已收到完整回复",
            Self::Missing => "未配置对应客户端",
            Self::Login => "请先登录对应客户端",
            Self::Account => "未确认 ChatGPT 登录方式",
            Self::Quota => "额度不足或请求限流",
            Self::Network => "对话连接失败",
            Self::Timeout => "验证超时",
            Self::Reply => "已回复，但内容与预期不符",
            Self::Failed => "验证未完成，请检查客户端",
            Self::Local => "本机无法运行客户端",
        }
    }
}

// Use only the bundled CLI. Never run a similarly named executable found
// in the current project or an untrusted PATH directory.
pub(crate) const CHECK: &str = concat!(
    "Reply with only the two uppercase letters OK. ",
    "Do not use any tools, read files, or run commands."
);

pub(crate) fn bundled(prefix: &str, relative: &str) -> Option<PathBuf> {
    let home = PathBuf::from(env::var_os("USERPROFILE")?);
    if !home.is_absolute() {
        return None;
    }
    let mut list = Vec::new();
    for dir in [".vscode", ".vscode-insiders", ".cursor"] {
        let Ok(entries) = fs::read_dir(home.join(dir).join("extensions")) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_name().to_string_lossy().starts_with(prefix) {
                continue;
            }
            let exe = entry.path().join(relative);
            if let Ok(meta) = exe.metadata() {
                if meta.is_file() {
                    list.push((meta.modified().ok(), exe));
                }
            }
        }
        if !list.is_empty() {
            break;
        }
    }
    list.into_iter().max().map(|(_, exe)| exe)
}

pub(crate) struct EmptyDirectory(pub(crate) PathBuf);
impl EmptyDirectory {
    pub(crate) fn create() -> io::Result<Self> {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!("AILinkCheck-{}-{id}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for EmptyDirectory {
    fn drop(&mut self) {
        // Only remove the empty directory created by this invocation.
        let _ = fs::remove_dir(&self.0);
    }
}

fn capture(mut pipe: impl Read) -> Vec<u8> {
    let mut buf = Vec::new();
    let _ = (&mut pipe).take(64 * 1024).read_to_end(&mut buf);
    let _ = io::copy(&mut pipe, &mut io::sink());
    buf
}

pub(crate) struct Output {
    pub(crate) success: bool,
    pub(crate) out: String,
    pub(crate) err: String,
}
pub(crate) fn run(exe: &Path, cwd: &Path, args: &[&str], timeout: u64) -> Result<Output, Outcome> {
    let mut child = Command::new(exe)
        .current_dir(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|_| Outcome::Local)?;
    let stdout = child.stdout.take().ok_or(Outcome::Local)?;
    let stderr = child.stderr.take().ok_or(Outcome::Local)?;
    // A CLI helper can keep inherited pipe handles open after its parent exits.
    // Bound the wait for output as well as the wait for the CLI itself.
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let (err_tx, err_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = out_tx.send(capture(stdout));
    });
    thread::spawn(move || {
        let _ = err_tx.send(capture(stderr));
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|_| Outcome::Local)? {
            let out = out_rx
                .recv_timeout(Duration::from_secs(2))
                .map_err(|_| Outcome::Timeout)?;
            let err = err_rx
                .recv_timeout(Duration::from_secs(2))
                .map_err(|_| Outcome::Timeout)?;
            return Ok(Output {
                success: status.success(),
                out: String::from_utf8_lossy(&out).trim().to_owned(),
                err: String::from_utf8_lossy(&err).to_ascii_lowercase(),
            });
        }
        if start.elapsed() >= Duration::from_secs(timeout) {
            // The one bounded child we own, never a user's IDE or running agent.
            let _ = child.kill();
            let _ = child.wait();
            return Err(Outcome::Timeout);
        }
        thread::sleep(Duration::from_millis(80));
    }
}

pub(crate) fn interpret(output: Output) -> Outcome {
    // In plain exec mode stdout is the final assistant message only.
    if output.success && output.out == "OK" {
        return Outcome::Ok;
    }
    let diagnostic = format!("{}\n{}", output.err, output.out).to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| diagnostic.contains(w));
    if has(&[
        "rate limit",
        "usage limit",
        "quota",
        "429 too many",
        "rate_limit",
    ]) {
        Outcome::Quota
    } else if has(&[
        "unauthorized",
        "not logged in",
        "401 unauthorized",
        "token expired",
        "sign in again",
        "please log in",
        "please login",
        "authentication failed",
        "authentication method",
        "invalid api key",
        "/login",
        "login required",
    ]) {
        Outcome::Login
    } else if has(&[
        "timed out",
        "timeout",
        "failed to connect",
        "connection reset",
        "network error",
        "disconnected",
        "dns error",
        "enotfound",
        "econnreset",
        "etimedout",
        "fetch failed",
        "error sending request",
    ]) {
        Outcome::Network
    } else if output.success && !output.out.is_empty() {
        Outcome::Reply
    } else {
        Outcome::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_response_and_exit_required() {
        let parse = |success: bool, out: &str, err: &str| {
            interpret(Output {
                success,
                out: out.into(),
                err: err.into(),
            })
        };
        assert_eq!(parse(true, "OK", ""), Outcome::Ok);
        assert_eq!(parse(false, "OK", "disconnected"), Outcome::Network);
        assert_eq!(parse(true, "OK!", ""), Outcome::Reply);
        assert_eq!(parse(false, "", "usage limit"), Outcome::Quota);
        assert_eq!(parse(false, "", "not logged in"), Outcome::Login);
        assert_eq!(parse(false, "Please run /login", ""), Outcome::Login);
        assert_eq!(parse(false, "", "ENOTFOUND"), Outcome::Network);
        assert_eq!(parse(true, "Quota exceeded", ""), Outcome::Quota);
    }
    #[test]
    #[ignore = "Uses Codex allowance, only run with explicit consent"]
    fn real_dialogue() {
        let start = Instant::now();
        let status = crate::providers::Provider::Codex.verify();
        println!("Codex: {:?} in {} ms", status, start.elapsed().as_millis());
        assert_eq!(status, Outcome::Ok);
    }
}
