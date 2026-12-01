//! macOS privilege elevation helper via AppleScript (`osascript`) + `nextboot-cli`.

use serde::Deserialize;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::Command;

#[derive(Debug, Deserialize)]
struct CliJsonResponse {
    ok: bool,
    message: String,
}

/// Wrap an argument in POSIX single quotes so spaces, `$`, backticks, quotes, and
/// other shell metacharacters are passed literally to `/bin/sh -c`.
pub fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Escape a shell command string for embedding inside an AppleScript double-quoted literal.
pub fn escape_applescript_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

/// Build an AppleScript `do shell script "..." with administrator privileges` command.
pub fn build_osascript_command(cli_path: &str, args: &[&str]) -> String {
    let mut parts = Vec::with_capacity(1 + args.len());
    parts.push(shell_single_quote(cli_path));
    for arg in args {
        parts.push(shell_single_quote(arg));
    }
    let shell_cmd = parts.join(" ");
    let escaped = escape_applescript_string(&shell_cmd);
    format!("do shell script \"{escaped}\" with administrator privileges")
}

/// Parse stdout/stderr returned by `osascript` running `nextboot-cli --json`.
pub fn parse_elevated_cli_output(
    success: bool,
    stdout: &str,
    stderr: &str,
) -> Result<String, String> {
    let stdout_trimmed = stdout.trim();
    let stderr_trimmed = stderr.trim();

    if let Ok(parsed) = serde_json::from_str::<CliJsonResponse>(stdout_trimmed) {
        if parsed.ok {
            return Ok(parsed.message);
        }
        return Err(parsed.message);
    }

    if success {
        return Ok(if stdout_trimmed.is_empty() {
            "操作已完成".to_string()
        } else {
            stdout_trimmed.to_string()
        });
    }

    let stderr_lower = stderr_trimmed.to_ascii_lowercase();
    if stderr_trimmed.contains("-128")
        || stderr_lower.contains("user canceled")
        || stderr_lower.contains("user cancelled")
    {
        return Err("已取消管理员授权。".to_string());
    }

    if let (Some(start), Some(end)) = (stderr_trimmed.find('{'), stderr_trimmed.rfind('}')) {
        if start < end {
            if let Ok(parsed) = serde_json::from_str::<CliJsonResponse>(&stderr_trimmed[start..=end])
            {
                if !parsed.ok {
                    return Err(parsed.message);
                }
            }
        }
    }

    let detail = if !stderr_trimmed.is_empty() {
        stderr_trimmed
    } else if !stdout_trimmed.is_empty() {
        stdout_trimmed
    } else {
        "未知错误"
    };
    Err(format!("提权执行失败: {detail}"))
}

#[cfg(target_os = "macos")]
fn find_cli_binary() -> Result<PathBuf, String> {
    // 1. Sibling binary next to the GUI executable (inside .app/Contents/MacOS/nextboot-cli)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("nextboot-cli");
            if sibling.is_file() {
                return Ok(sibling);
            }
        }
    }

    // 2. Standard Intel / Apple Silicon Homebrew & local installation paths
    for candidate in [
        "/usr/local/bin/nextboot-cli",
        "/opt/homebrew/bin/nextboot-cli",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Ok(path);
        }
    }

    // 3. Fallback to PATH lookup via `which`
    if let Ok(output) = Command::new("which").arg("nextboot-cli").output() {
        if output.status.success() {
            let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path_str.is_empty() {
                let path = PathBuf::from(path_str);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }

    Err(
        "未找到提权辅助程序 nextboot-cli（请确认已将 NextBoot.app 完整拖入应用程序目录，或已安装 nextboot-cli）。"
            .to_string(),
    )
}

/// Execute `nextboot-cli` via macOS `/usr/bin/osascript` administrator privileges prompt
/// so NextBoot.app stays unprivileged and prompts once per write/reboot action.
#[cfg(target_os = "macos")]
pub fn run_privileged_cli(args: &[&str]) -> Result<String, String> {
    let cli_path = find_cli_binary()?;
    let cli_str = cli_path.to_str().ok_or_else(|| {
        format!(
            "nextboot-cli 路径包含无效 UTF-8 字符: {}",
            cli_path.display()
        )
    })?;

    let mut full_args = Vec::with_capacity(args.len() + 1);
    full_args.push("--json");
    full_args.extend_from_slice(args);

    let script = build_osascript_command(cli_str, &full_args);
    let output = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .map_err(|e| format!("调用 macOS 提权弹窗 (/usr/bin/osascript) 失败: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_elevated_cli_output(output.status.success(), &stdout, &stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_single_quote_escapes_special_characters_safely() {
        assert_eq!(shell_single_quote("simple"), "'simple'");
        assert_eq!(
            shell_single_quote("/Applications/My App/nextboot-cli"),
            "'/Applications/My App/nextboot-cli'"
        );
        assert_eq!(shell_single_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_single_quote("$HOME `id` \"x\""), "'$HOME `id` \"x\"'");
    }

    #[test]
    fn escape_applescript_string_escapes_backslashes_quotes_and_controls() {
        assert_eq!(
            escape_applescript_string(r#"a\b "quoted""#),
            r#"a\\b \"quoted\""#
        );
        assert_eq!(escape_applescript_string("line1\nline2"), r"line1\nline2");
    }

    #[test]
    fn build_osascript_command_handles_spaces_quotes_dollars_and_backticks() {
        let cmd = build_osascript_command(
            "/Volumes/Mac HD/NextBoot.app/Contents/MacOS/nextboot-cli",
            &["--json", "next", "0001", "Bob's $HOME `uname`"],
        );
        assert_eq!(
            cmd,
            "do shell script \"'/Volumes/Mac HD/NextBoot.app/Contents/MacOS/nextboot-cli' '--json' 'next' '0001' 'Bob'\\\\''s $HOME `uname`'\" with administrator privileges"
        );
    }

    #[test]
    fn parse_elevated_cli_output_handles_json_ok_and_error() {
        let ok = parse_elevated_cli_output(
            true,
            r#"{"ok":true,"message":"已设置下一次重启进入 Boot0001"}"#,
            "",
        )
        .unwrap();
        assert_eq!(ok, "已设置下一次重启进入 Boot0001");

        let err = parse_elevated_cli_output(
            false,
            r#"{"ok":false,"message":"nvram 写入失败"}"#,
            "",
        )
        .unwrap_err();
        assert_eq!(err, "nvram 写入失败");

        let stderr_json_err = parse_elevated_cli_output(
            false,
            "",
            r#"execution error: {"ok":false,"message":"BootNext 权限不足"} (1)"#,
        )
        .unwrap_err();
        assert_eq!(stderr_json_err, "BootNext 权限不足");
    }

    #[test]
    fn parse_elevated_cli_output_handles_user_cancellation_and_plain_fallback() {
        let cancel_code =
            parse_elevated_cli_output(false, "", "execution error: User canceled. (-128)")
                .unwrap_err();
        assert_eq!(cancel_code, "已取消管理员授权。");

        let cancel_text =
            parse_elevated_cli_output(false, "", "User canceled").unwrap_err();
        assert_eq!(cancel_text, "已取消管理员授权。");

        let plain_ok = parse_elevated_cli_output(true, "done", "").unwrap();
        assert_eq!(plain_ok, "done");

        let empty_ok = parse_elevated_cli_output(true, "   ", "").unwrap();
        assert_eq!(empty_ok, "操作已完成");

        let generic_err = parse_elevated_cli_output(false, "", "permission denied").unwrap_err();
        assert!(generic_err.contains("permission denied"));
    }
}
