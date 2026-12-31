//! Optional, per-user startup. Opening the menu only reads this app's own value.
use crate::i18n::tr;
use crate::win::{wide, RegGetValueW, H};
use std::{os::windows::ffi::OsStrExt, path::Path};

const VALUE: &str = "anlstack.CodexLink";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CURRENT_USER: H = -2147483647;
const REG_SZ: u32 = 1;
const RRF_RT_REG_SZ: u32 = 2;
const LIMIT: usize = 260;

#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(
        key: H,
        path: *const u16,
        name: *const u16,
        ty: u32,
        data: *const u16,
        bytes: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(key: H, path: *const u16, name: *const u16) -> i32;
}

// Quote an absolute executable path without passing it through a shell.
fn command(exe: &Path) -> Result<Vec<u16>, &'static str> {
    let mut cmd = vec![b'"' as u16];
    cmd.extend(exe.as_os_str().encode_wide());
    cmd.extend([b'"' as u16, 0]);
    if !exe.is_absolute() || cmd.len() > LIMIT + 1 {
        return Err(tr(
            "启动路径过长或无效，请将程序移到较短的本地路径。",
            "Invalid startup path. Move the app to a shorter local path.",
        ));
    }
    Ok(cmd)
}

fn failure() -> &'static str {
    tr(
        "无法更改开机自启动，请检查当前账户权限及系统策略。",
        "Could not change startup. Check account permissions and Windows policies.",
    )
}

fn read() -> Result<Option<Vec<u16>>, &'static str> {
    let mut data = [0u16; LIMIT + 1];
    let mut bytes = std::mem::size_of_val(&data) as u32;
    let code = unsafe {
        RegGetValueW(
            CURRENT_USER,
            wide(RUN).as_ptr(),
            wide(VALUE).as_ptr(),
            RRF_RT_REG_SZ,
            0,
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match code {
        0 if bytes >= 2 && bytes % 2 == 0 && bytes as usize <= std::mem::size_of_val(&data) => {
            Ok(Some(data[..bytes as usize / 2].to_vec()))
        }
        2 | 3 => Ok(None),
        _ => Err(failure()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    Current,
    Other,
    Unavailable,
}

fn status(current: &[u16], saved: Option<&[u16]>) -> Status {
    match saved {
        None => Status::Off,
        Some(v) if v == current => Status::Current,
        Some(v)
            if v.len() > 3
                && v[0] == 34
                && v.ends_with(&[34, 0])
                && !v[1..v.len() - 2].iter().any(|&c| c == 0 || c == 34) =>
        {
            Status::Other
        }
        _ => Status::Unavailable,
    }
}

fn current_command() -> Result<Vec<u16>, &'static str> {
    command(&std::env::current_exe().map_err(|_| failure())?)
}

pub fn menu() -> (Status, &'static str) {
    let state = match (current_command(), read()) {
        (Ok(cmd), Ok(saved)) => status(&cmd, saved.as_deref()),
        _ => Status::Unavailable,
    };
    let label = match state {
        Status::Other => tr(
            "开机自启动（改用当前路径）",
            "Start at sign-in (use this copy)",
        ),
        Status::Unavailable => tr("开机自启动（不可用）", "Start at sign-in (unavailable)"),
        _ => tr("开机自启动", "Start at sign-in"),
    };
    (state, label)
}

// Only invoked after the user selects the tray menu command. Refuse to
// change a value that was edited while the menu was open.
fn requested<'a>(
    shown: Status,
    current: &'a [u16],
    saved: Option<&[u16]>,
) -> Result<Option<&'a [u16]>, &'static str> {
    if shown == Status::Unavailable || status(current, saved) != shown {
        return Err(failure());
    }
    Ok((shown != Status::Current).then_some(current))
}

pub fn toggle(shown: Status) -> Result<(), &'static str> {
    let cmd = current_command()?;
    let desired = requested(shown, &cmd, read()?.as_deref())?;
    let path = wide(RUN);
    let name = wide(VALUE);
    let result = unsafe {
        match desired {
            Some(value) => RegSetKeyValueW(
                CURRENT_USER,
                path.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr(),
                std::mem::size_of_val(value) as u32,
            ),
            None => RegDeleteKeyValueW(CURRENT_USER, path.as_ptr(), name.as_ptr()),
        }
    };
    if result == 0 && read()?.as_deref() == desired {
        Ok(())
    } else {
        Err(failure())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_paths_and_user_choices() {
        let cmd = command(Path::new(r"C:\Apps\工具 目录\App.exe")).unwrap();
        assert_eq!(cmd, wide(r#""C:\Apps\工具 目录\App.exe""#));
        assert_eq!(status(&cmd, None), Status::Off);
        let enabled = requested(Status::Off, &cmd, None).unwrap();
        assert_eq!(status(&cmd, enabled), Status::Current);
        assert_eq!(requested(Status::Current, &cmd, enabled).unwrap(), None);
        let moved = command(Path::new(r"D:\New\App.exe")).unwrap();
        assert_eq!(status(&moved, enabled), Status::Other);
        assert_eq!(
            requested(Status::Other, &moved, enabled).unwrap(),
            Some(moved.as_slice())
        );
        assert!(requested(Status::Off, &moved, enabled).is_err());
    }
    #[test]
    fn reject_invalid_commands_and_overlong_paths() {
        assert!(command(Path::new("relative.exe")).is_err());
        assert!(command(Path::new(&format!(r"C:\{}\tool.exe", "x".repeat(260)))).is_err());
        let cmd = command(Path::new(r"C:\Tool.exe")).unwrap();
        let invalid = wide(r#""C:\App.exe" --unrelated"#);
        assert_eq!(status(&cmd, Some(&invalid)), Status::Unavailable);
        assert!(requested(Status::Unavailable, &cmd, Some(&invalid)).is_err());
    }
}
