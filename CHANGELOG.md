# Changelog

User-visible and operationally material changes. Release notes with every commit are generated on each
[GitHub release](https://github.com/ifthenelse/migadu-cli/releases). Format: [Keep a Changelog](https://keepachangelog.com),
[SemVer](https://semver.org).

## [Unreleased]

## [0.9.5] - 2026-12-28
### Changed
- CI: pushes to `main` verify on Linux only, superseded pull request runs are cancelled, CodeQL skips pull requests without Rust changes, every job has a timeout, and Dependabot groups its updates.
- Shorter output from `scripts/verify`; CI guidance for agents moved out of `AGENTS.md` into `docs/agents/ci-efficiency.md`.

## [0.9.4] - 2026-12-22
### Fixed
- Homebrew install and upgrade failed with `TypeError: Pathname.new requires a String`.

## [0.9.3] - 2026-12-22
### Fixed
- Release workflow: Homebrew and Scoop are updated through a pull request (their `main` rejects direct pushes), and re-running the workflow for an existing release updates them too.

## [0.9.2] - 2026-12-22
### Fixed
- `migadu domains activate` sends `GET`, as the Migadu API expects; it returned HTTP 404 before.

### Changed
- README GIF: a recording of a real domain set-up (activation, mailboxes, aliases), with the domain shown as `example.org`.

## [0.9.1] - 2026-12-22
### Changed
- README: installation steps per operating system, most common method first, followed by usage examples; the download commands pick the latest release. The site follows the same order.
- Documents link to Migadu where they first name it.
- Project site: a dark, dot-matrix Alpine landscape with stars replaces the ASCII-token background.

## [0.9.0] - 2026-12-22
### Added
- `migadu auth status` checks the API key and the panel session without printing either; exit code 1 if the API key does not work.
- `migadu help` (same as `--help`).

### Changed
- The help text shows the name and version, is grouped into sections, and ends with examples.
- Unknown commands and missing actions are reported before any credential is needed, and list what is accepted. Option errors point to `migadu help`.

## [0.8.0] - 2026-12-21
### Added
- The release workflow now updates the Homebrew formula and the Scoop manifest after each published release (`scripts/package-manifests`). Needs the `PACKAGERS_TOKEN` secret (see `docs/deployment.md`).

## [0.7.2] - 2026-12-05
### Added
- Install with Homebrew (`brew install ifthenelse/tap/migadu-cli`) or Scoop (`ifthenelse/scoop-bucket`); README, site and `docs/deployment.md` describe both.

## [0.7.1] - 2026-12-05
### Changed
- `docs/deployment.md` spells out what each of the six macOS signing secrets must contain and where to get it.

## [0.7.0] - 2026-12-05
### Added
- The release workflow signs the macOS binaries with a Developer ID Application certificate (hardened runtime, secure timestamp) and notarizes them with `notarytool`; a missing secret or failed notarization fails the build. Needs six repository secrets (see `docs/deployment.md`).

### Changed
- `publish = false` in `Cargo.toml`: the project is distributed only as compiled binaries, not on crates.io. README and site show a clone-and-build line instead of `cargo install`.

## [0.6.4] - 2026-12-03
### Changed
- Releases no longer attach the `.crate` source package; they ship the five executables and `SHA256SUMS`.

## [0.6.3] - 2026-12-01
### Changed
- README: the install example uses the current release (v0.6.1) instead of v0.3.0, and `MIGADU_CONFIG_DIR` is one row with every per-OS default.

## [0.6.2] - 2026-11-30
### Added
- Bug-report issue template (version, operating system, browser for `web-login`), with a link to private vulnerability reporting.

## [0.6.1] - 2026-11-29
### Changed
- Project site: quickstart and FAQ describe `migadu login` and `migadu web-login` (no environment variables), with the current limits.

## [0.6.0] - 2026-11-29
### Added
- `migadu web-login`: opens the system default browser (Chrome, Chromium, Edge, Brave, Firefox or Safari; `--browser chrome|firefox|safari|auto` overrides) with a dedicated profile, lets you sign in to admin.migadu.com there, reads only that site's session cookie, stores it owner-only and closes the browser. Chromium uses a loopback DevTools port, Firefox WebDriver BiDi, Safari `safaridriver` (needs `safaridriver --enable` and Develop > Allow Remote Automation once; clean profile, so you sign in each time). If the default is unsupported or unusable it tries the other installed browsers, then prints manual steps and accepts the cookie at a hidden prompt.
- `migadu web-logout`: deletes the stored cookie and the dedicated profile.
- Panel commands (`tier`, `catchall`, `spam`, `bcc`) use the stored cookie when `MIGADU_WEB_COOKIE` and `MIGADU_WEB_COOKIE_REF` are unset. `MIGADU_CONFIG_DIR` overrides the config directory.

### Changed
- The expired-session error now points to `migadu web-login`.

## [0.5.0] - 2026-11-29
### Added
- `migadu login` saves your email and API key so no environment variables are needed: the key goes to the OS keychain (macOS `security`, Linux `secret-tool`, passed on stdin, never as an argument) or, if there is none, to an owner-only config file. It checks the credentials with `GET /domains` first. Hidden prompt, or `--email` with `--with-key` (key on stdin) for scripts; `--ref` stores a password-manager reference instead; `-d` stores a default domain.
- `migadu logout` removes what login saved; `migadu whoami` shows the email and where the credential comes from, never the key.
- `MIGADU_CONFIG_DIR` overrides the config directory (default `~/.config/migadu`, `~/Library/Application Support/migadu` or `%APPDATA%\migadu`).

### Changed
- Credential order is now `MIGADU_API_KEY`, then `MIGADU_API_KEY_REF`, then the stored credential; environment variables keep working and win. The missing-key error points to `migadu login`.

## [0.4.4] - 2026-11-28
### Changed
- Project site: descriptive title, canonical link, social-sharing tags with a preview image, sitemap, structured data and an FAQ with prerequisites and limits; the release download is shown before the source install.

## [0.4.3] - 2026-11-28
### Added
- Project site: interactive ASCII-art background ([Migadu](https://www.migadu.com) mail tokens, envelopes and an Alpine skyline that react to the pointer; still frame with reduced motion).

## [0.4.2] - 2026-11-28
### Changed
- Releases and the Pages site are published on demand from the Actions tab instead of automatically; the release workflow can create a draft.
- Branching policy documented; release tags are protected.

## [0.4.1] - 2026-11-28
### Changed
- Ignore stray build artifacts and private promotional files; track the shared Codex MCP config.

## [0.4.0] - 2026-11-24
### Added
- `migadu --version` (and `-V`) prints the version.

## [0.3.4] - 2026-11-24
### Added
- Demo GIF in the README, with its recording script in `docs/demo.tape`.

## [0.3.3] - 2026-11-24
### Changed
- New logo and header in light and dark variants for the README and the project site.

## [0.3.2] - 2026-11-24
### Changed
- Documentation refreshed after the Rust rewrite; leftover Node.js files removed.

## [0.3.1] - 2026-11-24
### Added
- Install instructions per operating system with checksum verification.

## [0.3.0] - 2026-11-24
### Changed
- **Breaking:** rewritten in Rust. The Node.js and Bun builds are gone; releases ship native binaries of about 1.4 MB for
  macOS (Arm and Intel), Linux (x64 and Arm) and Windows (x64), plus a source package and `SHA256SUMS`.
  Commands, options, output and exit codes are unchanged.

## [0.2.3] - 2026-11-24
First published release (Node.js; versions before it were never tagged).
### Added
- Domains, mailboxes, aliases, rewrites, identities and forwardings through the Migadu REST API, the `api` pass-through,
  and API-key lookup from 1Password, Bitwarden, pass, KeePassXC and the OS keychain.
- `migadu tier`: plan and limits read from the admin panel with a session cookie.
- `migadu catchall`, `migadu spam` and `migadu bcc`, driven through the admin panel's forms.
- Releases are tagged, built and published automatically when the version changes on `main`.

[Unreleased]: https://github.com/ifthenelse/migadu-cli/compare/v0.7.2...HEAD
[0.7.2]: https://github.com/ifthenelse/migadu-cli/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/ifthenelse/migadu-cli/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/ifthenelse/migadu-cli/compare/v0.6.4...v0.7.0
[0.6.4]: https://github.com/ifthenelse/migadu-cli/compare/v0.6.3...v0.6.4
[0.6.3]: https://github.com/ifthenelse/migadu-cli/compare/v0.6.2...v0.6.3
[0.6.2]: https://github.com/ifthenelse/migadu-cli/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/ifthenelse/migadu-cli/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/ifthenelse/migadu-cli/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/ifthenelse/migadu-cli/compare/v0.4.4...v0.5.0
[0.4.4]: https://github.com/ifthenelse/migadu-cli/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/ifthenelse/migadu-cli/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/ifthenelse/migadu-cli/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/ifthenelse/migadu-cli/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/ifthenelse/migadu-cli/compare/v0.3.4...v0.4.0
[0.3.4]: https://github.com/ifthenelse/migadu-cli/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/ifthenelse/migadu-cli/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/ifthenelse/migadu-cli/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/ifthenelse/migadu-cli/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/ifthenelse/migadu-cli/compare/v0.2.3...v0.3.0
[0.2.3]: https://github.com/ifthenelse/migadu-cli/releases/tag/v0.2.3
