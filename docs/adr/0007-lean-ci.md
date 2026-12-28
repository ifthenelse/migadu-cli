# 0007. Lean CI and agent context

- Status: proposed
- Date: 2026-12-28

## Context
Goal: spend as few AI tokens and workflow minutes as possible without weakening the checks.
The repository is public, so minutes are free; the costs that matter are waiting time and agent context.
Measured on the last successful runs: on a pull request, CodeQL takes 177 s, the Windows verify 168 s,
macOS 64 s, pentest 60 s, Linux 28 s and MSRV 26 s. Every push to `main` repeated almost all of it.
`AGENTS.md` (6.5 KB, loaded in every agent session) was about half CI guidance.
The `main` ruleset requires a pull request but no status checks.

## Decision
- The pull request is the gate (three platforms, MSRV, security). A push to `main` keeps a slim safety net:
  Linux verify, CodeQL baseline, secret scan and pentest.
- Cancel superseded pull request runs; give every job a timeout; group Dependabot updates.
- Skip CodeQL on pull requests that touch no `.rs` file and not `security.yml`. It fails open.
- Build the pentest binary in debug: the check is about echoed credentials, not optimisation.
- `scripts/verify` runs Cargo quietly; CI guidance is read on demand from `docs/agents/ci-efficiency.md`.

## Alternatives considered
- Drop the push run entirely: not safe without required, up-to-date status checks or a merge queue.
- Cargo caching: needs another third-party action, and Windows (168 s) already finishes before CodeQL (177 s),
  so Rust pull requests would not end sooner. Revisit if CodeQL gets faster or Windows gets slower.
- macOS and Windows only on a schedule: finds platform breakage after merge.
- Path filters on the verify matrix: every pull request bumps the version in `Cargo.toml`, so a plain
  path filter would never skip.

## Consequences
- A push to `main` uses about 30 s of CI runner time instead of about 290 s.
- A platform-specific semantic conflict between two merged pull requests shows up in the next pull request
  or release build, not on the push.
- Follow-up (repository setting, not in code): require the status checks, with branches up to date, so that the
  gate is enforced and not only conventional.
