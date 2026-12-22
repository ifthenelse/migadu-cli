# Contributing

Applies to humans and coding agents alike.

## Workflow
1. Branch from `main`, named `<type>/<short-description>` (`feat/`, `fix/`, `docs/`, `ci/`, `chore/`, `refactor/`, `test/`); see the branching policy in [docs/deployment.md](docs/deployment.md) (or use a git worktree per task; never share one working copy between two agents).
2. Make a focused change; keep unrelated refactors out.
3. Run `scripts/verify` locally (needs [Rust](https://rustup.rs) 1.85 or newer). CI runs the same command on Linux, macOS and Windows and is the authoritative gate.
4. Open a pull request: shared and production code enters only through a PR with required checks.

## Demo GIF
The README GIF is recorded from `docs/demo.tape` (helpers in `docs/demo.sh`) with [VHS](https://github.com/charmbracelet/vhs), against a real domain whose DNS already points at [Migadu](https://www.migadu.com): build the release binary, put it on your `PATH`, delete the demo mailboxes and aliases if they exist, then run `DEMO_DOMAIN=<your domain> vhs docs/demo.tape`. The domain is shown as `example.org`. Watch the whole GIF for leaks before committing it.

## Commit convention
Conventional Commits, see `.gitmessage.txt`: `type(scope)!: description`.
Enable the template once: `git config commit.template .gitmessage.txt`.

## Pull request requirements
- Description of the change and its reason; link to the related decision or ticket.
- `scripts/verify` green; tests added or updated for changed behaviour.
- Docs, ADR or changelog updated when behaviour, contracts or architecture change.
- `version` in `Cargo.toml` bumped following [semver 2.0.0](https://semver.org/) (see `AGENTS.md`). A release is published separately, on demand, by the maintainer.
- Dependency changes reviewed explicitly (new crates, version bumps, `Cargo.lock` diff).

## Review roles
- Reviewer: the maintainer ([CODEOWNERS](.github/CODEOWNERS)). Copilot's automatic review comments must be resolved before merging.
- Single-maintainer repository: self-review uses the checklist in the PR template, and all required checks must pass; branch protection applies to admins too.

## Escalation
Vulnerabilities: report privately as described in [SECURITY.md](SECURITY.md). Anything else: open an issue. If the release workflow or Pages deployment fails, see [docs/deployment.md](docs/deployment.md).
