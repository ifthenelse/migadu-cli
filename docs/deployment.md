# Deployment

migadu-cli is a command-line tool, not a service. "Deploying" means publishing a release that people install, plus
publishing the project site.

## Environments and promotion path
| Environment | Purpose | Promotion from | Approval |
| --- | --- | --- | --- |
| Pull request | CI on the merge result: `verify` on 3 OSes (stable Rust) plus an MSRV build, CodeQL (skipped if no Rust source changed), Gitleaks, Semgrep, dependency review | feature branch | the required checks green (`verify` on 3 OSes, `msrv`, `branch-name`, `codeql`, `secrets`, `pentest`), conversations resolved |
| `main` | Always releasable | pull request | squash or rebase merge (linear history), no direct pushes, applies to admins |
| GitHub Pages | Project site at `https://ifthenelse.github.io/migadu-cli/` | `main`, on demand | the maintainer runs the **Pages** workflow from the Actions tab (`pages.yml`) |
| GitHub Release | Downloadable archives and checksums | `main`, on demand | the maintainer runs the **Release** workflow from the Actions tab (`release.yml`) |

There is no custom domain; the site lives at the GitHub Pages project URL, which is also the repository's homepage link.

## Branching policy
- `main` is the only long-lived branch and is protected: changes arrive by pull request only, the required checks (`verify` on 3 OSes, `msrv`, `branch-name`, `codeql`, `secrets`, `pentest`) must pass on a branch that is up to date with `main`, conversations must be resolved, history stays linear (squash merge is the only merge method), and force pushes and deletions are blocked, for administrators too.
- Work happens on short-lived branches named `<type>/<short-description>` (`feat/`, `fix/`, `docs/`, `ci/`, `chore/`, `refactor/`, `test/`, plus `dependabot/` and `alert-autofix-`, which the tools create). Branches are deleted automatically after merge. GitHub rulesets cannot enforce branch names on a personal repository, so the `branch-name` CI job does.
- Release tags `v*` are protected: they cannot be moved or deleted. Only the Release workflow creates them.

## Release
The version has one source: `version` in `Cargo.toml` (`Cargo.lock` follows it), and it follows [Semantic Versioning 2.0.0](https://semver.org/). Every pull request bumps it:
MAJOR for a backwards-incompatible change to commands, options, output or configuration, MINOR for backwards-compatible
functionality, PATCH for fixes, documentation and CI. While the major version is 0, bump MINOR for breaking changes.

1. Bump `version` in `Cargo.toml` in the pull request that makes the change (run `cargo build` so `Cargo.lock` follows), and merge it into `main`. Merging does not publish anything.
2. When you want to release, open **Actions → Release → Run workflow**, choose `main`, and optionally tick *draft* to review the release on
   GitHub before it goes public. The jobs:
   - **plan:** refuses to run on any branch other than `main`, reads the version, derives the tag `v<version>`, and stops quietly if a release with that tag already exists.
   - **verify:** runs `scripts/verify` (format, clippy, tests).
   - **build:** compiles natively on each operating system, in release mode with `--locked`: `darwin-arm64`, `darwin-x64`
     (cross-built on the Arm runner), `linux-x64`, `linux-arm64` and `windows-x64`. It smoke-tests every binary the runner can
     execute (prints help, never echoes a test secret). On macOS the binary is first signed (hardened runtime, secure timestamp) and notarized with `notarytool`; a missing secret or a failed notarization fails the build, so nothing unsigned is published and archives each with `LICENSE` and `README.md` (`.tar.gz`, or `.zip`
     for Windows).
   - **publish:** adds `SHA256SUMS`, then creates the tag on the commit and the GitHub release with generated notes. This is the only job with write permission.

Versions that were merged but never released simply have no tag. The next release carries their changes.

To publish the site, run **Actions → Pages → Run workflow** on `main`; it deploys the `site/` folder.

Binaries are about 1.4 MB, statically linked against rustls, and need no runtime. Linux binaries link the system C library
and are built on Ubuntu 22.04 for wide compatibility. See [ADR 0006](adr/0006-rewrite-in-rust.md).

## Smoke tests
After a release, on each OS you can reach:
```sh
./migadu-<target> --help                                    # prints usage
MIGADU_EMAIL=a@b.c MIGADU_API_KEY=x ./migadu-<target> api GET /nope   # error: GET /nope -> HTTP 404 (or 401), no key in the output
sha256sum -c SHA256SUMS --ignore-missing                    # on Linux; shasum -a 256 -c on macOS
```
From v0.7.0 the macOS binaries are signed with a Developer ID Application certificate and notarized by Apple (check with `codesign -dv --verbose=2 migadu`; a bare binary cannot be stapled, so Gatekeeper checks notarization online, and `spctl` rejects bare CLI binaries as "not an app"). Older releases and the Windows and Linux binaries are unsigned; use `SHA256SUMS`.

## Rollback
Conditions: a release is broken or leaks something. Steps:
1. Mark the GitHub release as a pre-release or delete it (the tag can stay).
2. Fix forward on `main` with a pull request that bumps the patch version; the workflow releases it. Do not move or reuse a published tag.
3. If a secret may have been exposed, follow the [leaked credential runbook](runbooks/leaked-credential.md).

## Signing secrets (macOS)
`release.yml` reads six repository secrets (Settings → Secrets and variables → Actions). The Developer ID Application certificate and the App Store Connect API key belong to your Apple Developer team, not to an app, so the same values can be reused in every repository of that team. The build stops with an error naming the first empty secret, so nothing unsigned is published.

| Secret | What it must contain | Where it comes from |
| --- | --- | --- |
| `MACOS_CERT_P12` | The **Developer ID Application** certificate and its private key as one base64 string on a single line. Not "Apple Development", "Developer ID Installer" or "Apple Distribution". | Keychain Access → My Certificates → right-click "Developer ID Application: Name (TEAMID)" → Export… → `.p12`. Then `base64 -i cert.p12 \| pbcopy`. |
| `MACOS_CERT_PASSWORD` | The password you typed in the export dialog, as plain text. It protects only the `.p12`. | Chosen at export time. |
| `APPLE_TEAM_ID` | The 10-character team id (letters and digits, e.g. `ABCDE12345`). It must equal the id in parentheses in the certificate name, because the workflow picks the identity by it. | developer.apple.com → Account → Membership details, or the end of the certificate name. |
| `APPLE_API_KEY_P8` | The App Store Connect API key file `AuthKey_<KEYID>.p8` as one base64 string on a single line. Apple lets you download it only once. | App Store Connect → Users and Access → Integrations → App Store Connect API → Team Keys. Then `base64 -i AuthKey_<KEYID>.p8 \| pbcopy`. |
| `APPLE_API_KEY_ID` | The key id of that same key (10 characters, e.g. `ABC123DEFG`), as plain text. | The "Key ID" column on the same page; also the middle of the `.p8` file name. |
| `APPLE_API_ISSUER_ID` | The issuer id, a UUID (e.g. `69a6de70-xxxx-xxxx-xxxx-xxxxxxxxxxxx`), as plain text. One per team, shown above the keys table. | The same App Store Connect page, "Issuer ID". |

Notes:
- Use a key with the **Developer** role or higher; notarization needs it.
- The two base64 values must be the file contents encoded, not a file path. Do not wrap them in quotes.
- Set each with `gh secret set <NAME> --repo ifthenelse/migadu-cli`. `gh` reads the value from a prompt or stdin, never from an argument, so it stays out of the shell history. Do not paste any of these values into issues, pull requests or chat.
- The values are the same as the ones used for hinge-cli. Pipe them in from the same source rather than retyping.
- Check that they work with a Release run; the signing step is the first place a wrong value shows up (`no Developer ID Application identity for team ...` means the certificate or team id is wrong; a `notarytool` authentication error means the key id, issuer id or `.p8` is wrong).

Windows and Linux binaries are not signed.

## Package managers
After the GitHub release is published, the `packagers` job of `release.yml` regenerates the Homebrew formula (`ifthenelse/homebrew-tap`, `Formula/migadu-cli.rb`) and the Scoop manifest (`ifthenelse/scoop-bucket`, `bucket/migadu-cli.json`) with `scripts/package-manifests` (version, URLs and hashes from the release's `SHA256SUMS`) and pushes each straight to the default branch of its repository. Draft releases are skipped, so publish those packages by running `scripts/package-manifests` yourself. The files are generated whole: edit the script, not the repos.

| Secret | What it must contain |
| --- | --- |
| `PACKAGERS_TOKEN` | A fine-grained personal access token with **Contents** and **Pull requests: Read and write** on `ifthenelse/homebrew-tap` and `ifthenelse/scoop-bucket` only. Set it with `gh secret set PACKAGERS_TOKEN --repo ifthenelse/migadu-cli`. The job opens a pull request in each and squash-merges it with auto-merge, so branch protection stays on. Both repos need **Allow auto-merge** turned on (`gh repo edit <repo> --enable-auto-merge`). |

The tap's `test-bot` CI installs the formula on Linux and both macOS architectures after the push. If a packagers job fails, run the Release workflow again: it skips the build and only updates the package repos.
