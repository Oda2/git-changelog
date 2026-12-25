# Changelog

<!-- git-changelog:Unreleased -->
## Unreleased

### ✨ Features

- Robust CLI: friendly terminal with colors/summary, interactive mode and explained errors
- Conventional Commits changelog, grouped by tags and types, with a breaking-changes section
- `--release <tag>`, `--unreleased` and free ranges for pipelines
- Markdown, JSON and text formats; commit/PR/compare links inferred from the remote
- `--update CHANGELOG.md` without duplicating sections, and `--check` for CI
- `doctor`: repository diagnostics with worktrees, dirty state, upstream, tags and shallow clones
- `example github-actions|gitlab-ci`: ready-to-copy release pipelines

### ♻️ Refactoring

- No external dependencies (clap removed): a single, lightweight binary
<!-- /git-changelog:Unreleased -->
