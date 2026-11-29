//! The per-user config written by `migadu login`: email, default domain and where the credential lives
//! (OS keychain, a password-manager reference, or the key itself in an owner-only file).

use crate::api::Result;
use crate::secrets::{first_line, Exec};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

pub const SERVICE: &str = "migadu-cli";

#[derive(Debug, Default, Clone)]
pub struct Stored {
    pub email: String,
    pub domain: Option<String>,
    pub api_key_ref: Option<String>,
    pub api_key: Option<String>,
    /// The key is in the OS keychain under (`SERVICE`, `email`).
    pub keychain: bool,
}

fn var<'a>(env: &'a HashMap<String, String>, k: &str) -> Option<&'a str> {
    env.get(k).map(String::as_str).filter(|s| !s.is_empty())
}

/// `MIGADU_CONFIG_DIR`, else `%APPDATA%\migadu`, `~/Library/Application Support/migadu`,
/// `$XDG_CONFIG_HOME/migadu` or `~/.config/migadu`.
pub fn config_dir(env: &HashMap<String, String>, os: &str) -> Option<PathBuf> {
    if let Some(d) = var(env, "MIGADU_CONFIG_DIR") {
        return Some(d.into());
    }
    let dir = match os {
        "windows" => PathBuf::from(var(env, "APPDATA")?),
        "macos" => PathBuf::from(var(env, "HOME")?).join("Library/Application Support"),
        _ => match var(env, "XDG_CONFIG_HOME") {
            Some(x) => x.into(),
            None => PathBuf::from(var(env, "HOME")?).join(".config"),
        },
    };
    Some(dir.join("migadu"))
}

pub fn config_path(env: &HashMap<String, String>) -> Option<PathBuf> {
    config_dir(env, std::env::consts::OS).map(|d| d.join("config.json"))
}

/// `Ok(None)` when nothing is stored.
pub fn read(env: &HashMap<String, String>) -> Result<Option<Stored>> {
    let Some(path) = config_path(env) else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not valid JSON: {e}", path.display()))?;
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    Ok(Some(Stored {
        email: s("email").ok_or_else(|| format!("{} has no email", path.display()))?,
        domain: s("domain"),
        api_key_ref: s("api_key_ref"),
        api_key: s("api_key"),
        keychain: v.get("keychain").and_then(Value::as_bool).unwrap_or(false),
    }))
}

/// Writes the file readable by the owner only (0600 in a 0700 directory on Unix).
pub fn write(path: &std::path::Path, st: &Stored) -> Result<()> {
    use std::io::Write;
    let err = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        b.create(dir).map_err(err)?;
    }
    let mut v = json!({ "email": st.email });
    for (k, val) in [
        ("domain", &st.domain),
        ("api_key_ref", &st.api_key_ref),
        ("api_key", &st.api_key),
    ] {
        if let Some(x) = val {
            v[k] = json!(x);
        }
    }
    if st.keychain {
        v["keychain"] = json!(true);
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(path).map_err(err)?;
    // The mode above only applies to a new file; tighten one that already existed before writing the secret.
    #[cfg(unix)]
    f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))
        .map_err(err)?;
    f.write_all(
        serde_json::to_string_pretty(&v)
            .unwrap_or_default()
            .as_bytes(),
    )
    .map_err(err)
}

pub fn keychain_available(os: &str) -> bool {
    matches!(os, "macos" | "linux")
}

fn unsupported() -> String {
    "no OS keychain on this platform".into()
}

fn strs(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// The secret goes over stdin (`security -i`, `secret-tool store`), never argv.
pub fn keychain_set(exec: &dyn Exec, os: &str, email: &str, key: &str) -> Result<()> {
    match os {
        "macos" => {
            let bad = |s: &str| s.chars().any(|c| c.is_control() || c == '"' || c == '\\');
            if bad(email) || bad(key) {
                return Err("value has characters the keychain command cannot quote".into());
            }
            let cmd = format!("add-generic-password -U -s {SERVICE} -a \"{email}\" -w \"{key}\"\n");
            exec.exec_with_input("security", &strs(&["-i"]), &cmd)
                .map(drop)
        }
        "linux" => exec
            .exec_with_input(
                "secret-tool",
                &strs(&[
                    "store",
                    "--label=migadu-cli",
                    "service",
                    SERVICE,
                    "account",
                    email,
                ]),
                key,
            )
            .map(drop),
        _ => Err(unsupported()),
    }
}

pub fn keychain_get(exec: &dyn Exec, os: &str, email: &str) -> Result<String> {
    let out = match os {
        "macos" => exec.exec(
            "security",
            &strs(&["find-generic-password", "-s", SERVICE, "-a", email, "-w"]),
        )?,
        "linux" => exec.exec(
            "secret-tool",
            &strs(&["lookup", "service", SERVICE, "account", email]),
        )?,
        _ => return Err(unsupported()),
    };
    Ok(first_line(&out))
}

pub fn keychain_delete(exec: &dyn Exec, os: &str, email: &str) -> Result<()> {
    match os {
        "macos" => exec
            .exec(
                "security",
                &strs(&["delete-generic-password", "-s", SERVICE, "-a", email]),
            )
            .map(drop),
        "linux" => exec
            .exec(
                "secret-tool",
                &strs(&["clear", "service", SERVICE, "account", email]),
            )
            .map(drop),
        _ => Err(unsupported()),
    }
}
