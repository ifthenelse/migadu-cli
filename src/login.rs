//! `migadu login`, `logout`, `whoami` and `auth status`: keep the credential in a per-user store instead of the environment.

use crate::api::{Client, Result};
use crate::cli::Io;
use crate::http::Http;
use crate::secrets::{first_line, load_credentials, resolve_secret, Exec};
use crate::store::{self, Stored};
use crate::web::Web;
use crate::weblogin;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub struct Args {
    pub email: Option<String>,
    /// Password-manager reference to store instead of the key.
    pub reference: Option<String>,
    /// Read the key from stdin (for scripts); it is never accepted as an argument.
    pub with_key: bool,
    pub no_keychain: bool,
    pub domain: Option<String>,
}

fn config_file(env: &HashMap<String, String>) -> Result<std::path::PathBuf> {
    store::config_path(env)
        .ok_or_else(|| "cannot locate a config directory; set MIGADU_CONFIG_DIR".into())
}

/// Owner-only on Windows is best effort: drop inherited permissions and grant the current user.
fn restrict_windows(
    env: &HashMap<String, String>,
    exec: &dyn Exec,
    path: &std::path::Path,
    io: &mut Io,
) {
    let user = env.get("USERNAME").cloned().unwrap_or_default();
    let grant = format!("{user}:F");
    let args = ["/inheritance:r", "/grant:r", grant.as_str()].map(String::from);
    let mut a = vec![path.display().to_string()];
    a.extend(args);
    if user.is_empty() || exec.exec("icacls", &a).is_err() {
        (io.err)("warning: could not restrict the config file's permissions on Windows; it holds your API key, so protect it yourself");
    } else {
        (io.err)("note: on Windows the config file's access list was restricted to your user (best effort)");
    }
}

pub fn login(
    a: Args,
    env: &HashMap<String, String>,
    http: &dyn Http,
    exec: &dyn Exec,
    io: &mut Io,
) -> Result<Value> {
    let os = std::env::consts::OS;
    let path = config_file(env)?;
    let email = match a
        .email
        .or_else(|| env.get("MIGADU_EMAIL").filter(|s| !s.is_empty()).cloned())
    {
        Some(e) => e,
        None => (io.ask)("Migadu admin email: ", false)
            .ok_or("no email: pass --email (nothing to prompt on)")?,
    };
    let email = email.trim().to_string();
    if email.is_empty() {
        return Err("email is empty".into());
    }
    let secret = if let Some(r) = &a.reference {
        resolve_secret(r, exec, os)?
    } else if a.with_key {
        (io.stdin)()
    } else {
        (io.ask)("Migadu API key (hidden): ", true)
            .ok_or("no API key: use --with-key and pipe it on stdin")?
    };
    let secret = first_line(&secret).trim().to_string();
    if secret.is_empty() {
        return Err("API key is empty".into());
    }
    Client::new(&email, &secret, http)
        .request("GET", "/domains", None)
        .map_err(|e| format!("Migadu did not accept these credentials, nothing was saved ({e})"))?;

    let prev = store::read(env).ok().flatten();
    let mut st = Stored {
        email: email.clone(),
        domain: a
            .domain
            .or_else(|| prev.as_ref().and_then(|p| p.domain.clone())),
        ..Default::default()
    };
    let location = if let Some(r) = a.reference {
        st.api_key_ref = Some(r);
        "password-manager reference"
    } else {
        let mut kept = false;
        if !a.no_keychain && store::keychain_available(os) {
            // Read back what the keychain holds: `security -i` can exit 0 after a failed command.
            match store::keychain_set(exec, os, &email, &secret)
                .and_then(|_| store::keychain_get(exec, os, &email))
            {
                Ok(back) if back == secret => kept = true,
                Ok(_) => (io.err)(
                    "warning: the OS keychain did not keep the key; storing it in the config file",
                ),
                Err(e) => (io.err)(&format!(
                    "warning: OS keychain unavailable ({e}); storing the key in the config file"
                )),
            }
        }
        if kept {
            st.keychain = true;
            "OS keychain"
        } else {
            st.api_key = Some(secret);
            "config file"
        }
    };
    store::write(&path, &st)?;
    if st.api_key.is_some() && os == "windows" {
        restrict_windows(env, exec, &path, io);
    }
    Ok(json!({ "email": email, "credential": location, "config": path.display().to_string() }))
}

pub fn logout(env: &HashMap<String, String>, exec: &dyn Exec) -> Result<Value> {
    let os = std::env::consts::OS;
    let path = config_file(env)?;
    if let Some(s) = store::read(env).ok().flatten().filter(|s| s.keychain) {
        let _ = store::keychain_delete(exec, os, &s.email);
    }
    let removed = match std::fs::remove_file(&path) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(format!("cannot remove {}: {e}", path.display())),
    };
    Ok(json!({ "logged_out": removed, "note": "environment variables, if set, still apply" }))
}

pub fn whoami(env: &HashMap<String, String>, exec: &dyn Exec) -> Result<Value> {
    let c = load_credentials(env, exec)?;
    let domain = default_domain(env);
    Ok(json!({ "email": c.email, "credential_source": c.source, "domain": domain }))
}

/// The panel session cookie and where it came from: env, env reference, then `web-login`.
pub fn web_cookie(
    env: &HashMap<String, String>,
    exec: &dyn Exec,
) -> Result<Option<(String, &'static str)>> {
    let var = |k: &str| env.get(k).filter(|s| !s.is_empty());
    let found = if let Some(c) = var("MIGADU_WEB_COOKIE") {
        Some((c.clone(), "env MIGADU_WEB_COOKIE"))
    } else if let Some(r) = var("MIGADU_WEB_COOKIE_REF") {
        let c = resolve_secret(r, exec, std::env::consts::OS)?;
        Some((c, "env MIGADU_WEB_COOKIE_REF"))
    } else {
        weblogin::read_stored(env).map(|c| (c, "stored by web-login"))
    };
    Ok(found.filter(|(c, _)| !c.is_empty()))
}

/// `auth status`: check both credentials against Migadu. The flag is whether the API key works.
/// Neither the key nor the cookie is ever part of the report.
pub fn status(env: &HashMap<String, String>, http: &dyn Http, exec: &dyn Exec) -> (Value, bool) {
    let (api, ok) = match load_credentials(env, exec) {
        Ok(c) => {
            let mut api = json!({ "email": c.email, "credential_source": c.source });
            let check = Client::new(&c.email, &c.api_key, http).request("GET", "/domains", None);
            let ok = check.is_ok();
            api["ok"] = json!(ok);
            if let Err(e) = check {
                api["error"] = json!(e);
            }
            (api, ok)
        }
        Err(e) => (json!({ "ok": false, "error": e }), false),
    };
    let web = match web_cookie(env, exec) {
        Ok(Some((cookie, source))) => match Web::new(&cookie, http).plan() {
            Ok(_) => json!({ "ok": true, "source": source }),
            Err(e) => json!({ "ok": false, "source": source, "error": e }),
        },
        Ok(None) => {
            json!({ "ok": false, "error": "not signed in (only panel commands need it): run `migadu web-login`" })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    };
    let domain = default_domain(env);
    let report = json!({ "authenticated": ok, "api": api, "web_session": web, "domain": domain });
    (report, ok)
}

fn default_domain(env: &HashMap<String, String>) -> Option<String> {
    env.get("MIGADU_DOMAIN")
        .filter(|s| !s.is_empty())
        .cloned()
        .or_else(|| store::read(env).ok().flatten().and_then(|s| s.domain))
}
