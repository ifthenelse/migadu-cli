<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/assets/banner-light.svg">
    <img alt="migadu-cli: the maintained command line for Migadu email hosting" src=".github/assets/banner-light.svg" width="100%">
  </picture>
</p>

# migadu-cli

The maintained command line for [Migadu](https://www.migadu.com) email hosting: new project, new mailboxes, done in the terminal on Windows, macOS and Linux, with your API key kept in your OS keychain or password manager.

[![CI](https://github.com/ifthenelse/migadu-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/ifthenelse/migadu-cli/actions/workflows/ci.yml)
[![Security](https://github.com/ifthenelse/migadu-cli/actions/workflows/security.yml/badge.svg)](https://github.com/ifthenelse/migadu-cli/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/ifthenelse/migadu-cli)](https://github.com/ifthenelse/migadu-cli/releases/latest)
[![License](https://img.shields.io/github/license/ifthenelse/migadu-cli)](LICENSE)

[Install](#install) · [Usage examples](#usage-examples) · [Password managers](#password-managers) · [Configuration](#configuration) · [Contributing](#contributing)

Migadu's admin panel is great for one mailbox and slow for forty. `migadu` wraps the Migadu REST API so domains, mailboxes, aliases, identities, forwardings and rewrites are scriptable, and the API key never has to sit in a dotfile. It ships as one small native binary (about 1.4 MB, written in Rust) and is not an official Migadu product.

<p align="center">
  <img src=".github/assets/demo.gif" alt="Terminal recording: migadu reports missing credentials, rejects an unsupported password-manager reference, refuses to delete without --yes, and shows Migadu's 401 for a fake key" width="900">
</p>

## Features

- **Whole API surface** — domains (records, diagnostics, usage, activate), mailboxes, aliases, rewrites, identities and forwardings, plus `migadu api <METHOD> <path>` for any other endpoint.
- **Password-manager credentials** — 1Password, Bitwarden, `pass`, KeePassXC, macOS Keychain and Linux Secret Service, read by calling each tool's CLI without a shell.
- **Safe by default** — deletes need `--yes`, and the CLI confirms a delete that Migadu reports as HTTP 500 but actually performed.
- **Tier report** — `migadu tier` shows your plan, renewal date and plan limits (read from the admin panel with a session cookie) plus per-domain API usage.
- **One native binary** — no runtime to install; built and tested on Linux, macOS and Windows in CI, with two direct dependencies (an HTTPS client and a JSON library).

## Install

`migadu` is one native binary with nothing else to install. Under each system, the methods are listed from the most
common to the least common.

[macOS](#macos) · [Linux](#linux) · [Windows](#windows)

### macOS

**1. Homebrew** (Apple silicon and Intel)

```sh
brew install ifthenelse/tap/migadu-cli
```

**2. Download the release** (signed and notarized by Apple from v0.7.0)

```sh
VERSION=$(curl -fsSL -o /dev/null -w '%{url_effective}' https://github.com/ifthenelse/migadu-cli/releases/latest)
VERSION=${VERSION##*/}
SYSTEM=darwin-arm64   # Intel Macs: darwin-x64
curl -fLO "https://github.com/ifthenelse/migadu-cli/releases/download/$VERSION/migadu-$VERSION-$SYSTEM.tar.gz"
curl -fLO "https://github.com/ifthenelse/migadu-cli/releases/download/$VERSION/SHA256SUMS"
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf "migadu-$VERSION-$SYSTEM.tar.gz"
sudo install "migadu-$VERSION-$SYSTEM/migadu" /usr/local/bin/migadu
```

**3. [Build from source](#build-from-source)**

### Linux

**1. Homebrew** (x86-64 and Arm64)

```sh
brew install ifthenelse/tap/migadu-cli
```

**2. Download the release**

```sh
VERSION=$(curl -fsSL -o /dev/null -w '%{url_effective}' https://github.com/ifthenelse/migadu-cli/releases/latest)
VERSION=${VERSION##*/}
SYSTEM=linux-x64   # Arm64: linux-arm64
curl -fLO "https://github.com/ifthenelse/migadu-cli/releases/download/$VERSION/migadu-$VERSION-$SYSTEM.tar.gz"
curl -fLO "https://github.com/ifthenelse/migadu-cli/releases/download/$VERSION/SHA256SUMS"
sha256sum -c SHA256SUMS --ignore-missing
tar -xzf "migadu-$VERSION-$SYSTEM.tar.gz"
sudo install "migadu-$VERSION-$SYSTEM/migadu" /usr/local/bin/migadu
```

**3. [Build from source](#build-from-source)**

### Windows

**1. Scoop** (x86-64)

```powershell
scoop bucket add ifthenelse https://github.com/ifthenelse/scoop-bucket
scoop install migadu-cli
```

**2. Download the release** (PowerShell)

```powershell
$v = (Invoke-RestMethod https://api.github.com/repos/ifthenelse/migadu-cli/releases/latest).tag_name
$name = "migadu-$v-windows-x64"
$base = "https://github.com/ifthenelse/migadu-cli/releases/download/$v"
Invoke-WebRequest "$base/$name.zip" -OutFile "$name.zip"
Invoke-WebRequest "$base/SHA256SUMS" -OutFile SHA256SUMS
$want = ((Select-String SHA256SUMS -SimpleMatch "$name.zip").Line -split '\s+')[0]
if ((Get-FileHash "$name.zip").Hash -ne $want) { throw "checksum mismatch" }
Expand-Archive "$name.zip" -DestinationPath "$env:LOCALAPPDATA\Programs"
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
[Environment]::SetEnvironmentVariable('Path', "$path;$env:LOCALAPPDATA\Programs\$name", 'User')
```

Open a new terminal afterwards so the updated `Path` applies.

**3. [Build from source](#build-from-source)**

### Build from source

You need [Git](https://git-scm.com) and [Rust](https://rustup.rs) 1.85 or newer.

```sh
git clone https://github.com/ifthenelse/migadu-cli
cd migadu-cli
cargo build --release
```

The binary is `target/release/migadu` (`migadu.exe` on Windows). It is not published on crates.io.

### Check the installation

```sh
migadu --version
```

All archives and their checksums are on the [latest release](https://github.com/ifthenelse/migadu-cli/releases/latest).
This page describes the `main` branch: `migadu help` and `migadu auth status` need version 0.9.0 or newer, and a package
manager or release can still be older. On an older version use `migadu --help` and `migadu whoami`.

## Usage examples

### First run

You need a [Migadu API key](https://admin.migadu.com/account/api/keys) (the API is not available on the Micro plan).

```sh
migadu login          # asks for your email and API key (hidden), checks them, saves them
migadu auth status    # confirms they work
migadu domains list
```

You should see the JSON list of domains on your account. No environment variables are needed: `login` stores the key in
the OS keychain (macOS, Linux with `secret-tool`) or, when there is none, in an owner-only config file. See
[Login and stored credentials](#login-and-stored-credentials). Environment variables still work and take precedence.

### Everyday tasks

Values use `=` for text and `:=` for numbers, booleans and arrays. Add `-o table` to any list for a table.

```sh
# Mailboxes
migadu mailboxes list -d example.org -o table
migadu mailboxes create -d example.org -f local_part=alice -f name=Alice -f password='<secret>' -f may_send:=true
migadu mailboxes delete alice -d example.org --yes

# Aliases and forwardings
migadu aliases create -d example.org -f local_part=info -f destinations=alice@example.org
migadu forwardings create alice -d example.org -f address=alice@example.net

# Onboard a domain
migadu domains create -f name=example.org
migadu domains records example.org
migadu domains diagnostics example.org
migadu domains activate example.org

# Plan and usage information
migadu tier

# Admin panel commands (run `migadu web-login` once first)
migadu catchall get example.org
migadu catchall set example.org -f destinations=alice@example.org,bob@example.org
migadu spam set example.org -f aggressiveness=-2 -f subject_rewriting:=true -f sender_denylist=spam@bad.example
migadu bcc create -d example.org -f address=audit -f destination=archive -f direction=incoming
migadu bcc list -d example.org
migadu bcc delete audit -d example.org --yes

# Anything else
migadu api GET /domains/example.org/rewrites -o table
```

`spam` aggressiveness is `3` permissive, `2` suspicious, `0` moderate, `-2` aggressive, `-3` paranoid. Run
`migadu help` for every command and option. Bodies can also come from `--json '{...}'`, `--json @file.json` or
`--json -` (stdin).

## Scripts and agents

Run `migadu auth status` first. Results are JSON on stdout, errors and progress go to stderr, and the exit code is `0` on
success, `1` when a command fails and `2` for unparseable options or no command. Deletes never prompt: without `--yes`
they refuse and change nothing.

```json
{
  "authenticated": true,
  "api": { "email": "admin@example.org", "credential_source": "OS keychain", "ok": true },
  "web_session": { "ok": false, "error": "not signed in (only panel commands need it): run `migadu web-login`" },
  "domain": "example.org"
}
```

## Login and stored credentials

| Command | What it does |
| --- | --- |
| `migadu login` | Prompts for email and API key (hidden), verifies them with `GET /domains`, then stores them. Nothing is saved if Migadu rejects them. |
| `migadu login --email me@example.org --with-key < keyfile` | Non-interactive: the key is read from stdin, never from an argument. |
| `migadu login --ref 'op://Private/Migadu/credential'` | Stores a password-manager reference instead of the key (`op://`, `bw:`, `pass:`, `keepassxc:`, `keychain:`). |
| `migadu login -d example.org` | Also stores a default domain (`MIGADU_DOMAIN` and `-d` override it). |
| `migadu auth status` | Checks the API key and the panel session against Migadu. Exit code 1 if the API key does not work. Never prints either secret. |
| `migadu whoami` | Shows the email and where the credential comes from, without contacting Migadu. Never the key. |
| `migadu logout` | Deletes the stored credential and config file. |

Where the key is kept: the macOS Keychain (`security`) or the Linux Secret Service (`secret-tool`); the secret is passed on
the command's standard input, never in its arguments. If neither exists (or `--no-keychain`), it goes in `config.json`
with owner-only permissions (0600, directory 0700). On Windows there is no keychain integration: the file is used and its
access list is restricted to your user on a best-effort basis (`icacls`); `login` tells you if that failed. Prefer
`--ref` there. Without a terminal the prompt cannot hide input, so it warns; use `--with-key`.

Config directory: `$XDG_CONFIG_HOME/migadu` or `~/.config/migadu` (Linux), `~/Library/Application Support/migadu` (macOS),
`%APPDATA%\migadu` (Windows); `MIGADU_CONFIG_DIR` overrides it.

Order of precedence: `MIGADU_API_KEY`, `MIGADU_API_KEY_REF`, then the stored credential. A stored credential is used only
for its own email (a different `MIGADU_EMAIL` ignores it).

## Password managers

Set `MIGADU_API_KEY_REF` (or `migadu login --ref`) instead of `MIGADU_API_KEY`:

| Manager | Reference | Runs |
| --- | --- | --- |
| 1Password | `op://Private/Migadu/credential` | `op read` |
| Bitwarden | `bw:<item name or id>` | `bw get password` |
| pass | `pass:mail/migadu` | `pass show` |
| KeePassXC | `keepassxc:/path/vault.kdbx#Migadu` | `keepassxc-cli show -s -a Password` |
| macOS Keychain | `keychain:<service>` | `security find-generic-password -s <service> -w` |
| Linux Secret Service | `keychain:<service>` | `secret-tool lookup service <service>` |

Windows Credential Manager has no built-in read CLI, so on Windows use 1Password, Bitwarden or KeePassXC.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `MIGADU_EMAIL` | stored by `migadu login` | Admin email that owns the API key |
| `MIGADU_API_KEY` | none | API key in plain form |
| `MIGADU_API_KEY_REF` | none | Password-manager reference, used when `MIGADU_API_KEY` is unset; both win over the stored credential |
| `MIGADU_DOMAIN` | none | Default domain, same as `-d` |
| `MIGADU_WEB_COOKIE` | none | `Cookie` header copied from a signed-in admin.migadu.com tab; enables the plan lookup and the panel-based commands (`tier`, `catchall`, `spam`, `bcc`). Wins over everything below |
| `MIGADU_WEB_COOKIE_REF` | none | Same, read from a password manager (references as above) |
| `MIGADU_CONFIG_DIR` | `$XDG_CONFIG_HOME/migadu` or `~/.config/migadu` (Linux), `~/Library/Application Support/migadu` (macOS), `%APPDATA%\migadu` (Windows) | Where `migadu login` keeps `config.json` and `migadu web-login` keeps the stored cookie (`web-cookie`, mode 0600) and its browser profile (`web-profile/`) |

### Panel sign-in without copying cookies

```sh
migadu web-login    # opens a browser window on admin.migadu.com; sign in there
migadu tier         # panel commands now use the stored session
migadu web-logout   # delete the stored session and the browser profile
```

`web-login` uses your system default browser when it is Chrome, Chromium, Edge, Brave, Firefox or Safari (override with `--browser chrome|firefox|safari|auto`); otherwise it tries the other installed ones in that order. It starts the browser with its own profile (`web-profile`, `web-profile-firefox`; never your everyday one) and a loopback-only debugging port, waits until you are signed in, reads only the admin.migadu.com cookies, then closes the browser. Chromium-family browsers use the DevTools protocol, Firefox WebDriver BiDi (Firefox 129 or newer). Safari is driven through `safaridriver`, which uses a clean temporary profile, so you sign in every time. It needs, once: `sudo safaridriver --enable`, then Safari > Settings > Advanced > Show features for web developers, and Develop > Allow Remote Automation. If that is not set up, `web-login` prints these steps and offers the paste prompt. A normal browser session cannot hand its cookies to another program, which is why a separate window is used; you type your password only into that window. Without a supported browser it prints manual steps and takes the pasted cookie at a hidden prompt. Cookie order of precedence: `MIGADU_WEB_COOKIE`, `MIGADU_WEB_COOKIE_REF`, then the stored one. Not verified live yet, see Limitations.

## Limitations

- The REST API has no plan endpoint, so `migadu tier` reads the plan from the admin panel's HTML with a cookie you supply. It is read-only and breaks if Migadu changes the page markup. The plan limits table is a snapshot from 2026-11-24.
- `migadu catchall` drives the admin panel's HTML form with your session cookie. It re-reads the page after saving and fails if the change did not stick. The panel stores recipients as addresses on the same domain (`admin@other.com` becomes `admin@example.org`), and the output says when it did that. The Node.js version of this feature was verified with a live write and restore on a test domain.
- `migadu spam` and `migadu bcc` also drive the panel's forms, with the same live verification on the Node.js version. Domain aliases are mapped in [docs/web-panel.md](docs/web-panel.md) but not implemented.
- `migadu web-login` is covered by offline tests with a fake browser launcher and a fake DevTools server; the Chromium, Firefox and Safari drivers and the default-browser detection have not been run against real browsers and a real Migadu sign-in yet.
- Since the rewrite in Rust (v0.3.0), the panel features are covered by tests against fake panel pages; the live check has not been repeated with the Rust binary. The REST endpoint paths follow Migadu's public API and are covered by mocked tests.

## Development

```sh
cargo test          # offline tests with fake HTTP and password managers
bash scripts/verify # fmt, clippy and tests: the same command CI runs
```

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
