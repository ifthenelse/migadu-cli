//! Password-manager references. A reference is resolved by running the vendor's own CLI
//! (argument array, no shell); the secret is the first line of its output.

use crate::api::Result;
use crate::store;
use std::collections::HashMap;
use std::process::{Command, Stdio};

pub trait Exec {
    fn exec(&self, cmd: &str, args: &[String]) -> Result<String>;
    /// Like `exec`, but feeds `input` on stdin (how a secret reaches a keychain without touching argv).
    fn exec_with_input(&self, cmd: &str, args: &[String], input: &str) -> Result<String>;
}

/// Runs a vendor CLI with stdin and stderr attached, so master-password prompts still work.
pub struct System;

impl System {
    fn run(cmd: &str, args: &[String], input: Option<&str>) -> Result<String> {
        let mut child = Command::new(cmd)
            .args(args)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::inherit()
            })
            .stderr(Stdio::inherit())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    format!("{cmd} not found on PATH")
                } else {
                    e.to_string()
                }
            })?;
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            use std::io::Write;
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(match out.status.code() {
                Some(c) => format!("{cmd} exited with code {c}"),
                None => format!("{cmd} was terminated"),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Exec for System {
    fn exec(&self, cmd: &str, args: &[String]) -> Result<String> {
        System::run(cmd, args, None)
    }
    fn exec_with_input(&self, cmd: &str, args: &[String], input: &str) -> Result<String> {
        System::run(cmd, args, Some(input))
    }
}

pub(crate) fn first_line(s: &str) -> String {
    s.split('\n')
        .next()
        .unwrap_or("")
        .trim_end_matches('\r')
        .to_string()
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Reference syntax -> how to read the secret. `platform` is `std::env::consts::OS`.
pub fn resolve_secret(reference: &str, exec: &dyn Exec, platform: &str) -> Result<String> {
    if reference.starts_with("op://") {
        return Ok(first_line(&exec.exec("op", &args(&["read", reference]))?));
    }
    let (scheme, val) = reference.split_once(':').unwrap_or((reference, ""));
    match scheme {
        "bw" => Ok(first_line(&exec.exec("bw", &args(&["get", "password", val]))?)),
        "pass" => Ok(first_line(&exec.exec("pass", &args(&["show", val]))?)),
        "keepassxc" => {
            let (db, entry) = val.split_once('#').unwrap_or((val, ""));
            if db.is_empty() || entry.is_empty() {
                return Err("keepassxc ref must be keepassxc:<file.kdbx>#<entry>".into());
            }
            Ok(first_line(&exec.exec("keepassxc-cli", &args(&["show", "-s", "-a", "Password", db, entry]))?))
        }
        "keychain" => match platform {
            "macos" | "darwin" => Ok(first_line(&exec.exec("security", &args(&["find-generic-password", "-s", val, "-w"]))?)),
            "linux" => Ok(first_line(&exec.exec("secret-tool", &args(&["lookup", "service", val]))?)),
            _ => Err("keychain: is supported on macOS and Linux only; on Windows use op:, bw: or keepassxc:".into()),
        },
        _ => Err("unknown secret reference scheme (expected op://, bw:, pass:, keepassxc: or keychain:)".into()),
    }
}

pub struct Credentials {
    pub email: String,
    pub api_key: String,
    /// Where the key came from, for `whoami`. Never the key itself.
    pub source: String,
}

fn nonempty<'a>(env: &'a HashMap<String, String>, k: &str) -> Option<&'a str> {
    env.get(k).map(|s| s.as_str()).filter(|s| !s.is_empty())
}

/// Order: env `MIGADU_API_KEY`, env `MIGADU_API_KEY_REF`, then what `migadu login` stored.
pub fn load_credentials(env: &HashMap<String, String>, exec: &dyn Exec) -> Result<Credentials> {
    let os = std::env::consts::OS;
    let env_email = nonempty(env, "MIGADU_EMAIL");
    // A stored credential belongs to its email: ignore it when the environment names another account.
    let stored = store::read(env)
        .ok()
        .flatten()
        .filter(|s| env_email.is_none_or(|e| e == s.email));
    let email = env_email
        .map(String::from)
        .or_else(|| stored.as_ref().map(|s| s.email.clone()))
        .ok_or("MIGADU_EMAIL is not set; run `migadu login` or set MIGADU_EMAIL")?;
    let got = |api_key: String, source: &str| Credentials {
        email: email.clone(),
        api_key,
        source: source.into(),
    };
    if let Some(k) = nonempty(env, "MIGADU_API_KEY") {
        return Ok(got(k.into(), "env MIGADU_API_KEY"));
    }
    if let Some(r) = nonempty(env, "MIGADU_API_KEY_REF") {
        return Ok(got(resolve_secret(r, exec, os)?, "env MIGADU_API_KEY_REF"));
    }
    if let Some(s) = &stored {
        if let Some(r) = &s.api_key_ref {
            let scheme = r.split(':').next().unwrap_or("");
            let source = format!("stored reference ({scheme})");
            return Ok(got(resolve_secret(r, exec, os)?, &source));
        }
        if s.keychain {
            let k = store::keychain_get(exec, os, &s.email).map_err(|e| {
                format!("cannot read the stored key from the OS keychain ({e}); run `migadu login` again")
            })?;
            return Ok(got(k, "OS keychain"));
        }
        if let Some(k) = s.api_key.as_deref().filter(|k| !k.is_empty()) {
            return Ok(got(k.into(), "config file"));
        }
    }
    Err("no API key: run `migadu login`, or set MIGADU_API_KEY or MIGADU_API_KEY_REF (op://…, bw:…, pass:…, keepassxc:…, keychain:…)".into())
}
