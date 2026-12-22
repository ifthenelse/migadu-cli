# Architecture

One canonical location for the current architecture. Business intent is in [`intent.md`](../intent.md); decisions are
in [`adr/`](adr/); behaviour is in the [functional specification](specifications/functional-spec.md).

## System context
`migadu` is a command-line program run by one person on their own machine (or in CI). It talks to two [Migadu](https://www.migadu.com)
endpoints and, optionally, to a local password-manager program:

```
                     ┌────────────────────────────┐
  user / script ───► │  migadu (native, Rust)     │
                     │  main.rs → cli::run        │
                     └─────┬──────────┬───────────┘
                           │          │ spawn, no shell
        HTTPS Basic auth   │          └──► op · bw · pass · keepassxc-cli · security · secret-tool
        email:apikey       ▼
   api.migadu.com/v1  (REST)          HTTPS + session cookie
                                      ▼
                           admin.migadu.com (server-rendered HTML panel)
```

Neighbouring systems: Migadu's REST API (official, early beta), Migadu's admin panel (no API; the CLI replays the
same HTML forms a browser would submit), and the user's password manager CLI.

## Components and boundaries
| File | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point. Collects arguments and environment, wires real HTTP, process spawning and the terminal into `cli::run`, exits with its code. |
| `src/cli.rs` | Argument parsing, resource table, command dispatch, output (JSON or table), help text. The only place that prints. |
| `src/api.rs` | `Client`: Basic-auth REST client. Normalises errors to `METHOD path -> HTTP status: message`. Treats a `DELETE` that returns HTTP 500 followed by a 404 on re-read as success. |
| `src/secrets.rs` | `resolve_secret` maps a reference (`op://…`, `bw:`, `pass:`, `keepassxc:`, `keychain:`) to a vendor CLI call, started without a shell. `load_credentials` reads the environment. |
| `src/weblogin.rs` | `web-login` and `web-logout`: finds a Chromium-family browser, detects the system default browser, starts Chromium-family or Firefox with a dedicated profile and a loopback debugging port (DevTools or WebDriver BiDi over a minimal std-only WebSocket client) or Safari through `safaridriver` (WebDriver classic over loopback HTTP), reads cookies, filters them to `admin.migadu.com`, stores the result (0600) in the config dir. Browsers and default-browser detection sit behind the `Launcher` and `Session` traits so tests need none. |
| `src/web.rs` | Admin-panel client: plan, catchall, spam settings and Bcc captures, through the session cookie. Verifies each write by re-reading the page. |
| `src/html.rs` | Small HTML scanner and form reader. Returns what a browser would submit for a form, so a write can resend untouched fields. Strips HTML comments first. |
| `src/http.rs` | The `Http` trait (the one seam to the network) and its real implementation on `ureq` with rustls: 30 s timeout, redirects not followed. |
| `tests/` | Offline tests with a scripted `Http`, a fake password manager and fake panel pages. |

Dependency direction: `main → cli → {api, secrets, web}`, `web → html`, and everything that talks to the network goes
through `http::Http`. The only third-party crates are `ureq` (HTTPS) and `serde_json`. Everything with a side effect
(`Http`, `Exec`, the output sinks, standard input, the environment) is passed into `cli::run`, which is what makes the
CLI testable without network or processes.

## Data flows and integration contracts
1. **REST command** (`migadu mailboxes list -d example.org`): resolve credentials, build `GET /domains/example.org/mailboxes`,
   send with `Authorization: Basic base64(email:apikey)`, print the JSON (or a table).
2. **Credential lookup:** `MIGADU_API_KEY` wins. Otherwise `MIGADU_API_KEY_REF` is resolved by spawning the vendor CLI;
   the first line of stdout is the secret. Otherwise the credential saved by `migadu login` (`store.rs`, `login.rs`):
   a reference, the OS keychain (`security`/`secret-tool`, secret on stdin) or `config.json` with mode 0600. Only `login`
   writes to disk; `prompt.rs` is the terminal prompt (hidden via `stty`, or the console mode on Windows) wired in by `main`.
3. **Panel read or write** (`catchall`, `spam`, `bcc`, `tier`): the cookie comes from `MIGADU_WEB_COOKIE`, else `MIGADU_WEB_COOKIE_REF`, else the file `migadu web-login` stored (`weblogin.rs`).
   The CLI fetches the HTML page, reads the form with its CSRF token, changes only the requested fields, POSTs it
   (using `_method=put` or `delete` as the panel does), then re-reads the page and fails loudly if the change did not apply.
4. **Raw call** (`migadu api GET /domains`): any method and path on the REST API, for endpoints the CLI does not wrap.
5. **Status check** (`migadu auth status`, `login.rs`): resolves both credentials, calls `GET /domains` and reads the panel plan page, and reports which work and where each came from, never the secrets.

Contracts: the REST API is Migadu's own (`https://api.migadu.com/v1`). The panel contract is observed, not published;
the mapped forms are in [`web-panel.md`](web-panel.md).

## Trust boundaries
The API key and the session cookie are the sensitive values. They live in the environment or a password manager, are
sent only to Migadu over HTTPS, and are never printed or logged. The panel client is the fragile edge: it depends on
markup Migadu can change. See the [threat model](security/threat-model.md).

## Quality attributes
- **Portability:** one native binary per target (macOS, Linux and Windows; Intel/AMD and Arm); rustls instead of OpenSSL, so nothing needs installing; built and tested on Ubuntu, macOS and Windows.
- **Safety:** deletes need `--yes`; panel writes are verified; unknown spam keys are rejected.
- **Size:** about 1,500 lines of Rust and a 1.4 MB release binary, so the whole program can be read in an afternoon.
