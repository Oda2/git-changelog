# git-changelog

> A beautiful, robust changelog from your git history — a friendly
> terminal for people, deterministic output for pipelines.

[![License](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)

A Rust CLI with **zero dependencies** that generates the changelog of any
git repository: it groups commits by tags and by type
([Conventional Commits](https://www.conventionalcommits.org/)), builds
commit/PR/compare links from the remote, and works the same in your
terminal, in a GitHub Actions/GitLab CI pipeline, or as JSON input for
another tool.

## Installation

```bash
cargo install --git https://github.com/Oda2/git-changelog
# or download the binary from the Releases page and put it on your PATH
```

## Quick start

```bash
git-changelog                                   # full history → changelog.md
git-changelog --release v1.2.0 -o notes.md      # notes for tag v1.2.0 only
git-changelog --unreleased -o -                 # preview of what is coming, on stdout
git-changelog --unreleased --update CHANGELOG.md
git-changelog v1.0.0..HEAD --format json -o -   # JSON for another tool
git-changelog doctor                            # repository diagnostics
git-changelog -i                                # interactive mode
```

With no arguments, the old behavior still works: it generates
`changelog.md` in the current directory — now grouped by release and
type, with links.

## What comes out

```markdown
# Changelog

## v1.1.0 — 2026-12-25

[Compare changes](https://github.com/you/project/compare/v1.0.0...v1.1.0)

### ✨ Features

- **api:** new endpoint ([#12](https://github.com/you/project/pull/12)) ([`abc1234`](https://github.com/you/project/commit/abc1234…))

### 🐛 Bug Fixes

- fix crash ([`def5678`](https://github.com/you/project/commit/def5678…))
```

- Recognized types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`,
  `build`, `ci`, `chore`, `style`, `revert` (optional scope); everything
  else lands in "Other". `!` or a `BREAKING CHANGE:` footer gets its own
  breaking-changes section.
- Links inferred from the remote (`origin`): GitHub, GitLab and
  Bitbucket, over SSH or HTTPS. `--repo-url` forces one, `--no-links`
  turns them off.
- Formats: `markdown` (default), `json` (structured, for pipelines and
  tools) and `text`.

## Ranges

| Mode | Command |
|---|---|
| Full history by tags | `git-changelog` |
| Release notes | `git-changelog --release v1.2.0` |
| Since the latest tag | `git-changelog --unreleased` |
| Free range | `git-changelog v1.0.0..HEAD` or `--from v1.0.0 --to HEAD` |

## Maintaining a CHANGELOG.md

```bash
git-changelog --release v1.2.0 --update CHANGELOG.md          # insert/update the section
git-changelog --release v1.2.0 --update CHANGELOG.md --check  # CI: fail if stale
```

Each section is delimited by an invisible marker
(`<!-- git-changelog:v1.2.0 -->`), so running it again **updates** the
section instead of duplicating it.

## Pipeline: publish on tag

Ready-made examples in [`docs/examples/`](docs/examples/) — or ask the
CLI itself: `git-changelog example github-actions`.

GitHub Actions (summary): checkout with `fetch-depth: 0`, generate the
notes with `--release "${{ github.ref_name }}"` and publish with
`gh release create --notes-file`. GitLab CI: `GIT_DEPTH: "0"` and the
same command producing the artifact. In CI there are no prompts or
colors, output is deterministic, and exit codes are `0` ok, `1` error or
stale `--check`, `2` incorrect usage.

> ⚠️ A shallow clone produces an incomplete changelog: the tool warns
> you, but the fix is fetching the full history (`fetch-depth: 0`).

## Doctor: repository diagnostics

```bash
git-changelog doctor          # human-readable
git-changelog doctor --json   # for scripts
```

Shows the branch (including detached HEAD), working tree
(staged/modified/untracked/conflicted), upstream with ahead/behind,
remotes, the latest tag and how many commits came after it, shallow
clone, stash and **every worktree** — path, branch/detached, locked and
prunable — with suggestions for the next command.

## Friendly terminal

In an interactive terminal: header, progress, summary (releases,
commits, breaking) and colors. In a pipe/CI: silence on stdout, no
colors (`--color`, `--no-color` and `NO_COLOR` are honored), `--quiet`
for errors only, and `-i` to pick range/format/output by answering
questions. Errors explain the problem and the likely fix.

## Development

```bash
cargo test            # unit tests + integration tests with real git repositories
cargo build --release
```

## License

MIT — see [LICENSE](LICENSE).
