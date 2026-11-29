//! `web-login` / `web-logout` with a fake browser: no browser, network or real config dir is touched.
mod common;
use common::*;
use migadu::cli::{run_with, Io};
use migadu::weblogin::{Browser, Launch, Launcher, Session};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const PLAN: &str =
    r#"<a href="/billing/subscription">Mini / monthly</a> Active Plan renews November 27, 2026"#;

fn panel() -> Fake<'static> {
    Fake::new(|r| {
        let ok = r
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("cookie") && v.contains("sess=ok"));
        if ok {
            resp(200, PLAN)
        } else {
            redirect("/public/login")
        }
    })
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("migadu-login-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn cfg(dir: &Path) -> std::collections::HashMap<String, String> {
    env(&[("MIGADU_CONFIG_DIR", dir.to_str().unwrap())])
}

struct FakeSession {
    /// cookie sets returned by successive polls; the last one repeats
    polls: Vec<Vec<Value>>,
    n: usize,
    closed: Rc<Cell<bool>>,
}

impl Session for FakeSession {
    fn cookies(&mut self) -> Result<Vec<Value>, String> {
        let i = self.n.min(self.polls.len() - 1);
        self.n += 1;
        Ok(self.polls[i].clone())
    }
    fn close(&mut self) {
        self.closed.set(true);
    }
}

struct FakeLauncher {
    /// installed browsers and what their sessions return
    polls: Vec<(Browser, Vec<Vec<Value>>)>,
    /// installed, but launching says "unavailable" (e.g. Safari automation disabled)
    broken: Vec<Browser>,
    default: Option<Browser>,
    closed: Rc<Cell<bool>>,
    launched: RefCell<Vec<Browser>>,
    echo: RefCell<Vec<bool>>,
}

impl FakeLauncher {
    /// A Chromium-family browser when `polls` is given, nothing installed otherwise.
    fn new(polls: Option<Vec<Vec<Value>>>) -> Self {
        FakeLauncher {
            polls: polls.map(|p| (Browser::Chromium, p)).into_iter().collect(),
            broken: vec![],
            default: None,
            closed: Rc::new(Cell::new(false)),
            launched: RefCell::new(vec![]),
            echo: RefCell::new(vec![]),
        }
    }
}

impl Launcher for FakeLauncher {
    fn default_browser(&self) -> Option<Browser> {
        self.default
    }
    fn installed(&self) -> Vec<Browser> {
        let mut v: Vec<Browser> = self.polls.iter().map(|(b, _)| *b).collect();
        v.extend(&self.broken);
        v
    }
    fn launch(&self, b: Browser, _dir: &Path) -> Result<Box<dyn Session>, Launch> {
        self.launched.borrow_mut().push(b);
        if self.broken.contains(&b) {
            return Err(Launch::Unavailable("run safaridriver --enable".into()));
        }
        match self.polls.iter().find(|(x, _)| *x == b) {
            Some((_, polls)) => Ok(Box::new(FakeSession {
                polls: polls.clone(),
                n: 0,
                closed: self.closed.clone(),
            })),
            None => Err(Launch::Unavailable(format!("{b:?} is not installed"))),
        }
    }
    fn echo(&self, on: bool) {
        self.echo.borrow_mut().push(on);
    }
}

fn go(
    argv: &[&str],
    e: &std::collections::HashMap<String, String>,
    h: &Fake,
    l: &FakeLauncher,
    input: &str,
) -> Out {
    let (mut out, mut err) = (vec![], vec![]);
    let mut o = |s: &str| out.push(s.to_string());
    let mut er = |s: &str| err.push(s.to_string());
    let stdin = || input.to_string();
    let ask = |_: &str, _: bool| None;
    let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    let code = {
        let mut io = Io {
            out: &mut o,
            err: &mut er,
            stdin: &stdin,
            ask: &ask,
        };
        run_with(&argv, e, h, &FakeExec::new(), l, &mut io)
    };
    Out { code, out, err }
}

fn c(name: &str, value: &str, domain: &str) -> Value {
    json!({"name": name, "value": value, "domain": domain})
}

#[test]
fn browser_login_waits_for_a_signed_in_session_stores_it_privately_and_closes_the_browser() {
    let dir = tmp("browser");
    let l = FakeLauncher::new(Some(vec![
        vec![c("sess", "anon", "admin.migadu.com")], // visited, not signed in yet
        vec![
            c("sess", "ok", "admin.migadu.com"),
            c("track", "1", "example.com"),
        ],
    ]));
    let h = panel();
    let r = go(&["web-login"], &cfg(&dir), &h, &l, "");
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(r.json(), json!({"stored": true, "via": "browser"}));
    assert!(l.closed.get());
    assert_eq!(*l.launched.borrow(), vec![Browser::Chromium]);
    let stored = std::fs::read_to_string(dir.join("web-cookie")).unwrap();
    assert_eq!(stored, "sess=ok"); // the example.com cookie never leaves the browser
    assert!(!r.out.join("").contains("sess=ok") && !r.stderr().contains("sess=ok"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(dir.join("web-cookie")), 0o600);
        assert_eq!(mode(dir.clone()), 0o700);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn browser_login_times_out_with_a_clear_message_and_still_closes_the_browser() {
    // zero timeout is not configurable from the CLI, so drive the library directly
    let dir = tmp("timeout");
    let l = FakeLauncher::new(Some(vec![vec![c("sess", "anon", "admin.migadu.com")]]));
    let mut notes = vec![];
    let t = migadu::weblogin::Timing {
        timeout: std::time::Duration::ZERO,
        interval: std::time::Duration::ZERO,
    };
    let e = migadu::weblogin::web_login(
        &cfg(&dir),
        &panel(),
        &l,
        "auto",
        &|| String::new(),
        &mut |s: &str| notes.push(s.to_string()),
        &t,
    )
    .unwrap_err();
    assert!(e.contains("timed out"), "{e}");
    assert!(l.closed.get());
    assert!(!dir.join("web-cookie").exists());
}

#[test]
fn without_a_browser_it_prints_steps_and_accepts_a_pasted_cookie_with_hidden_input() {
    let dir = tmp("paste");
    let l = FakeLauncher::new(None);
    let r = go(
        &["web-login"],
        &cfg(&dir),
        &panel(),
        &l,
        "Cookie: sess=ok; a=b\n",
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(r.json()["via"], "paste");
    assert!(r.stderr().contains("Network tab"));
    assert_eq!(*l.echo.borrow(), vec![false, true]);
    assert_eq!(
        std::fs::read_to_string(dir.join("web-cookie")).unwrap(),
        "sess=ok; a=b"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_pasted_cookie_the_panel_rejects_is_not_stored() {
    let dir = tmp("reject");
    let r = go(
        &["web-login"],
        &cfg(&dir),
        &panel(),
        &FakeLauncher::new(None),
        "sess=bad",
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("did not accept"));
    assert!(!dir.join("web-cookie").exists());
}

#[test]
fn cookie_precedence_is_env_then_ref_then_stored() {
    let dir = tmp("precedence");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("web-cookie"), "from=stored\n").unwrap();
    let seen = |extra: &[(&str, &str)]| {
        let mut pairs = vec![("MIGADU_CONFIG_DIR", dir.to_str().unwrap())];
        pairs.extend_from_slice(extra);
        let h = Fake::new(|_| resp(200, PLAN));
        let r = go(&["tier"], &env(&pairs), &h, &FakeLauncher::new(None), "");
        assert_eq!(r.code, 0, "{}", r.stderr());
        let calls = h.calls.borrow();
        calls[0].header("cookie").unwrap().to_string()
    };
    assert_eq!(seen(&[]), "from=stored");
    // FakeExec resolves every reference to "secret"
    assert_eq!(seen(&[("MIGADU_WEB_COOKIE_REF", "pass:x")]), "secret");
    assert_eq!(
        seen(&[
            ("MIGADU_WEB_COOKIE_REF", "pass:x"),
            ("MIGADU_WEB_COOKIE", "from=env")
        ]),
        "from=env"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn expired_stored_session_tells_the_user_to_run_web_login() {
    let dir = tmp("expired");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("web-cookie"), "sess=old").unwrap();
    let r = go(
        &["tier"],
        &cfg(&dir),
        &panel(),
        &FakeLauncher::new(None),
        "",
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("migadu web-login"), "{}", r.stderr());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn web_logout_deletes_the_cookie_and_the_profile_and_is_idempotent() {
    let dir = tmp("logout");
    std::fs::create_dir_all(dir.join("web-profile/Default")).unwrap();
    std::fs::create_dir_all(dir.join("web-profile-firefox")).unwrap();
    std::fs::write(dir.join("web-cookie"), "sess=ok").unwrap();
    let l = FakeLauncher::new(None);
    for _ in 0..2 {
        let r = go(&["web-logout"], &cfg(&dir), &panel(), &l, "");
        assert_eq!(r.code, 0, "{}", r.stderr());
    }
    assert!(!dir.join("web-cookie").exists() && !dir.join("web-profile").exists());
    assert!(!dir.join("web-profile-firefox").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

fn signed_in() -> Vec<Vec<Value>> {
    vec![vec![c("sess", "ok", "admin.migadu.com")]]
}

fn all_installed() -> FakeLauncher {
    let mut l = FakeLauncher::new(Some(signed_in()));
    l.polls.push((Browser::Firefox, signed_in()));
    l.polls.push((Browser::Safari, signed_in()));
    l
}

#[test]
fn the_system_default_browser_is_used_and_browser_flag_overrides_it() {
    let dir = tmp("default");
    let mut l = all_installed();
    l.default = Some(Browser::Firefox);
    let r = go(&["web-login"], &cfg(&dir), &panel(), &l, "");
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(*l.launched.borrow(), vec![Browser::Firefox]);

    let mut l = all_installed();
    l.default = Some(Browser::Firefox);
    let r = go(
        &["web-login", "--browser", "safari"],
        &cfg(&dir),
        &panel(),
        &l,
        "",
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(*l.launched.borrow(), vec![Browser::Safari]);
    assert!(r.stderr().contains("temporary profile"));

    let r = go(
        &["web-login", "--browser", "netscape"],
        &cfg(&dir),
        &panel(),
        &all_installed(),
        "",
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("--browser must be"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unusable_default_falls_through_installed_browsers_then_to_the_paste_prompt() {
    let dir = tmp("fallthrough");
    // Safari is the default but automation is off: Chromium takes over
    let mut l = FakeLauncher::new(Some(signed_in()));
    l.broken.push(Browser::Safari);
    l.default = Some(Browser::Safari);
    let r = go(&["web-login"], &cfg(&dir), &panel(), &l, "");
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(
        *l.launched.borrow(),
        vec![Browser::Safari, Browser::Chromium]
    );
    assert!(r.stderr().contains("safaridriver --enable"));

    // Safari is all there is and it is not enabled: steps, then the hidden paste prompt
    let mut l = FakeLauncher::new(None);
    l.broken.push(Browser::Safari);
    let r = go(&["web-login"], &cfg(&dir), &panel(), &l, "sess=ok");
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(r.json()["via"], "paste");
    assert!(r.stderr().contains("safaridriver --enable") && r.stderr().contains("Manual steps"));
    std::fs::remove_dir_all(&dir).unwrap();
}
