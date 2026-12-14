//! Pure string helpers over Windows command lines.
//!
//! These live in the shared crate because both sides need them: the UI resolves
//! a startup entry's executable to offer "Open file location", and the agent
//! resolves the same command to reveal it. Keeping one implementation means the
//! two can never disagree about which file a Run key points at.

/// Expand `%VAR%` references the way Windows does; an unknown variable is left
/// untouched so the user can see what was written.
pub fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(value) => out.push_str(&value),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// First executable path in a Run-key command line.
pub fn exe_from_command(command: &str) -> Option<String> {
    let expanded = expand_env(command);
    let trimmed = expanded.trim();
    let path = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        trimmed.split_whitespace().next().unwrap_or("")
    };
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::exe_from_command;

    #[test]
    fn quoted_and_bare_commands_are_read() {
        assert_eq!(
            exe_from_command(r#""C:\Program Files\App\app.exe" --run"#).as_deref(),
            Some(r"C:\Program Files\App\app.exe")
        );
        assert_eq!(exe_from_command("app.exe /1").as_deref(), Some("app.exe"));
        assert_eq!(exe_from_command("   "), None);
    }

    #[test]
    fn unknown_variables_stay_visible() {
        assert_eq!(
            super::expand_env(r"%RTM_TEST_MISSING%\x.exe"),
            r"%RTM_TEST_MISSING%\x.exe"
        );
        // An unterminated reference is copied through untouched.
        assert_eq!(super::expand_env("50%"), "50%");
    }
}
