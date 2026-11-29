//! Terminal prompts for `migadu login`. No crates: hidden input uses `stty` (Unix) or the console mode (Windows).

use std::io::{BufRead, IsTerminal, Write};
#[cfg(not(windows))]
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
fn read_hidden(_prompt: &str) -> Result<Option<String>, String> {
    // Console mode through kernel32 (always present): clear ENABLE_ECHO_INPUT, read, restore. No shell is started.
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(n: u32) -> *mut c_void;
        fn GetConsoleMode(h: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(h: *mut c_void, mode: u32) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    // SAFETY: plain Win32 calls on the process's own stdin handle with a valid out-pointer.
    let (handle, saved) = unsafe {
        let h = GetStdHandle(STD_INPUT_HANDLE);
        let mut m = 0u32;
        if h.is_null() || GetConsoleMode(h, &mut m) == 0 {
            return Err("cannot read the console mode".into());
        }
        if SetConsoleMode(h, m & !ENABLE_ECHO_INPUT) == 0 {
            return Err("cannot turn echo off".into());
        }
        (h, m)
    };
    let line = read_line();
    // SAFETY: restores the mode read above.
    unsafe { SetConsoleMode(handle, saved) };
    eprintln!();
    Ok(line)
}

/// Ask on the terminal; `secret` hides what is typed. `None` when there is nothing to read.
pub fn ask(prompt: &str, secret: bool) -> Option<String> {
    if secret && std::io::stdin().is_terminal() {
        eprint!("{prompt}");
        let _ = std::io::stderr().flush();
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
