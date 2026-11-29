//! `migadu web-login`: obtain the admin-panel session cookie through a dedicated browser profile.
//!
//! Chromium-family (DevTools) and Firefox (WebDriver BiDi) are started with their own profile inside the
//! config dir (never the user's real profile) and a loopback-only debugging port; Safari is driven through
//! `safaridriver`, which uses a clean temporary profile. The user signs in there; the CLI only asks the
//! browser for cookies, keeps those for admin.migadu.com, then closes the browser.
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
const PROFILE_DIR_FIREFOX: &str = "web-profile-firefox";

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
    rm(std::fs::remove_dir_all(dir.join(PROFILE_DIR_FIREFOX)))?;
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
                // DevTools: {"error":{"message"}}; BiDi: {"type":"error","error":"..","message":".."}
                if let Some(e) = v["error"]["message"].as_str().or(v["message"].as_str()) {
                    return Err(format!("DevTools {method}: {e}"));
                }
                return Ok(v["result"].clone());
            }
        }
    }
}

// ----- browser seam ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    Chromium,
    Firefox,
    Safari,
}

impl Browser {
    /// Parses the `--browser` value; `auto` is `Ok(None)`.
    pub fn parse(s: &str) -> Result<Option<Browser>> {
        match s {
            "auto" => Ok(None),
            "chrome" | "chromium" | "edge" | "brave" => Ok(Some(Browser::Chromium)),
            "firefox" => Ok(Some(Browser::Firefox)),
            "safari" => Ok(Some(Browser::Safari)),
            _ => Err("--browser must be chrome, firefox, safari or auto".into()),
        }
    }
}

/// Maps a default-browser identifier (bundle id, desktop file, registry ProgId) to a supported browser.
pub fn map_default(id: &str) -> Option<Browser> {
    let id = id.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| id.contains(w));
    if has(&["firefox"]) {
        Some(Browser::Firefox)
    } else if has(&["safari"]) {
        Some(Browser::Safari)
    } else if has(&["chrome", "chromium", "edge", "msedge", "brave"]) {
        Some(Browser::Chromium)
    } else {
        None
    }
}

/// Handler of the `https` scheme in the JSON form of the macOS LaunchServices secure plist.
pub fn default_from_launchservices(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    v["LSHandlers"]
        .as_array()?
        .iter()
        .find(|h| h["LSHandlerURLScheme"] == "https")
        .and_then(|h| h["LSHandlerRoleAll"].as_str().map(String::from))
}

/// Value after `ProgId    REG_SZ` in `reg query` output.
pub fn progid_from_reg(out: &str) -> Option<String> {
    out.lines()
        .find(|l| l.trim_start().starts_with("ProgId"))
        .and_then(|l| l.split("REG_SZ").nth(1))
        .map(|s| s.trim().to_string())
}

/// Browsers to try, best first: the explicit choice alone, or the default (if installed) followed by
/// the installed ones in the order Chromium-family, Firefox, Safari.
pub fn choose(
    explicit: Option<Browser>,
    default: Option<Browser>,
    installed: &[Browser],
) -> Vec<Browser> {
    if let Some(b) = explicit {
        return vec![b];
    }
    let mut order: Vec<Browser> = default
        .filter(|d| installed.contains(d))
        .into_iter()
        .collect();
    for b in [Browser::Chromium, Browser::Firefox, Browser::Safari] {
        if installed.contains(&b) && !order.contains(&b) {
            order.push(b);
        }
    }
    order
}

pub trait Session {
    /// Every cookie object the browser holds (filtering happens in `panel_cookie_header`).
    fn cookies(&mut self) -> Result<Vec<Value>>;
    fn close(&mut self);
}

pub enum Launch {
    /// This browser cannot be used (not installed, automation disabled); the message says what to do.
    Unavailable(String),
    Failed(String),
}

pub trait Launcher {
    fn default_browser(&self) -> Option<Browser>;
    fn installed(&self) -> Vec<Browser>;
    /// `dir` is the config dir; the launcher keeps its own profile below it.
    fn launch(&self, browser: Browser, dir: &Path)
        -> std::result::Result<Box<dyn Session>, Launch>;
    /// Hide or show typed input for the paste fallback (best effort).
    fn echo(&self, _on: bool) {}
}

/// Chromium (DevTools) or Firefox (WebDriver BiDi): a browser process plus a WebSocket to it.
struct WsBrowser {
    ws: Ws<TcpStream>,
    child: Child,
    bidi: bool,
}

fn reap(child: &mut Child) {
    for _ in 0..50 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl Session for WsBrowser {
    fn cookies(&mut self) -> Result<Vec<Value>> {
        if !self.bidi {
            let r = self.ws.call("Storage.getCookies", json!({}))?;
            return Ok(r["cookies"].as_array().cloned().unwrap_or_default());
        }
        let r = self.ws.call("storage.getCookies", json!({}))?;
        // BiDi wraps values as {"type":"string","value":"..."}
        Ok(r["cookies"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|c| json!({ "name": c["name"], "domain": c["domain"], "value": c["value"]["value"] }))
                    .collect()
            })
            .unwrap_or_default())
    }
    fn close(&mut self) {
        let _ = self.ws.call(
            if self.bidi {
                "browser.close"
            } else {
                "Browser.close"
            },
            json!({}),
        );
        reap(&mut self.child);
    }
}

/// Candidate executables, best first. Pure so it can be tested for every platform.
pub fn browser_candidates(os: &str, env: &HashMap<String, String>, b: Browser) -> Vec<PathBuf> {
    let e = |k: &str| env.get(k).filter(|s| !s.is_empty()).map(PathBuf::from);
    let path_names = |names: &[&str]| -> Vec<PathBuf> {
        let path = env.get("PATH").cloned().unwrap_or_default();
        names
            .iter()
            .flat_map(|n| std::env::split_paths(&path).map(move |d| d.join(n)))
            .collect()
    };
    let win = |rels: &[&str]| -> Vec<PathBuf> {
        ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(|k| e(k))
            .flat_map(|base| rels.iter().map(move |r| base.join(r)))
            .collect()
    };
    match (b, os) {
        (Browser::Chromium, "macos") => [
            "Google Chrome",
            "Chromium",
            "Microsoft Edge",
            "Brave Browser",
        ]
        .iter()
        .map(|n| PathBuf::from(format!("/Applications/{n}.app/Contents/MacOS/{n}")))
        .collect(),
        (Browser::Chromium, "windows") => win(&[
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"Chromium\Application\chrome.exe",
        ]),
        (Browser::Chromium, _) => path_names(&[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "brave-browser",
        ]),
        (Browser::Firefox, "macos") => {
            vec![PathBuf::from(
                "/Applications/Firefox.app/Contents/MacOS/firefox",
            )]
        }
        (Browser::Firefox, "windows") => win(&[r"Mozilla Firefox\firefox.exe"]),
        (Browser::Firefox, _) => path_names(&["firefox"]),
        (Browser::Safari, "macos") => vec![PathBuf::from("/usr/bin/safaridriver")],
        (Browser::Safari, _) => vec![],
    }
}

pub struct SystemLauncher {
    pub env: HashMap<String, String>,
}

fn out_of(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// A free loopback port (bound then released; a race is possible but harmless: the launch just fails).
fn free_port() -> Result<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    Ok(l.local_addr().map_err(|e| e.to_string())?.port())
}

impl SystemLauncher {
    fn find(&self, b: Browser) -> Option<PathBuf> {
        browser_candidates(std::env::consts::OS, &self.env, b)
            .into_iter()
            .find(|p| p.is_file())
    }

    fn launch_chromium(
        &self,
        bin: PathBuf,
        profile: &Path,
    ) -> std::result::Result<Box<dyn Session>, Launch> {
        let f = Launch::Failed;
        private_dir(profile).map_err(f)?;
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
            .map_err(|e| Launch::Failed(format!("could not start the browser: {e}")))?;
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
                return Err(Launch::Failed("the browser did not open a DevTools port (is another window using the migadu profile?)".into()));
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let tcp =
            TcpStream::connect(("127.0.0.1", port)).map_err(|e| Launch::Failed(e.to_string()))?;
        let ws = Ws::handshake(tcp, &format!("127.0.0.1:{port}"), &path).map_err(Launch::Failed)?;
        Ok(Box::new(WsBrowser {
            ws,
            child,
            bidi: false,
        }))
    }

    fn launch_firefox(
        &self,
        bin: PathBuf,
        profile: &Path,
    ) -> std::result::Result<Box<dyn Session>, Launch> {
        private_dir(profile).map_err(Launch::Failed)?;
        let mut child = Command::new(bin)
            .arg("-no-remote")
            .arg("-profile")
            .arg(profile)
            .args(["--remote-debugging-port", "0"])
            .arg(format!("https://{PANEL_HOST}/"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Launch::Failed(format!("could not start Firefox: {e}")))?;
        // Firefox reports "WebDriver BiDi listening on ws://127.0.0.1:PORT" on stderr; keep draining it.
        let stderr = child
            .stderr
            .take()
            .ok_or(Launch::Failed("no stderr".into()))?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stderr)
                .lines()
                .map_while(|l| l.ok())
            {
                if let Some(p) = line.split("listening on ws://127.0.0.1:").nth(1) {
                    let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
                    if let Ok(port) = digits.parse::<u16>() {
                        let _ = tx.send(port);
                    }
                }
            }
        });
        let started = Instant::now();
        let port = loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(p) => break p,
                Err(_)
                    if matches!(child.try_wait(), Ok(Some(_)))
                        || started.elapsed() > Duration::from_secs(30) =>
                {
                    let _ = child.kill();
                    return Err(Launch::Failed("Firefox did not report a WebDriver BiDi port (needs Firefox 129 or newer; is another window using the migadu profile?)".into()));
                }
                Err(_) => {}
            }
        };
        let tcp =
            TcpStream::connect(("127.0.0.1", port)).map_err(|e| Launch::Failed(e.to_string()))?;
        let mut ws =
            Ws::handshake(tcp, &format!("127.0.0.1:{port}"), "/session").map_err(Launch::Failed)?;
        ws.call("session.new", json!({ "capabilities": {} }))
            .map_err(Launch::Failed)?;
        Ok(Box::new(WsBrowser {
            ws,
            child,
            bidi: true,
        }))
    }

    fn launch_safari(&self) -> std::result::Result<Box<dyn Session>, Launch> {
        let port = free_port().map_err(Launch::Failed)?;
        let child = Command::new("/usr/bin/safaridriver")
            .args(["-p", &port.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Launch::Failed(format!("could not start safaridriver: {e}")))?;
        let mut s = Safari {
            child,
            port,
            sid: String::new(),
        };
        let started = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            if started.elapsed() > Duration::from_secs(10) {
                s.close();
                return Err(Launch::Failed("safaridriver did not start".into()));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let made = s.http(
            "POST",
            "/session",
            Some(json!({"capabilities": {"alwaysMatch": {"browserName": "safari"}}})),
        );
        let sid = made
            .as_ref()
            .ok()
            .and_then(|v| v["value"]["sessionId"].as_str().map(String::from));
        let Some(sid) = sid else {
            let why = made.map_or_else(
                |e| e,
                |v| v["value"]["message"].as_str().unwrap_or("").to_string(),
            );
            s.close();
            return Err(Launch::Unavailable(format!("Safari automation is not enabled ({why}). One-time setup:\n  1. Run `sudo safaridriver --enable` (asks for your admin password).\n  2. In Safari: Settings > Advanced > Show features for web developers, then Develop > Allow Remote Automation.")));
        };
        s.sid = sid;
        s.http(
            "POST",
            &format!("/session/{}/url", s.sid),
            Some(json!({"url": format!("https://{PANEL_HOST}/")})),
        )
        .map_err(Launch::Failed)?;
        Ok(Box::new(s))
    }
}

/// safaridriver speaks WebDriver classic over HTTP on loopback; Safari opens a clean temporary profile.
struct Safari {
    child: Child,
    port: u16,
    sid: String,
}

impl Safari {
    fn http(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).map_err(|e| e.to_string())?;
        s.set_read_timeout(Some(Duration::from_secs(60))).ok();
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", self.port, body.len());
        s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&raw);
        // shortcut: take the JSON between the first '{' and the last '}', which also skips chunk framing.
        let (a, b) = (text.find('{'), text.rfind('}'));
        match (a, b) {
            (Some(a), Some(b)) if a < b => {
                serde_json::from_str(&text[a..=b]).map_err(|e| e.to_string())
            }
            _ => Err("empty safaridriver response".into()),
        }
    }
}

impl Session for Safari {
    fn cookies(&mut self) -> Result<Vec<Value>> {
        let v = self.http("GET", &format!("/session/{}/cookie", self.sid), None)?;
        if let Some(m) = v["value"]["message"].as_str() {
            return Err(m.to_string());
        }
        Ok(v["value"].as_array().cloned().unwrap_or_default())
    }
    fn close(&mut self) {
        if !self.sid.is_empty() {
            let _ = self.http("DELETE", &format!("/session/{}", self.sid), None);
        }
        reap(&mut self.child);
    }
}

impl Launcher for SystemLauncher {
    fn default_browser(&self) -> Option<Browser> {
        let id = match std::env::consts::OS {
            "macos" => {
                let home = self.env.get("HOME")?;
                let plist = format!("{home}/Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist");
                default_from_launchservices(&out_of(
                    "plutil",
                    &["-convert", "json", "-o", "-", &plist],
                )?)
            }
            "windows" => progid_from_reg(&out_of(
                "reg",
                &[
                    "query",
                    r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
                    "/v",
                    "ProgId",
                ],
            )?),
            _ => Some(
                out_of("xdg-settings", &["get", "default-web-browser"])?
                    .trim()
                    .to_string(),
            ),
        }?;
        map_default(&id)
    }

    fn installed(&self) -> Vec<Browser> {
        [Browser::Chromium, Browser::Firefox, Browser::Safari]
            .into_iter()
            .filter(|b| self.find(*b).is_some())
            .collect()
    }

    fn launch(
        &self,
        browser: Browser,
        dir: &Path,
    ) -> std::result::Result<Box<dyn Session>, Launch> {
        let Some(bin) = self.find(browser) else {
            return Err(Launch::Unavailable(format!("{browser:?} is not installed")));
        };
        match browser {
            Browser::Chromium => self.launch_chromium(bin, &dir.join(PROFILE_DIR)),
            Browser::Firefox => self.launch_firefox(bin, &dir.join(PROFILE_DIR_FIREFOX)),
            Browser::Safari => self.launch_safari(),
        }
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
    which: &str,
    stdin: &dyn Fn() -> String,
    note: &mut dyn FnMut(&str),
    timing: &Timing,
) -> Result<Value> {
    let dir = config_dir(env).ok_or("no config directory (set MIGADU_CONFIG_DIR)")?;
    let order = choose(
        Browser::parse(which)?,
        launcher.default_browser(),
        &launcher.installed(),
    );
    let mut session = None;
    for b in order {
        match launcher.launch(b, &dir) {
            Ok(s) => {
                session = Some((b, s));
                break;
            }
            Err(Launch::Unavailable(m)) => note(&m),
            Err(Launch::Failed(m)) => return Err(m),
        }
    }
    let Some((browser, mut session)) = session else {
        note("No usable browser. Manual steps:");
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
    note(if browser == Browser::Safari {
        "Safari opened a clean automation window on admin.migadu.com (a temporary profile: you sign in every time). Sign in there; it closes by itself."
    } else {
        "A browser window opened on admin.migadu.com with a dedicated migadu profile. Sign in there; it closes by itself."
    });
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
        let c = |os, b| browser_candidates(os, &env, b);
        assert!(c("macos", Browser::Chromium)
            .iter()
            .any(|p| p.ends_with("Brave Browser")));
        assert!(c("linux", Browser::Chromium).contains(&PathBuf::from("/usr/bin/chromium")));
        assert!(c("windows", Browser::Chromium)
            .iter()
            .any(|p| p.to_string_lossy().ends_with("msedge.exe")));
        assert!(c("linux", Browser::Firefox).contains(&PathBuf::from("/usr/bin/firefox")));
        assert!(c("windows", Browser::Firefox)
            .iter()
            .any(|p| p.to_string_lossy().ends_with("firefox.exe")));
        assert_eq!(
            c("macos", Browser::Safari),
            vec![PathBuf::from("/usr/bin/safaridriver")]
        );
        assert!(c("linux", Browser::Safari).is_empty());
    }

    #[test]
    fn default_browser_detection_maps_every_platform_source() {
        let ls = r#"{"LSHandlers":[{"LSHandlerURLScheme":"http","LSHandlerRoleAll":"com.apple.safari"},{"LSHandlerURLScheme":"https","LSHandlerRoleAll":"org.mozilla.firefox"}]}"#;
        assert_eq!(
            default_from_launchservices(ls).as_deref(),
            Some("org.mozilla.firefox")
        );
        assert_eq!(default_from_launchservices("{}"), None);
        let reg =
            "\r\nHKEY_CURRENT_USER\\...\\UserChoice\r\n    ProgId    REG_SZ    ChromeHTML\r\n";
        assert_eq!(progid_from_reg(reg).as_deref(), Some("ChromeHTML"));
        for (id, b) in [
            ("com.apple.Safari", Some(Browser::Safari)),
            ("org.mozilla.firefox", Some(Browser::Firefox)),
            ("firefox.desktop", Some(Browser::Firefox)),
            ("google-chrome.desktop", Some(Browser::Chromium)),
            ("com.brave.Browser", Some(Browser::Chromium)),
            ("MSEdgeHTM", Some(Browser::Chromium)),
            ("com.vivaldi.Vivaldi", None),
        ] {
            assert_eq!(map_default(id), b, "{id}");
        }
    }

    #[test]
    fn choose_prefers_default_then_installed_order_and_honours_explicit() {
        use Browser::*;
        assert_eq!(
            choose(None, Some(Firefox), &[Chromium, Firefox, Safari]),
            vec![Firefox, Chromium, Safari]
        );
        assert_eq!(
            choose(None, Some(Safari), &[Chromium, Firefox]),
            vec![Chromium, Firefox]
        );
        assert_eq!(
            choose(None, None, &[Safari, Firefox]),
            vec![Firefox, Safari]
        );
        assert_eq!(
            choose(Some(Safari), Some(Firefox), &[Firefox]),
            vec![Safari]
        );
        assert_eq!(choose(None, None, &[]), vec![]);
        assert_eq!(Browser::parse("auto"), Ok(None));
        assert_eq!(Browser::parse("firefox"), Ok(Some(Firefox)));
        assert!(Browser::parse("ie").is_err());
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
