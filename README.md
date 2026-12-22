<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/assets/banner-light.svg">
    <img alt="migadu-cli: the maintained command line for Migadu email hosting" src=".github/assets/banner-light.svg" width="100%">
  </picture>
</p>

# migadu-cli

The maintained command line for [Migadu](https://www.migadu.com) email hosting: new project, new mailboxes, done in the terminal on Windows, macOS and Linux, with your API key pulled from your password manager and never stored in a file.

[![CI](https://github.com/ifthenelse/migadu-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/ifthenelse/migadu-cli/actions/workflows/ci.yml)
[![Security](https://github.com/ifthenelse/migadu-cli/actions/workflows/security.yml/badge.svg)](https://github.com/ifthenelse/migadu-cli/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/ifthenelse/migadu-cli)](https://github.com/ifthenelse/migadu-cli/releases/latest)
[![License](https://img.shields.io/github/license/ifthenelse/migadu-cli)](LICENSE)

[Install](#install) · [Quickstart](#quickstart) · [Usage](#usage) · [Password managers](#password-managers) · [Configuration](#configuration) · [Contributing](#contributing)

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

### Package managers

| System | Command |
| --- | --- |
| macOS, Linux (Homebrew) | `brew install ifthenelse/tap/migadu-cli` |
| Windows (Scoop) | `scoop bucket add ifthenelse https://github.com/ifthenelse/scoop-bucket` then `scoop install migadu-cli` |

Both install the prebuilt binary from the release below (the macOS one is signed and notarized). The formula lives in
[ifthenelse/homebrew-tap](https://github.com/ifthenelse/homebrew-tap), the manifest in
[ifthenelse/scoop-bucket](https://github.com/ifthenelse/scoop-bucket).

### Download a release

Pick the archive for your system from the [latest release](https://github.com/ifthenelse/migadu-cli/releases/latest).
Each one holds the `migadu` binary, `LICENSE` and `README.md`.

| System | Archive |
| --- | --- |
| macOS, Apple silicon | `migadu-<version>-darwin-arm64.tar.gz` |
| macOS, Intel | `migadu-<version>-darwin-x64.tar.gz` |
| Linux, x86-64 | `migadu-<version>-linux-x64.tar.gz` |
| Linux, Arm64 | `migadu-<version>-linux-arm64.tar.gz` |
| Windows, x86-64 | `migadu-<version>-windows-x64.zip` |

macOS and Linux (replace the version and the system name from the table):

```sh
VERSION=v0.7.1
SYSTEM=darwin-arm64
curl -fLO "https://github.com/ifthenelse/migadu-cli/releases/download/$VERSION/migadu-$VERSION-$SYSTEM.tar.gz"
curl -fLO "https://github.com/ifthenelse/migadu-cli/releases/download/$VERSION/SHA256SUMS"
shasum -a 256 -c SHA256SUMS --ignore-missing   # on Linux: sha256sum -c SHA256SUMS --ignore-missing
tar -xzf "migadu-$VERSION-$SYSTEM.tar.gz"
sudo install "migadu-$VERSION-$SYSTEM/migadu" /usr/local/bin/migadu
migadu --help
```

From v0.7.0 the macOS binaries are signed with a Developer ID certificate and notarized by Apple. For older releases, if
macOS blocks the unsigned binary, clear the flag with `xattr -d com.apple.quarantine /usr/local/bin/migadu`.

Windows (PowerShell): download the `.zip`, check it with `Get-FileHash <file> -Algorithm SHA256` against `SHA256SUMS`,
extract it, and put the folder with `migadu.exe` on your `PATH`.

To build it yourself, with [Rust](https://rustup.rs) 1.85 or newer: `git clone https://github.com/ifthenelse/migadu-cli && cd migadu-cli && cargo build --release` (the binary is `target/release/migadu`). It is not published on crates.io.

## Quickstart

You need a [Migadu API key](https://admin.migadu.com/account/api/keys) (the API is not available on the Micro plan).

```sh
migadu login          # asks for your email and API key (hidden), checks them, saves them
migadu auth status    # confirms they work
migadu domains list
```

You should see the JSON list of domains on your account. No environment variables are needed: `login` stores the key in
the OS keychain (macOS, Linux with `secret-tool`) or, when there is none, in an owner-only config file. See
[Login and stored credentials](#login-and-stored-credentials). Environment variables still work and take precedence.

## Usage

```sh
# Plan and usage information
migadu tier

# Mailboxes (typed values use :=, plain strings use =)
migadu mailboxes list -d example.org
migadu mailboxes create -d example.org -f local_part=alice -f name=Alice -f password=<secret> -f may_send:=true
migadu mailboxes delete alice -d example.org --yes

# Onboard a domain
migadu domains create -f name=example.org
migadu domains records example.org
migadu domains diagnostics example.org
migadu domains activate example.org

# Catchall recipients (admin panel; run `migadu web-login` once first)
migadu catchall get example.org
migadu catchall set example.org -f destinations=alice@example.org,bob@example.org

# Spam filtering (admin panel). aggressiveness: 3 permissive, 2 suspicious, 0 moderate, -2 aggressive, -3 paranoid
migadu spam get example.org
migadu spam set example.org -f aggressiveness=-2 -f subject_rewriting:=true -f sender_denylist=spam@bad.example

# Bcc captures (admin panel)
migadu bcc create -d example.org -f address=audit -f destination=archive -f direction=incoming
migadu bcc list -d example.org
migadu bcc delete audit -d example.org --yes

# Anything else
migadu api GET /domains/example.org/rewrites -o table
```

Run `migadu help` for every command, the options and examples. Bodies can also come from `--json '{...}'`, `--json @file.json` or `--json -` (stdin).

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
