//! Windows-safe process spawning: never concatenate a shell string.
//! `std::process::Command` passes argv directly (CreateProcess on Windows).

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

/// Build a Command with separate argv. Safe for paths that contain spaces.
pub fn spawn_command(exe: impl AsRef<OsStr>, args: &[impl AsRef<OsStr>]) -> Command {
    let mut c = Command::new(exe);
    for a in args {
        c.arg(a);
    }
    c
}

/// Display-only quoting (logs). Not used to build a shell command.
pub fn quote_for_cmd_display(s: &str) -> String {
    if s.is_empty() {
        return "\"\"".into();
    }
    let needs = s.chars().any(|c| c.is_whitespace() || c == '"' || c == '&' || c == '|');
    if !needs {
        return s.to_string();
    }
    let escaped = s.replace('"', "\\\"");
    format!("\"{escaped}\"")
}

pub fn path_display(p: &Path) -> String {
    quote_for_cmd_display(&p.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn t_win_01_spaces_in_path_are_separate_args() {
        let dir = PathBuf::from(r"C:\Users\Test User\Hoard Vault\data dir");
        let cmd = spawn_command("yt-dlp", &[dir.as_os_str(), OsStr::new("-j")]);
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args[0], r"C:\Users\Test User\Hoard Vault\data dir");
        assert_eq!(quote_for_cmd_display("data dir"), "\"data dir\"");
    }
}
