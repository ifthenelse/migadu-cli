//! `migadu web-login`: obtain the admin-panel session cookie through a dedicated browser profile.
//!
//! A Chromium-family browser is started with its own profile inside the config dir (never the user's
//! real profile) and a loopback-only DevTools port. The user signs in there; the CLI only asks the
//! browser for cookies over a minimal std-only WebSocket, keeps those for admin.migadu.com, then
//! closes the browser.
//!
//! shortcut: the WebSocket client skips the `Sec-WebSocket-Accept` check (needs SHA-1), does not answer
//! pings and does not handle compressed frames; fine for a loopback DevTools peer, revisit if it is
//! ever pointed elsewhere.

use crate::api::{base64, Result};
use crate::http::Http;
use crate::web::Web;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const PANEL_HOST: &str = "admin.migadu.com";
const COOKIE_FILE: &str = "web-cookie";
const PROFILE_DIR: &str = "web-profile";

// ----- storage -----------------------------------------------------------------------------------

pub fn config_dir(env: &HashMap<String, String>) -> Option<PathBuf> {
    let get = |k: &str| env.get(k).filter(|s| !s.is_empty()).map(PathBuf::from);
    get("MIGADU_CONFIG_DIR")
        .or_else(|| get("XDG_CONFIG_HOME").map(|p| p.join("migadu")))
        .or_else(|| get("APPDATA").map(|p| p.join("migadu")))
        .or_else(|| get("HOME").map(|p| p.join(".config").join("migadu")))
}

/// The cookie saved by `web-login`, if any.
pub fn read_stored(env: &HashMap<String, String>) -> Option<String> {
    let s = std::fs::read_to_string(config_dir(env)?.join(COOKIE_FILE)).ok()?;
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

fn private_dir(p: &Path) -> Result<()> {
    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn store_cookie(dir: &Path, cookie: &str) -> Result<()> {
    private_dir(dir)?;
    let path = dir.join(COOKIE_FILE);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        o.mode(0o600);
        // an older file may have looser permissions
        if path.exists() {
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
    let mut f = o.open(&path).map_err(|e| e.to_string())?;
    f.write_all(cookie.as_bytes()).map_err(|e| e.to_string())
}

/// Deletes the stored cookie and the dedicated browser profile.
pub fn web_logout(env: &HashMap<String, String>) -> Result<Value> {
    let dir = config_dir(env).ok_or("no config directory (set MIGADU_CONFIG_DIR)")?;
    let rm = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    };
    rm(std::fs::remove_file(dir.join(COOKIE_FILE)))?;
    rm(std::fs::remove_dir_all(dir.join(PROFILE_DIR)))?;
    Ok(json!({ "stored_cookie": false, "profile_removed": true }))
}

// ----- cookie selection ---------------------------------------------------------------------------

/// `Cookie` header from DevTools cookie objects, keeping only cookies the browser would send to
/// admin.migadu.com (host cookie or a `migadu.com` domain cookie). Nothing else is ever kept.
pub fn panel_cookie_header(cookies: &[Value]) -> Option<String> {
    let parts: Vec<String> = cookies
        .iter()
        .filter_map(|c| {
            let d = c["domain"].as_str()?.trim_start_matches('.');
            let name = c["name"].as_str().filter(|n| !n.is_empty())?;
            (d == PANEL_HOST || d == "migadu.com")
                .then(|| format!("{name}={}", c["value"].as_str().unwrap_or("")))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

// ----- minimal WebSocket client (RFC 6455, client side) ---------------------------------------------

pub struct Ws<S: Read + Write> {
    s: S,
    id: u64,
}

fn mask_key() -> [u8; 4] {
    let n = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    n.wrapping_mul(2654435761).to_be_bytes()
}

impl<S: Read + Write> Ws<S> {
    pub fn handshake(mut s: S, host: &str, path: &str) -> Result<Self> {
        let key = base64(&mask_key().repeat(4));
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n");
        s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).map_err(|e| e.to_string())?;
            head.push(b[0]);
            if head.len() > 8192 {
                return Err("DevTools handshake response too long".into());
            }
        }
        if !head.starts_with(b"HTTP/1.1 101") {
            return Err("DevTools refused the WebSocket upgrade".into());
        }
        Ok(Ws { s, id: 0 })
    }

    pub fn send_text(&mut self, text: &str) -> Result<()> {
        let p = text.as_bytes();
        let mut f = vec![0x81];
        match p.len() {
            n if n < 126 => f.push(0x80 | n as u8),
            n if n <= 0xFFFF => {
                f.push(0x80 | 126);
                f.extend((n as u16).to_be_bytes());
            }
            n => {
                f.push(0x80 | 127);
                f.extend((n as u64).to_be_bytes());
            }
        }
        let k = mask_key();
        f.extend(k);
        f.extend(p.iter().enumerate().map(|(i, b)| b ^ k[i % 4]));
        self.s.write_all(&f).map_err(|e| e.to_string())
    }

    pub fn recv_text(&mut self) -> Result<String> {
        let mut msg = Vec::new();
        loop {
            let mut h = [0u8; 2];
            self.s.read_exact(&mut h).map_err(|e| e.to_string())?;
            let (fin, op) = (h[0] & 0x80 != 0, h[0] & 0x0F);
            let mut len = (h[1] & 0x7F) as u64;
            if len >= 126 {
                let mut b = vec![0u8; if len == 126 { 2 } else { 8 }];
                self.s.read_exact(&mut b).map_err(|e| e.to_string())?;
                len = b.iter().fold(0, |a, x| a << 8 | *x as u64);
            }
            if len > 16 << 20 {
                return Err("DevTools frame too large".into());
            }
            let mut mask = [0u8; 4];
            let masked = h[1] & 0x80 != 0;
            if masked {
                self.s.read_exact(&mut mask).map_err(|e| e.to_string())?;
            }
            let mut p = vec![0u8; len as usize];
            self.s.read_exact(&mut p).map_err(|e| e.to_string())?;
            if masked {
                p.iter_mut()
                    .enumerate()
                    .for_each(|(i, b)| *b ^= mask[i % 4]);
            }
            match op {
                8 => return Err("browser closed the DevTools connection".into()),
                9 | 10 => continue,
                _ => msg.extend(p),
            }
            if fin {
                return String::from_utf8(msg).map_err(|e| e.to_string());
            }
        }
    }

    /// One DevTools command; events and other replies are skipped.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let id = self.id;
        self.send_text(&json!({ "id": id, "method": method, "params": params }).to_string())?;
        loop {
            let v: Value = serde_json::from_str(&self.recv_text()?).map_err(|e| e.to_string())?;
            if v["id"] == json!(id) {
                if let Some(e) = v["error"]["message"].as_str() {
                    return Err(format!("DevTools {method}: {e}"));
                }
                return Ok(v["result"].clone());
            }
        }
    }
}

// ----- browser seam ---------------------------------------------------------------------------------

pub trait Session {
    /// Every cookie object the browser holds (filtering happens in `panel_cookie_header`).
    fn cookies(&mut self) -> Result<Vec<Value>>;
    fn close(&mut self);
}

pub trait Launcher {
    /// `Ok(None)` when no Chromium-family browser is installed.
    fn launch(&self, profile: &Path) -> Result<Option<Box<dyn Session>>>;
    /// Hide or show typed input for the paste fallback (best effort).
    fn echo(&self, _on: bool) {}
}

struct Chrome {
    ws: Ws<TcpStream>,
    child: Child,
}

impl Session for Chrome {
    fn cookies(&mut self) -> Result<Vec<Value>> {
        let r = self.ws.call("Storage.getCookies", json!({}))?;
        Ok(r["cookies"].as_array().cloned().unwrap_or_default())
    }
    fn close(&mut self) {
        let _ = self.ws.call("Browser.close", json!({}));
        for _ in 0..50 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Candidate browser executables, best first. Pure so it can be tested for every platform.
pub fn browser_candidates(os: &str, env: &HashMap<String, String>) -> Vec<PathBuf> {
    let e = |k: &str| env.get(k).filter(|s| !s.is_empty()).map(PathBuf::from);
    match os {
        "macos" => [
            "Google Chrome",
            "Chromium",
            "Microsoft Edge",
            "Brave Browser",
        ]
        .iter()
        .map(|n| PathBuf::from(format!("/Applications/{n}.app/Contents/MacOS/{n}")))
        .collect(),
        "windows" => {
            let rels = [
                r"Google\Chrome\Application\chrome.exe",
                r"Microsoft\Edge\Application\msedge.exe",
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
                r"Chromium\Application\chrome.exe",
            ];
            ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
                .iter()
                .filter_map(|k| e(k))
                .flat_map(|base| rels.iter().map(move |r| base.join(r)))
                .collect()
        }
        _ => {
            let path = env.get("PATH").cloned().unwrap_or_default();
            let names = [
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
                "microsoft-edge",
                "brave-browser",
            ];
            names
                .iter()
                .flat_map(|n| std::env::split_paths(&path).map(move |d| d.join(n)))
                .collect()
        }
    }
}

pub struct ChromeLauncher {
    pub env: HashMap<String, String>,
}

impl Launcher for ChromeLauncher {
    fn launch(&self, profile: &Path) -> Result<Option<Box<dyn Session>>> {
        let Some(bin) = browser_candidates(std::env::consts::OS, &self.env)
            .into_iter()
            .find(|p| p.is_file())
        else {
            return Ok(None);
        };
        private_dir(profile)?;
        let port_file = profile.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&port_file);
        let mut child = Command::new(bin)
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--remote-debugging-port=0",
                "--remote-debugging-address=127.0.0.1",
                "--no-first-run",
                "--no-default-browser-check",
            ])
            .arg(format!("https://{PANEL_HOST}/"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start the browser: {e}"))?;
        let started = Instant::now();
        let (port, path) = loop {
            if let Ok(s) = std::fs::read_to_string(&port_file) {
                let mut l = s.lines();
                if let (Some(p), Some(path)) = (l.next(), l.next()) {
                    if let Ok(p) = p.trim().parse::<u16>() {
                        break (p, path.trim().to_string());
                    }
                }
            }
            if matches!(child.try_wait(), Ok(Some(_)))
                || started.elapsed() > Duration::from_secs(20)
            {
                let _ = child.kill();
                return Err("the browser did not open a DevTools port (is another window using the migadu profile?)".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let tcp = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        let ws = Ws::handshake(tcp, &format!("127.0.0.1:{port}"), &path)?;
        Ok(Some(Box::new(Chrome { ws, child })))
    }

    fn echo(&self, on: bool) {
        // best effort; Windows consoles are left alone
        if cfg!(unix) {
            let _ = Command::new("stty")
                .arg(if on { "echo" } else { "-echo" })
                .stdin(Stdio::inherit())
                .stderr(Stdio::null())
                .status();
        }
    }
}

// ----- the command ----------------------------------------------------------------------------------

pub struct Timing {
    pub timeout: Duration,
    pub interval: Duration,
}

pub const TIMING: Timing = Timing {
    timeout: Duration::from_secs(300),
    interval: Duration::from_secs(2),
};

/// Whether the panel accepts this cookie (the plan page needs a signed-in session).
fn accepted(cookie: &str, http: &dyn Http) -> bool {
    Web::new(cookie, http).plan().is_ok()
}

pub fn web_login(
    env: &HashMap<String, String>,
    http: &dyn Http,
    launcher: &dyn Launcher,
    stdin: &dyn Fn() -> String,
    note: &mut dyn FnMut(&str),
    timing: &Timing,
) -> Result<Value> {
    let dir = config_dir(env).ok_or("no config directory (set MIGADU_CONFIG_DIR)")?;
    let Some(mut session) = launcher.launch(&dir.join(PROFILE_DIR))? else {
        note("No Chromium-family browser found (Chrome, Chromium, Edge, Brave). Manual steps:");
        note("  1. Sign in at https://admin.migadu.com in your browser.");
        note("  2. Open developer tools, Network tab, reload, pick a request to admin.migadu.com.");
        note("  3. Copy the value of its Cookie request header and paste it here, then press Enter and Ctrl-D (input is hidden).");
        launcher.echo(false);
        let pasted = stdin();
        launcher.echo(true);
        let c = pasted.trim();
        let c = c.strip_prefix("Cookie:").unwrap_or(c).trim();
        if c.is_empty() || c.contains(['\n', '\r']) {
            return Err("no cookie received".into());
        }
        if !accepted(c, http) {
            return Err("the panel did not accept that cookie (expired or copied wrongly)".into());
        }
        store_cookie(&dir, c)?;
        return Ok(json!({ "stored": true, "via": "paste" }));
    };
    note("A browser window opened on admin.migadu.com with a dedicated migadu profile. Sign in there; it closes by itself.");
    let started = Instant::now();
    let mut last_tried = String::new();
    let result = loop {
        match session.cookies() {
            Ok(all) => {
                if let Some(c) = panel_cookie_header(&all) {
                    if c != last_tried {
                        if accepted(&c, http) {
                            break Ok(c);
                        }
                        last_tried = c;
                    }
                }
            }
            Err(e) => break Err(e),
        }
        if started.elapsed() >= timing.timeout {
            break Err(format!(
                "timed out after {}s waiting for a signed-in session; run `migadu web-login` again",
                timing.timeout.as_secs()
            ));
        }
        std::thread::sleep(timing.interval);
    };
    session.close();
    store_cookie(&dir, &result?)?;
    Ok(json!({ "stored": true, "via": "browser" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn read_frame(s: &mut TcpStream) -> String {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).unwrap();
        assert_eq!(h[0], 0x81);
        assert_ne!(h[1] & 0x80, 0, "client frames must be masked");
        let len = match h[1] & 0x7F {
            126 => {
                let mut b = [0u8; 2];
                s.read_exact(&mut b).unwrap();
                u16::from_be_bytes(b) as usize
            }
            n => n as usize,
        };
        let mut m = [0u8; 4];
        s.read_exact(&mut m).unwrap();
        let mut p = vec![0u8; len];
        s.read_exact(&mut p).unwrap();
        p.iter()
            .enumerate()
            .map(|(i, b)| (b ^ m[i % 4]) as char)
            .collect()
    }

    fn frame(s: &mut TcpStream, text: &str) {
        let n = text.len();
        let mut f = vec![0x81];
        if n < 126 {
            f.push(n as u8);
        } else {
            f.push(126);
            f.extend((n as u16).to_be_bytes());
        }
        f.extend(text.as_bytes());
        s.write_all(&f).unwrap();
    }

    #[test]
    fn websocket_handshake_masking_and_call_against_a_fake_server() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                s.read_exact(&mut b).unwrap();
                head.push(b[0]);
            }
            let head = String::from_utf8(head).unwrap();
            assert!(head.starts_with("GET /devtools/browser/x HTTP/1.1"));
            assert!(head.contains("Host: 127.0.0.1"));
            assert!(head.contains("Sec-WebSocket-Version: 13"));
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n")
                .unwrap();
            let req: Value = serde_json::from_str(&read_frame(&mut s)).unwrap();
            assert_eq!(req["method"], "Storage.getCookies");
            frame(&mut s, r#"{"method":"Event.noise","params":{}}"#);
            let big = "x".repeat(300); // exercises the 16-bit length form
            frame(
                &mut s,
                &format!(
                    r#"{{"id":{},"result":{{"pad":"{big}","cookies":[]}}}}"#,
                    req["id"]
                ),
            );
            let long: Value = serde_json::from_str(&read_frame(&mut s)).unwrap();
            assert_eq!(long["params"]["p"].as_str().unwrap().len(), 200);
            frame(
                &mut s,
                &format!(r#"{{"id":{},"error":{{"message":"nope"}}}}"#, long["id"]),
            );
        });
        let tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut ws =
            Ws::handshake(tcp, &format!("127.0.0.1:{port}"), "/devtools/browser/x").unwrap();
        let r = ws.call("Storage.getCookies", json!({})).unwrap();
        assert_eq!(r["cookies"], json!([]));
        let e = ws
            .call("Big.call", json!({ "p": "y".repeat(200) }))
            .unwrap_err();
        assert_eq!(e, "DevTools Big.call: nope");
        t.join().unwrap();
    }

    #[test]
    fn only_admin_panel_cookies_are_selected() {
        let c = [
            json!({"name":"a","value":"1","domain":"admin.migadu.com"}),
            json!({"name":"b","value":"2","domain":".migadu.com"}),
            json!({"name":"evil","value":"3","domain":"example.com"}),
            json!({"name":"sub","value":"4","domain":"other.migadu.com"}),
            json!({"name":"e","value":"5","domain":"notmigadu.com"}),
        ];
        assert_eq!(panel_cookie_header(&c).as_deref(), Some("a=1; b=2"));
        assert_eq!(panel_cookie_header(&c[2..]), None);
    }

    #[test]
    fn browser_candidates_cover_each_platform() {
        let env = HashMap::from([
            ("PATH".to_string(), "/usr/bin".to_string()),
            ("ProgramFiles".to_string(), r"C:\PF".to_string()),
        ]);
        assert!(browser_candidates("macos", &env)
            .iter()
            .any(|p| p.ends_with("Brave Browser")));
        assert!(browser_candidates("linux", &env).contains(&PathBuf::from("/usr/bin/chromium")));
        assert!(browser_candidates("windows", &env)
            .iter()
            .any(|p| p.to_string_lossy().ends_with("msedge.exe")));
    }

    #[test]
    fn config_dir_prefers_override() {
        let env = HashMap::from([
            ("MIGADU_CONFIG_DIR".to_string(), "/a".to_string()),
            ("HOME".to_string(), "/h".to_string()),
        ]);
        assert_eq!(config_dir(&env), Some(PathBuf::from("/a")));
        let env = HashMap::from([("HOME".to_string(), "/h".to_string())]);
        assert_eq!(config_dir(&env), Some(PathBuf::from("/h/.config/migadu")));
    }
}
