mod common;
use common::*;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use migadu::secrets::Exec;
use migadu::store::config_dir;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const KEY: &str = "s3cr3t-api-key-0123";
// base64("a@x.org:s3cr3t-api-key-0123")
const AUTH: &str = "Basic YUB4Lm9yZzpzM2NyM3QtYXBpLWtleS0wMTIz";

fn tmp() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!(
        "migadu-login-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn cfg_env(dir: &Path, extra: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
    let mut e = env(extra);
    e.insert("MIGADU_CONFIG_DIR".into(), dir.display().to_string());
    e
}

fn api_ok() -> Fake<'static> {
    Fake::new(|_| json_resp(200, json!({ "domains": [] })))
}

fn config(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap()
}

fn no_secret_anywhere(r: &Out, exec: &MemExec) {
    assert!(!r.out.join("\n").contains(KEY), "key in stdout");
    assert!(!r.stderr().contains(KEY), "key in stderr");
    for argv in exec.argv.borrow().iter() {
        assert!(!argv.join(" ").contains(KEY), "key in argv: {argv:?}");
    }
}

#[test]
fn login_validates_against_domains_then_stores_in_file_with_no_keychain() {
    let dir = tmp();
    let (h, x) = (api_ok(), MemExec::new());
    let r = run_cli_with(
        &["login", "--no-keychain", "-d", "x.org"],
        &cfg_env(&dir, &[]),
        &h,
        &x,
        "",
        &["a@x.org", KEY],
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    let calls = h.calls.borrow();
    assert_eq!(calls[0].url, "https://api.migadu.com/v1/domains");
    assert_eq!(calls[0].header("authorization"), Some(AUTH));
    let c = config(&dir);
    assert_eq!(c["email"], "a@x.org");
    assert_eq!(c["api_key"], KEY);
    assert_eq!(c["domain"], "x.org");
    assert_eq!(r.json()["credential"], "config file");
    no_secret_anywhere(&r, &x);
    assert!(x.argv.borrow().is_empty());
}

#[cfg(unix)]
#[test]
fn config_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tmp();
    let (h, x) = (api_ok(), MemExec::new());
    // A pre-existing wide-open file must be tightened too.
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.json"), "{}").unwrap();
    std::fs::set_permissions(
        dir.join("config.json"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let r = run_cli_with(
        &["login", "--no-keychain", "--email", "a@x.org", "--with-key"],
        &cfg_env(&dir, &[]),
        &h,
        &x,
        KEY,
        &[],
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    let mode = std::fs::metadata(dir.join("config.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let fresh = tmp().join("nested");
    run_cli_with(
        &["login", "--no-keychain", "--email", "a@x.org", "--with-key"],
        &cfg_env(&fresh, &[]),
        &h,
        &x,
        KEY,
        &[],
    );
    assert_eq!(
        std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn keychain_gets_the_key_on_stdin_never_argv_and_the_file_has_no_key() {
    let dir = tmp();
    let (h, x) = (api_ok(), MemExec::new());
    let r = run_cli_with(
        &["login", "--email", "a@x.org", "--with-key"],
        &cfg_env(&dir, &[]),
        &h,
        &x,
        KEY,
        &[],
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(r.json()["credential"], "OS keychain");
    no_secret_anywhere(&r, &x);
    assert!(x.inputs.borrow()[0].contains(KEY), "key travels on stdin");
    let c = config(&dir);
    assert_eq!(c["keychain"], true);
    assert!(c.get("api_key").is_none());
    assert!(!std::fs::read_to_string(dir.join("config.json"))
        .unwrap()
        .contains(KEY));

    // Later commands need no environment: the key comes back from the keychain.
    let h2 = api_ok();
    let r = run_cli_with(&["domains", "list"], &cfg_env(&dir, &[]), &h2, &x, "", &[]);
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert_eq!(h2.calls.borrow()[0].header("authorization"), Some(AUTH));
    let w = run_cli_with(&["whoami"], &cfg_env(&dir, &[]), &h2, &x, "", &[]);
    assert_eq!(w.json()["credential_source"], "OS keychain");
    assert_eq!(w.json()["email"], "a@x.org");
    assert!(!w.out.join("").contains(KEY));

    // Logout clears the keychain entry and the file.
    let l = run_cli_with(&["logout"], &cfg_env(&dir, &[]), &h2, &x, "", &[]);
    assert_eq!(l.json()["logged_out"], true);
    assert!(!dir.join("config.json").exists());
    assert!(x
        .exec("security", &["find-generic-password".into()])
        .is_err());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_failing_keychain_falls_back_to_the_file_with_a_warning() {
    let dir = tmp();
    let h = api_ok();
    let mut x = MemExec::new();
    x.fail_store = true;
    let r = run_cli_with(
        &["login", "--email", "a@x.org", "--with-key"],
        &cfg_env(&dir, &[]),
        &h,
        &x,
        KEY,
        &[],
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    assert!(r.stderr().contains("keychain unavailable"));
    assert_eq!(r.json()["credential"], "config file");
    assert_eq!(config(&dir)["api_key"], KEY);
    no_secret_anywhere(&r, &x);
}

#[test]
fn rejected_credentials_save_nothing() {
    let dir = tmp();
    let h = Fake::new(|_| json_resp(401, json!({ "error": "unauthorized" })));
    let x = MemExec::new();
    let r = run_cli_with(
        &["login", "--no-keychain", "--email", "a@x.org", "--with-key"],
        &cfg_env(&dir, &[]),
        &h,
        &x,
        KEY,
        &[],
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("nothing was saved"));
    assert!(!dir.join("config.json").exists());
    assert!(!r.stderr().contains(KEY));
}

#[test]
fn login_without_a_terminal_or_flags_fails_clearly() {
    let dir = tmp();
    let r = run_cli_with(
        &["login"],
        &cfg_env(&dir, &[]),
        &api_ok(),
        &MemExec::new(),
        "",
        &[],
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("--email"));
}

#[test]
fn reference_is_stored_instead_of_the_key_and_resolved_on_use() {
    let dir = tmp();
    let (h, x) = (api_ok(), FakeExec::new());
    let r = run_cli_with(
        &[
            "login",
            "--email",
            "a@x.org",
            "--ref",
            "op://V/Migadu/credential",
        ],
        &cfg_env(&dir, &[]),
        &h,
        &x,
        "",
        &[],
    );
    assert_eq!(r.code, 0, "{}", r.stderr());
    let c = config(&dir);
    assert_eq!(c["api_key_ref"], "op://V/Migadu/credential");
    assert!(c.get("api_key").is_none() && c.get("keychain").is_none());
    let w = run_cli_with(&["whoami"], &cfg_env(&dir, &[]), &h, &x, "", &[]);
    assert_eq!(w.json()["credential_source"], "stored reference (op)");
    assert_eq!(
        x.0.borrow().last().unwrap(),
        &vec![
            "op".to_string(),
            "read".into(),
            "op://V/Migadu/credential".into()
        ]
    );
}

#[test]
fn environment_wins_over_the_stored_credential() {
    let dir = tmp();
    let h = api_ok();
    run_cli_with(
        &["login", "--no-keychain", "--email", "a@x.org", "--with-key"],
        &cfg_env(&dir, &[]),
        &h,
        &MemExec::new(),
        "stored-key",
        &[],
    );
    let x = FakeExec::new();
    let who = |e: &[(&str, &str)]| {
        run_cli_with(&["whoami"], &cfg_env(&dir, e), &h, &x, "", &[]).json()["credential_source"]
            .clone()
    };
    assert_eq!(who(&[]), "config file");
    assert_eq!(
        who(&[("MIGADU_API_KEY_REF", "pass:x")]),
        "env MIGADU_API_KEY_REF"
    );
    assert_eq!(
        who(&[("MIGADU_API_KEY_REF", "pass:x"), ("MIGADU_API_KEY", "k")]),
        "env MIGADU_API_KEY"
    );
    // Another account in the environment must not borrow the stored key.
    let r = run_cli_with(
        &["whoami"],
        &cfg_env(&dir, &[("MIGADU_EMAIL", "b@y.org")]),
        &h,
        &x,
        "",
        &[],
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("migadu login"));
}

#[test]
fn stored_default_domain_is_used_and_the_environment_overrides_it() {
    let dir = tmp();
    let h = api_ok();
    run_cli_with(
        &[
            "login",
            "--no-keychain",
            "--email",
            "a@x.org",
            "--with-key",
            "-d",
            "stored.org",
        ],
        &cfg_env(&dir, &[]),
        &h,
        &MemExec::new(),
        "k",
        &[],
    );
    let h2 = api_ok();
    run_cli_with(
        &["mailboxes", "list"],
        &cfg_env(&dir, &[]),
        &h2,
        &FakeExec::new(),
        "",
        &[],
    );
    run_cli_with(
        &["mailboxes", "list"],
        &cfg_env(&dir, &[("MIGADU_DOMAIN", "env.org")]),
        &h2,
        &FakeExec::new(),
        "",
        &[],
    );
    assert_eq!(
        h2.urls(),
        [
            "https://api.migadu.com/v1/domains/stored.org/mailboxes",
            "https://api.migadu.com/v1/domains/env.org/mailboxes"
        ]
    );
}

#[test]
fn missing_credentials_point_to_login() {
    let dir = tmp();
    let r = run_cli_with(
        &["domains", "list"],
        &cfg_env(&dir, &[("MIGADU_EMAIL", "a@x.org")]),
        &api_ok(),
        &FakeExec::new(),
        "",
        &[],
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr().contains("migadu login"));
    let l = run_cli_with(
        &["logout"],
        &cfg_env(&dir, &[]),
        &api_ok(),
        &FakeExec::new(),
        "",
        &[],
    );
    assert_eq!(l.code, 0);
    assert_eq!(l.json()["logged_out"], false);
}

#[test]
fn config_directory_per_platform() {
    use std::path::PathBuf;
    let d = |p: &[(&str, &str)], os| config_dir(&env(p), os);
    // Expected values are built with `join`, so the test holds on Windows separators too.
    let p = |base: &str, rest: &[&str]| rest.iter().fold(PathBuf::from(base), |a, r| a.join(r));
    assert_eq!(
        d(&[("MIGADU_CONFIG_DIR", "/t")], "linux"),
        Some(PathBuf::from("/t"))
    );
    assert_eq!(
        d(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")], "linux"),
        Some(p("/x", &["migadu"]))
    );
    assert_eq!(
        d(&[("HOME", "/h")], "linux"),
        Some(p("/h", &[".config", "migadu"]))
    );
    assert_eq!(
        d(&[("HOME", "/h")], "macos"),
        Some(p("/h", &["Library/Application Support", "migadu"]))
    );
    assert_eq!(
        d(&[("APPDATA", "C:\\A")], "windows"),
        Some(p("C:\\A", &["migadu"]))
    );
    assert_eq!(d(&[], "linux"), None);
}
