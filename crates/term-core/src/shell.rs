use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellKind {
    Pwsh,
    WindowsPowerShell,
    Cmd,
    GitBash,
    Wsl,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellProfile {
    pub id: String,
    pub name: String,
    pub kind: ShellKind,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

fn find_in_path(exe: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_git_bash() -> Option<PathBuf> {
    if let Some(git_path) = find_in_path("git.exe") {
        // Common layout: <GitRoot>\cmd\git.exe -> <GitRoot>\bin\bash.exe
        if let Some(parent) = git_path.parent().and_then(|p| p.parent()) {
            let bash = parent.join("bin").join("bash.exe");
            if bash.is_file() {
                return Some(bash);
            }
        }
    }
    for candidate in [
        r"C:\Program Files\Git\bin\bash.exe",
        r"D:\Program Files\Git\bin\bash.exe",
        r"C:\Program Files (x86)\Git\bin\bash.exe",
    ] {
        let p = Path::new(candidate);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn discover_wsl_distros() -> Vec<ShellProfile> {
    let Some(wsl_exe) = find_in_path("wsl.exe") else {
        return Vec::new();
    };
    let output = Command::new(&wsl_exe).args(["-l", "-q"]).output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() || output.stdout.is_empty() {
        return Vec::new();
    }

    // `wsl.exe -l -q` outputs UTF-16LE on Windows 11 (sometimes UTF-8 on redirected output).
    let text = if output.stdout.contains(&0u8) && output.stdout.len() % 2 == 0 {
        let utf16: Vec<u16> = output
            .stdout
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&utf16)
    } else {
        String::from_utf8_lossy(&output.stdout).to_string()
    };

    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty())
        .map(|distro| {
            let slug: String = distro
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();
            ShellProfile {
                id: format!("wsl-{slug}"),
                name: format!("WSL: {distro}"),
                kind: ShellKind::Wsl,
                program: wsl_exe.to_string_lossy().to_string(),
                args: vec!["-d".into(), distro.to_string()],
            }
        })
        .collect()
}

/// Discovers installed WSL distributions via `wsl.exe -l -q`.
/// May spawn an external process and take hundreds of milliseconds on Windows,
/// so callers should run it off the UI thread unless a WSL shell is immediately required.
pub fn discover_wsl_shells() -> Vec<ShellProfile> {
    discover_wsl_distros()
}

/// Discovers fast local Windows shells (`pwsh`, `powershell`, `cmd`, `git-bash`)
/// without spawning external subprocesses.
pub fn discover_local_shells() -> Vec<ShellProfile> {
    let mut shells = Vec::new();

    if let Some(pwsh) = find_in_path("pwsh.exe").or_else(|| {
        let p = PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe");
        p.is_file().then_some(p)
    }) {
        shells.push(ShellProfile {
            id: "pwsh".into(),
            name: "PowerShell 7".into(),
            kind: ShellKind::Pwsh,
            program: pwsh.to_string_lossy().to_string(),
            args: vec!["-NoLogo".into()],
        });
    }

    if let Some(ps5) = find_in_path("powershell.exe").or_else(|| {
        let p = PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        p.is_file().then_some(p)
    }) {
        shells.push(ShellProfile {
            id: "powershell".into(),
            name: "Windows PowerShell".into(),
            kind: ShellKind::WindowsPowerShell,
            program: ps5.to_string_lossy().to_string(),
            args: vec!["-NoLogo".into()],
        });
    }

    let cmd = find_in_path("cmd.exe").unwrap_or_else(|| PathBuf::from("cmd.exe"));
    shells.push(ShellProfile {
        id: "cmd".into(),
        name: "Command Prompt".into(),
        kind: ShellKind::Cmd,
        program: cmd.to_string_lossy().to_string(),
        args: Vec::new(),
    });

    if let Some(bash) = find_git_bash() {
        shells.push(ShellProfile {
            id: "git-bash".into(),
            name: "Git Bash".into(),
            kind: ShellKind::GitBash,
            program: bash.to_string_lossy().to_string(),
            args: vec!["--login".into(), "-i".into()],
        });
    }

    shells
}

/// Discovers installed Windows 11 shells in preferred display order.
pub fn discover_shells() -> Vec<ShellProfile> {
    let mut shells = discover_local_shells();
    shells.extend(discover_wsl_distros());
    shells
}

/// Picks the preferred shell id if present, otherwise `pwsh` > `powershell` > `cmd` > first.
pub fn default_shell(
    shells: &[ShellProfile],
    preferred_id: Option<&str>,
) -> ShellProfile {
    if let Some(pref) = preferred_id {
        if let Some(found) = shells.iter().find(|s| s.id == pref) {
            return found.clone();
        }
    }
    for kind in [
        ShellKind::Pwsh,
        ShellKind::WindowsPowerShell,
        ShellKind::Cmd,
    ] {
        if let Some(found) = shells.iter().find(|s| s.kind == kind) {
            return found.clone();
        }
    }
    shells
        .first()
        .cloned()
        .unwrap_or_else(|| ShellProfile {
            id: "cmd".into(),
            name: "Command Prompt".into(),
            kind: ShellKind::Cmd,
            program: "cmd.exe".into(),
            args: Vec::new(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_at_least_cmd() {
        let shells = discover_shells();
        assert!(!shells.is_empty());
        assert!(shells.iter().any(|s| s.kind == ShellKind::Cmd));
        let def = default_shell(&shells, None);
        assert!(!def.program.is_empty());
    }

    #[test]
    fn default_shell_respects_preference() {
        let shells = vec![
            ShellProfile {
                id: "pwsh".into(),
                name: "pwsh".into(),
                kind: ShellKind::Pwsh,
                program: "pwsh.exe".into(),
                args: vec![],
            },
            ShellProfile {
                id: "cmd".into(),
                name: "cmd".into(),
                kind: ShellKind::Cmd,
                program: "cmd.exe".into(),
                args: vec![],
            },
        ];
        assert_eq!(default_shell(&shells, Some("cmd")).id, "cmd");
        assert_eq!(default_shell(&shells, Some("missing")).id, "pwsh");
    }
}
