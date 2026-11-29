//! `web-login` / `web-logout` with a fake browser: no browser, network or real config dir is touched.
mod common;
use common::*;
use migadu::cli::{run_with, Io};
use migadu::login::{Launcher, Session};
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
    polls: Option<Vec<Vec<Value>>>,
    closed: Rc<Cell<bool>>,
    profile: RefCell<Option<PathBuf>>,
    echo: RefCell<Vec<bool>>,
}

impl FakeLauncher {
    fn new(polls: Option<Vec<Vec<Value>>>) -> Self {
        FakeLauncher {
            polls,
            closed: Rc::new(Cell::new(false)),
            profile: RefCell::new(None),
            echo: RefCell::new(vec![]),
        }
    }
}

impl Launcher for FakeLauncher {
    fn launch(&self, profile: &Path) -> Result<Option<Box<dyn Session>>, String> {
        *self.profile.borrow_mut() = Some(profile.to_path_buf());
        Ok(self.polls.clone().map(|polls| {
            Box::new(FakeSession {
                polls,
                n: 0,
                closed: self.closed.clone(),
            }) as Box<dyn Session>
        }))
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
    let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    let code = {
        let mut io = Io {
            out: &mut o,
            err: &mut er,
            stdin: &stdin,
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
    assert_eq!(
        l.profile.borrow().as_deref(),
        Some(dir.join("web-profile").as_path())
    );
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
    let t = migadu::login::Timing {
        timeout: std::time::Duration::ZERO,
        interval: std::time::Duration::ZERO,
    };
    let e = migadu::login::web_login(
        &cfg(&dir),
        &panel(),
        &l,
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
    std::fs::write(dir.join("web-cookie"), "sess=ok").unwrap();
    let l = FakeLauncher::new(None);
    for _ in 0..2 {
        let r = go(&["web-logout"], &cfg(&dir), &panel(), &l, "");
        assert_eq!(r.code, 0, "{}", r.stderr());
    }
    assert!(!dir.join("web-cookie").exists() && !dir.join("web-profile").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
