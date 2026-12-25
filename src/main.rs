mod changelog;
mod git;
mod ui;

use changelog::{render_json, render_markdown, render_text, releases_from_history, upsert_section, Release, RenderOpts};
use git::{doctor as run_doctor, git as git_cmd, git_ok, log_commits, preferred_remote, repo_root, Doctor, Host, RemoteInfo};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use ui::{ColorMode, Ui};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq)]
enum Format { Markdown, Json, Text }

#[derive(Clone)]
struct GenerateOpts {
    repo: PathBuf,
    output: Option<String>,
    format: Format,
    from: Option<String>,
    to: String,
    range: Option<String>,
    release: Option<String>,
    unreleased: bool,
    title: String,
    repo_url: Option<String>,
    links: bool,
    authors: bool,
    include_merges: bool,
    update: Option<String>,
    check: bool,
    interactive: bool,
    quiet: bool,
    color: ColorMode,
}

impl Default for GenerateOpts {
    fn default() -> Self {
        Self {
            repo: PathBuf::from("."), output: None, format: Format::Markdown,
            from: None, to: "HEAD".into(), range: None, release: None, unreleased: false,
            title: "Changelog".into(), repo_url: None, links: true, authors: false,
            include_merges: false, update: None, check: false, interactive: false,
            quiet: false, color: ColorMode::Auto,
        }
    }
}

enum Action {
    Generate(GenerateOpts),
    Doctor { repo: PathBuf, format: Format, quiet: bool, color: ColorMode },
    Example(String),
    Help(Option<String>),
    Version,
}

fn usage_error(msg: &str) -> ! {
    eprintln!("✖ {msg}\n  Run `git-changelog --help` to see usage.");
    std::process::exit(2);
}

fn take_value(args: &[String], i: &mut usize, flag: &str) -> String {
    if let Some((_, v)) = args[*i].split_once('=') {
        if !v.is_empty() { return v.to_string(); }
    }
    *i += 1;
    match args.get(*i) {
        Some(v) => v.clone(),
        None => usage_error(&format!("option {flag} needs a value")),
    }
}

fn parse_format(v: &str) -> Format {
    match v {
        "markdown" | "md" => Format::Markdown,
        "json" => Format::Json,
        "text" | "txt" => Format::Text,
        other => usage_error(&format!("unknown format '{other}' (use markdown, json or text)")),
    }
}

fn parse_color(v: &str) -> ColorMode {
    match v {
        "auto" => ColorMode::Auto,
        "always" => ColorMode::Always,
        "never" => ColorMode::Never,
        other => usage_error(&format!("unknown --color '{other}' (use auto, always or never)")),
    }
}

fn parse_args(argv: Vec<String>) -> Action {
    let mut args = argv.into_iter().peekable();
    let first = args.peek().cloned();
    match first.as_deref() {
        Some("help") | Some("--help") | Some("-h") => {
            args.next();
            return Action::Help(args.next());
        }
        Some("version") | Some("--version") | Some("-V") => return Action::Version,
        Some("example") => {
            args.next();
            return Action::Example(args.next().unwrap_or_else(|| "github-actions".into()));
        }
        _ => {}
    }
    let command = match first.as_deref() {
        Some("generate") | Some("gen") => { args.next(); "generate" }
        Some("doctor") | Some("status") => { args.next(); "doctor" }
        _ => "generate",
    };
    let rest: Vec<String> = args.collect();

    if command == "doctor" {
        let (mut repo, mut format, mut quiet, mut color) = (PathBuf::from("."), Format::Text, false, ColorMode::Auto);
        let mut i = 0;
        while i < rest.len() {
            let a = rest[i].split('=').next().unwrap_or("");
            match a {
                "--repo" => repo = PathBuf::from(take_value(&rest, &mut i, "--repo")),
                "--format" => format = parse_format(&take_value(&rest, &mut i, "--format")),
                "--json" => format = Format::Json,
                "--quiet" | "-q" => quiet = true,
                "--color" => color = parse_color(&take_value(&rest, &mut i, "--color")),
                "--no-color" => color = ColorMode::Never,
                "--help" | "-h" => return Action::Help(Some("doctor".into())),
                other => usage_error(&format!("unknown option for doctor: {other}")),
            }
            i += 1;
        }
        return Action::Doctor { repo, format, quiet, color };
    }

    let mut o = GenerateOpts::default();
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].split('=').next().unwrap_or("").to_string();
        match a.as_str() {
            "--output" | "-o" => o.output = Some(take_value(&rest, &mut i, "--output")),
            "--repo" => o.repo = PathBuf::from(take_value(&rest, &mut i, "--repo")),
            "--format" | "-f" => o.format = parse_format(&take_value(&rest, &mut i, "--format")),
            "--from" => o.from = Some(take_value(&rest, &mut i, "--from")),
            "--to" => o.to = take_value(&rest, &mut i, "--to"),
            "--range" => o.range = Some(take_value(&rest, &mut i, "--range")),
            "--release" => o.release = Some(take_value(&rest, &mut i, "--release")),
            "--unreleased" => o.unreleased = true,
            "--title" => o.title = take_value(&rest, &mut i, "--title"),
            "--repo-url" => o.repo_url = Some(take_value(&rest, &mut i, "--repo-url")),
            "--no-links" => o.links = false,
            "--authors" => o.authors = true,
            "--include-merges" => o.include_merges = true,
            "--update" => o.update = Some(take_value(&rest, &mut i, "--update")),
            "--check" => o.check = true,
            "--interactive" | "-i" => o.interactive = true,
            "--quiet" | "-q" => o.quiet = true,
            "--color" => o.color = parse_color(&take_value(&rest, &mut i, "--color")),
            "--no-color" => o.color = ColorMode::Never,
            "--help" | "-h" => return Action::Help(Some("generate".into())),
            "--version" | "-V" => return Action::Version,
            other if !other.starts_with('-') && o.range.is_none() => {
                if other.contains("..") { o.range = Some(other.to_string()); }
                else { usage_error(&format!("unexpected argument '{other}' (ranges use the A..B format)")); }
            }
            other => usage_error(&format!("unknown option: {other}")),
        }
        i += 1;
    }
    Action::Generate(o)
}

fn print_help(topic: Option<&str>) {
    match topic {
        Some("doctor") => print!("{}", DOCTOR_HELP),
        Some("generate") => print!("{}", GENERATE_HELP),
        _ => print!("{}", MAIN_HELP),
    }
}

const MAIN_HELP: &str = "\
git-changelog — a beautiful, robust changelog from your git history

USAGE
  git-changelog [generate] [options]    Generate the changelog (default)
  git-changelog doctor [--json]         Repository diagnostics
  git-changelog example github-actions  Example release pipeline
  git-changelog example gitlab-ci       Example GitLab CI pipeline

EXAMPLES
  git-changelog                                  # full history → changelog.md
  git-changelog --release v1.2.0 -o notes.md     # notes for the tag (great for pipelines)
  git-changelog --unreleased --update CHANGELOG.md
  git-changelog v1.0.0..HEAD --format json -o -  # JSON on stdout for another tool
  git-changelog doctor                           # branch, dirty state, worktrees, tags…

With no arguments in a terminal it shows a friendly summary; in a pipe/CI
the output is deterministic, with no colors or prompts.
Details: git-changelog generate --help
";

const GENERATE_HELP: &str = "\
git-changelog generate — generate the changelog

RANGE (pick one; default: full history grouped by tags)
  --release <tag>      From the previous tag up to <tag> (release notes for pipelines)
  --unreleased         From the latest tag up to HEAD
  --from <ref> --to <ref>
  --range <A..B>       Or positional: git-changelog A..B

OUTPUT
  -o, --output <file>  Output file ('-' = stdout; default: changelog.md)
  -f, --format <fmt>   markdown (default) | json | text
  --update <file>      Insert/update the section in a CHANGELOG without duplicating
  --check              Write nothing; exit 1 if the file would change
  --title <text>       Document title (default: Changelog)
  --repo-url <url>     Web URL of the repo for links (default: inferred from the remote)
  --no-links           No commit/PR/compare links
  --authors            Include each commit's author
  --include-merges     Include merge commits (default: excluded)

GENERAL
  --repo <path>        Repository (default: current directory)
  -i, --interactive    Ask for range/format/output in the terminal
  -q, --quiet          No friendly summary (errors only)
  --color <mode>       auto (default) | always | never  (honors NO_COLOR)

EXIT CODES: 0 ok · 1 error or stale --check · 2 incorrect usage
";

const DOCTOR_HELP: &str = "\
git-changelog doctor — repository diagnostics

Shows branch/HEAD (including detached), staged/modified/untracked/
conflicted files, upstream (ahead/behind), remotes, tags, commits since
the latest tag, shallow clone, stash and every worktree (branch,
detached, locked, prunable), with warnings about what deserves attention.

  --repo <path>   Repository (default: current directory)
  --json          JSON output for scripts/pipelines
  -q, --quiet     No decorations
  --color <mode>  auto | always | never
";

const GITHUB_EXAMPLE: &str = r#"# .github/workflows/release.yml — generate the tag notes and publish the Release
name: Release
on:
  push:
    tags: ["v*"]
permissions:
  contents: write
jobs:
  release:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0 # full history and tags (required)
      # Download the git-changelog binary from its releases, or build it:
      #   cargo install --git https://github.com/Oda2/git-changelog
      - name: Generate release notes
        run: git-changelog generate --release "${{ github.ref_name }}" --output release-notes.md --quiet
      - name: Publish GitHub Release
        env:
          GH_TOKEN: ${{ github.token }}
        run: gh release create "${{ github.ref_name }}" --title "${{ github.ref_name }}" --notes-file release-notes.md
"#;

const GITLAB_EXAMPLE: &str = r#"# .gitlab-ci.yml — generate the tag changelog and publish it as an artifact/release
release-notes:
  stage: release
  image: rust:latest
  variables:
    GIT_DEPTH: "0" # full history
  rules:
    - if: $CI_COMMIT_TAG
  script:
    - cargo install --git https://github.com/Oda2/git-changelog
    - git-changelog generate --release "$CI_COMMIT_TAG" --output release-notes.md --quiet
  artifacts:
    paths: [release-notes.md]
"#;

fn prompt(label: &str, default: &str) -> String {
    eprint!("  {label} [{default}]: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() { return default.to_string(); }
    let line = line.trim();
    if line.is_empty() { default.to_string() } else { line.to_string() }
}

fn interactive(o: &mut GenerateOpts) {
    if !std::io::stdin().is_terminal() {
        eprintln!("⚠ --interactive needs a terminal; continuing with the given options.");
        return;
    }
    let mode = prompt("Range: 1=full history 2=release 3=unreleased 4=custom", "1");
    match mode.as_str() {
        "2" => o.release = Some(prompt("Release tag", "v0.1.0")),
        "3" => o.unreleased = true,
        "4" => {
            o.from = Some(prompt("From (ref)", ""));
            o.to = prompt("To (ref)", "HEAD");
            if o.from.as_deref() == Some("") { o.from = None; }
        }
        _ => {}
    }
    o.format = parse_format(&prompt("Format (markdown/json/text)", "markdown"));
    o.output = Some(prompt("Output file (- = stdout)", "changelog.md"));
}

fn previous_tag(repo: &Path, tag: &str) -> Option<String> {
    git_ok(repo, &["describe", "--tags", "--abbrev=0", &format!("{tag}^")])
}

fn collect_releases(repo: &Path, o: &GenerateOpts, ui: &Ui) -> Result<Vec<Release>, String> {
    if let Some(tag) = &o.release {
        git_cmd(repo, &["rev-parse", "--verify", &format!("refs/tags/{tag}")])
            .map_err(|_| format!("tag '{tag}' does not exist in this repository.\n  Tip: `git tag --list` shows the tags; in CI use fetch-depth: 0."))?;
        let prev = previous_tag(repo, tag);
        let range = match &prev {
            Some(p) => format!("{p}..{tag}"),
            None => tag.clone(),
        };
        ui.step(&format!("release {tag} ({})", prev.as_deref().map(|p| format!("since {p}")).unwrap_or_else(|| "from the beginning".into())));
        let commits = log_commits(repo, &range, o.include_merges).map_err(|e| e.0)?;
        let date = git_ok(repo, &["log", "-1", "--date=short", "--pretty=%ad", tag]);
        return Ok(vec![Release { name: tag.clone(), date, commits, compare_from: prev, compare_to: Some(tag.clone()) }]);
    }
    if o.unreleased {
        let latest = git_ok(repo, &["describe", "--tags", "--abbrev=0"]);
        let range = match &latest {
            Some(t) => format!("{t}..HEAD"),
            None => "HEAD".to_string(),
        };
        ui.step(&format!("unreleased ({})", latest.as_deref().map(|t| format!("since {t}")).unwrap_or_else(|| "no tags yet".into())));
        let commits = log_commits(repo, &range, o.include_merges).map_err(|e| e.0)?;
        return Ok(vec![Release { name: "Unreleased".into(), date: None, commits, compare_from: latest, compare_to: Some("HEAD".into()) }]);
    }
    if let Some(range) = &o.range {
        ui.step(&format!("range {range}"));
        let commits = log_commits(repo, range, o.include_merges).map_err(|e| e.0)?;
        let to = range.rsplit("..").next().unwrap_or("HEAD").to_string();
        let from = range.split("..").next().filter(|s| !s.is_empty()).map(|s| s.to_string());
        return Ok(vec![Release { name: to.clone(), date: None, commits, compare_from: from, compare_to: Some(to) }]);
    }
    if let Some(from) = &o.from {
        let range = format!("{from}..{}", o.to);
        ui.step(&format!("range {range}"));
        let commits = log_commits(repo, &range, o.include_merges).map_err(|e| e.0)?;
        return Ok(vec![Release { name: o.to.clone(), date: None, commits, compare_from: Some(from.clone()), compare_to: Some(o.to.clone()) }]);
    }
    ui.step("full history, grouped by tags");
    let commits = log_commits(repo, &o.to, o.include_merges).map_err(|e| e.0)?;
    Ok(releases_from_history(commits))
}

fn resolve_remote(repo: &Path, o: &GenerateOpts) -> Option<RemoteInfo> {
    if let Some(url) = &o.repo_url {
        let host = if url.contains("github") { Host::GitHub }
            else if url.contains("gitlab") { Host::GitLab }
            else if url.contains("bitbucket") { Host::Bitbucket }
            else { Host::Other };
        return Some(RemoteInfo { name: "manual".into(), url: url.clone(),
            web_url: Some(url.trim_end_matches('/').trim_end_matches(".git").to_string()), host });
    }
    preferred_remote(repo)
}

fn run_generate(mut o: GenerateOpts) -> i32 {
    let ui = Ui::new(o.color, o.quiet);
    ui.header("changelog from your git history");
    if o.interactive { interactive(&mut o); }

    let repo = match repo_root(&o.repo) {
        Ok(r) => r,
        Err(e) => { eprintln!("  {} {}", ui.bad("✖"), e.0); return 1; }
    };
    ui.field("repository", &repo.display().to_string());

    if git_ok(&repo, &["rev-parse", "--is-shallow-repository"]).as_deref() == Some("true") {
        ui.warning("shallow clone: the changelog may be incomplete (in CI use fetch-depth: 0)");
    }

    let releases = match collect_releases(&repo, &o, &ui) {
        Ok(r) => r,
        Err(e) => { eprintln!("  {} {e}", ui.bad("✖")); return 1; }
    };
    let total: usize = releases.iter().map(|r| r.commits.len()).sum();
    let breaking: usize = releases.iter().flat_map(|r| &r.commits).filter(|c| c.breaking).count();
    let remote = resolve_remote(&repo, &o);
    if o.links && remote.as_ref().and_then(|r| r.web_url.as_ref()).is_none() {
        ui.warning("no recognizable remote: commit/PR links disabled (use --repo-url)");
    }
    let opts = RenderOpts { title: &o.title, remote: remote.as_ref(), links: o.links, authors: o.authors };

    if let Some(path) = &o.update {
        if o.format != Format::Markdown {
            eprintln!("  {} --update only makes sense with --format markdown", ui.bad("✖"));
            return 2;
        }
        let marker = releases.first().map(|r| r.name.clone()).unwrap_or_else(|| "unreleased".into());
        let section = render_markdown(&releases, &opts, 2);
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        let updated = upsert_section(&existing, &marker, &section, &format!("# {}", o.title));
        if o.check {
            if updated == existing {
                ui.ok(&format!("{path} is already up to date"));
                return 0;
            }
            eprintln!("  {} {path} is out of date (run without --check to update it)", ui.bad("✖"));
            return 1;
        }
        if let Err(e) = std::fs::write(path, &updated) {
            eprintln!("  {} could not write {path}: {e}", ui.bad("✖"));
            return 1;
        }
        ui.ok(&format!("section '{marker}' updated in {path} ({total} commits)"));
        return 0;
    }

    let content = match o.format {
        Format::Markdown => render_markdown(&releases, &opts, 1),
        Format::Json => render_json(&releases, &o.title),
        Format::Text => render_text(&releases, &opts),
    };

    let output = o.output.clone().unwrap_or_else(|| "changelog.md".into());
    if o.check {
        let existing = std::fs::read_to_string(&output).unwrap_or_default();
        if existing == content {
            ui.ok(&format!("{output} is already up to date"));
            return 0;
        }
        eprintln!("  {} {output} is out of date (run without --check to generate it)", ui.bad("✖"));
        return 1;
    }
    if output == "-" {
        print!("{content}");
        let _ = std::io::stdout().flush();
    } else {
        if let Some(parent) = Path::new(&output).parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    eprintln!("  {} could not create {}: {e}", ui.bad("✖"), parent.display());
                    return 1;
                }
            }
        }
        if let Err(e) = std::fs::write(&output, &content) {
            eprintln!("  {} could not write {output}: {e}", ui.bad("✖"));
            return 1;
        }
        ui.ok(&format!("{output} generated"));
    }
    if !o.quiet {
        ui.field("releases", &releases.iter().filter(|r| !r.commits.is_empty()).count().to_string());
        ui.field("commits", &total.to_string());
        if breaking > 0 { ui.field("breaking", &breaking.to_string()); }
        if total == 0 { ui.warning("no commits in this range — check refs/tags (fetch-depth: 0 in CI)"); }
    }
    0
}

fn doctor_json(d: &Doctor) -> String {
    use changelog::json_escape;
    let opt = |v: &Option<String>| match v { Some(s) => format!("\"{}\"", json_escape(s)), None => "null".into() };
    let remotes: Vec<String> = d.remotes.iter().map(|r| format!(
        "{{\"name\": \"{}\", \"url\": \"{}\", \"web_url\": {}}}", json_escape(&r.name), json_escape(&r.url), opt(&r.web_url))).collect();
    let worktrees: Vec<String> = d.worktrees.iter().map(|w| format!(
        "{{\"path\": \"{}\", \"head\": \"{}\", \"branch\": {}, \"detached\": {}, \"bare\": {}, \"locked\": {}, \"prunable\": {}}}",
        json_escape(&w.path), json_escape(&w.head), opt(&w.branch), w.detached, w.bare, w.locked, w.prunable)).collect();
    let tags: Vec<String> = d.tags.iter().map(|t| format!("\"{}\"", json_escape(t))).collect();
    format!(
        "{{\n  \"root\": \"{}\",\n  \"branch\": {},\n  \"detached\": {},\n  \"head\": \"{}\",\n  \"staged\": {}, \"unstaged\": {}, \"untracked\": {}, \"conflicts\": {},\n  \"upstream\": {}, \"ahead\": {}, \"behind\": {},\n  \"latest_tag\": {}, \"commits_since_tag\": {},\n  \"shallow\": {}, \"stash\": {},\n  \"tags\": [{}],\n  \"remotes\": [{}],\n  \"worktrees\": [{}]\n}}\n",
        json_escape(&d.root), opt(&d.branch), d.detached, json_escape(&d.head),
        d.staged, d.unstaged, d.untracked, d.conflicts,
        opt(&d.upstream), d.ahead, d.behind,
        opt(&d.latest_tag),
        d.commits_since_tag.map(|n| n.to_string()).unwrap_or_else(|| "null".into()),
        d.shallow, d.stash_count,
        tags.join(", "), remotes.join(", "), worktrees.join(", "))
}

fn run_doctor_cmd(repo: PathBuf, format: Format, quiet: bool, color: ColorMode) -> i32 {
    let ui = Ui::new(color, quiet);
    let d = match run_doctor(&repo) {
        Ok(d) => d,
        Err(e) => { eprintln!("  {} {}", ui.bad("✖"), e.0); return 1; }
    };
    if format == Format::Json {
        print!("{}", doctor_json(&d));
        return 0;
    }
    ui.header("repository diagnostics");
    ui.field("root", &d.root);
    ui.field("git", &d.git_version);
    match &d.branch {
        Some(b) => ui.field("branch", b),
        None => ui.field("branch", &format!("{} (HEAD detached)", ui.warn("—"))),
    }
    ui.field("HEAD", &format!("{} {}", d.head, ui.dim(&d.head_subject)));
    let dirty = d.staged + d.unstaged + d.untracked;
    if dirty == 0 && d.conflicts == 0 {
        ui.field("working tree", &ui.good("clean ✔"));
    } else {
        ui.field("working tree", &format!("{} staged · {} modified · {} untracked{}",
            d.staged, d.unstaged, d.untracked,
            if d.conflicts > 0 { format!(" · {} conflicted", d.conflicts) } else { String::new() }));
    }
    match &d.upstream {
        Some(up) => ui.field("upstream", &format!("{up} (↑{} ↓{})", d.ahead, d.behind)),
        None => ui.field("upstream", &ui.dim("none configured")),
    }
    if d.remotes.is_empty() {
        ui.field("remotes", &ui.dim("none"));
    } else {
        for r in &d.remotes {
            ui.field("remote", &format!("{} → {}", r.name, r.web_url.as_deref().unwrap_or(&r.url)));
        }
    }
    match (&d.latest_tag, d.commits_since_tag) {
        (Some(tag), Some(0)) => ui.field("latest tag", &format!("{tag} (HEAD is on it)")),
        (Some(tag), Some(n)) => ui.field("latest tag", &format!("{tag} (+{n} commits since it)")),
        (Some(tag), None) => ui.field("latest tag", tag),
        _ => ui.field("latest tag", &ui.dim("none — the changelog comes out as 'Unreleased'")),
    }
    ui.field("tags", &d.tags.len().to_string());
    if d.shallow { ui.warning("shallow clone: partial history (fetch-depth: 0 in CI)"); }
    if d.stash_count > 0 { ui.field("stash", &format!("{} entr(ies)", d.stash_count)); }

    ui.section(&format!("Worktrees ({})", d.worktrees.len()));
    if d.worktrees.len() <= 1 {
        ui.step("main only — no extra worktrees");
    }
    for w in &d.worktrees {
        let state = if w.bare { "bare".to_string() }
            else if let Some(b) = &w.branch { b.clone() }
            else { "detached".to_string() };
        let mut flags = String::new();
        if w.locked { flags.push_str(" · locked"); }
        if w.prunable { flags.push_str(" · prunable (git worktree prune)"); }
        ui.step(&format!("{} {} {}", w.path, ui.dim(&format!("[{state} @ {}]", w.head)), ui.warn(&flags)));
    }

    ui.section("Suggestions");
    if let Some(tag) = &d.latest_tag {
        if d.commits_since_tag == Some(0) {
            ui.step(&format!("notes for this release:  git-changelog --release {tag} -o release-notes.md"));
        } else {
            ui.step("preview what is coming:  git-changelog --unreleased -o -");
        }
    } else {
        ui.step("create the first tag, then run:  git-changelog --release <tag> -o release-notes.md");
    }
    ui.step("example pipeline:  git-changelog example github-actions");
    0
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse_args(argv) {
        Action::Generate(o) => run_generate(o),
        Action::Doctor { repo, format, quiet, color } => run_doctor_cmd(repo, format, quiet, color),
        Action::Example(kind) => {
            match kind.as_str() {
                "github-actions" | "github" => print!("{GITHUB_EXAMPLE}"),
                "gitlab-ci" | "gitlab" => print!("{GITLAB_EXAMPLE}"),
                other => usage_error(&format!("unknown example '{other}' (use github-actions or gitlab-ci)")),
            }
            0
        }
        Action::Help(topic) => { print_help(topic.as_deref()); 0 }
        Action::Version => { println!("git-changelog {VERSION}"); 0 }
    };
    std::process::exit(code);
}
