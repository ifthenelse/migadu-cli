//! Terminal prompts for `migadu login`. No crates: hidden input uses `stty` (Unix) or PowerShell (Windows).

use std::io::{BufRead, IsTerminal, Write};
use std::process::{Command, Stdio};

fn read_line() -> Option<String> {
    let mut s = String::new();
    match std::io::stdin().lock().read_line(&mut s) {
        Ok(n) if n > 0 => Some(s.trim_end_matches(['\r', '\n']).to_string()),
        _ => None,
    }
}

#[cfg(not(windows))]
fn read_hidden(_prompt: &str) -> Result<Option<String>, String> {
    let sh = |args: &[&str]| {
        Command::new("stty")
            .args(args)
            .stdin(Stdio::inherit())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| e.to_string())
            .and_then(|o| {
                if o.status.success() {
                    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
                } else {
                    Err("stty failed".to_string())
                }
            })
    };
    let saved = sh(&["-g"])?;
    sh(&["-echo"])?;
    let line = read_line();
    // Always put the terminal back, then finish the line the user could not see being typed.
    let _ = sh(&[saved.as_str()]);
    eprintln!();
    Ok(line)
}

#[cfg(windows)]
fn read_hidden(prompt: &str) -> Result<Option<String>, String> {
    let script = format!(
        "$s = Read-Host -AsSecureString '{}'; [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))",
        prompt.replace('\'', "''")
    );
    let o = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("powershell failed".into());
    }
    Ok(Some(
        String::from_utf8_lossy(&o.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_string(),
    ))
}

/// Ask on the terminal; `secret` hides what is typed. `None` when there is nothing to read.
pub fn ask(prompt: &str, secret: bool) -> Option<String> {
    if secret && std::io::stdin().is_terminal() {
        if cfg!(not(windows)) {
            eprint!("{prompt}");
            let _ = std::io::stderr().flush();
        }
        match read_hidden(prompt) {
            Ok(v) => return v,
            Err(e) => eprintln!("warning: cannot hide input ({e}); what you type will be visible"),
        }
    } else if secret {
        eprintln!("warning: stdin is not a terminal, so input is not hidden; prefer `--with-key` with a pipe");
    }
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    read_line()
}
