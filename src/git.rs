use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub struct GitError(pub String);
impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.0) }
}
impl std::error::Error for GitError {}

pub type Result<T> = std::result::Result<T, GitError>;

pub fn git(repo: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).output()
        .map_err(|e| GitError(format!("não consegui executar o git ({e}). Ele está instalado e no PATH?")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end_matches(['\n', '\r']).to_string())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(GitError(if msg.is_empty() { format!("git {} falhou", args.join(" ")) } else { msg }))
    }
}

pub fn git_ok(repo: &Path, args: &[&str]) -> Option<String> {
    git(repo, args).ok().filter(|s| !s.trim().is_empty())
}

pub fn repo_root(start: &Path) -> Result<PathBuf> {
    let root = git(start, &["rev-parse", "--show-toplevel"]).map_err(|_| {
        GitError(format!("'{}' não está dentro de um repositório git.\n  Dica: rode dentro do projeto ou passe --repo <caminho>.", start.display()))
    })?;
    Ok(PathBuf::from(root))
}

#[derive(Clone, Debug, Default)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub date: String,
    pub author: String,
    pub subject: String,
    #[allow(dead_code)]
    pub body: String,
    pub tags: Vec<String>,
    pub kind: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub description: String,
    pub pr: Option<String>,
}

pub fn parse_conventional(subject: &str, body: &str) -> (String, Option<String>, bool, String) {
    let breaking_footer = body.lines().any(|l| l.starts_with("BREAKING CHANGE:") || l.starts_with("BREAKING-CHANGE:"));
    if let Some(colon) = subject.find(':') {
        let head = &subject[..colon];
        let desc = subject[colon + 1..].trim();
        let (head, bang) = match head.strip_suffix('!') {
            Some(h) => (h, true),
            None => (head, false),
        };
        let (kind, scope) = if let Some(open) = head.find('(') {
            if head.ends_with(')') {
                (&head[..open], Some(head[open + 1..head.len() - 1].trim().to_string()))
            } else { (head, None) }
        } else { (head, None) };
        let known = ["feat","fix","perf","refactor","docs","test","build","ci","chore","style","revert"];
        if known.contains(&kind) && !desc.is_empty() {
            return (kind.to_string(), scope.filter(|s| !s.is_empty()), bang || breaking_footer, desc.to_string());
        }
    }
    ("other".to_string(), None, breaking_footer, subject.trim().to_string())
}

pub fn extract_pr(subject: &str) -> Option<String> {
    // GitHub squash merges: "feat: x (#123)"; GitLab: "Merge branch ... !123"
    for marker in ["(#", "(!"] {
        if let Some(pos) = subject.rfind(marker) {
            let rest = &subject[pos + 2..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() { return Some(digits); }
        }
    }
    None
}

pub fn parse_log(raw: &str) -> Vec<Commit> {
    let mut commits = Vec::new();
    for record in raw.split('\u{1e}') {
        let record = record.trim_matches(['\n', '\r']);
        if record.is_empty() { continue; }
        let f: Vec<&str> = record.splitn(7, '\u{1f}').collect();
        if f.len() < 6 { continue; }
        let subject = f[4].trim().to_string();
        let body = if f.len() > 5 { f[5].trim().to_string() } else { String::new() };
        let decorations = if f.len() > 6 { f[6] } else { "" };
        let tags = decorations.split(',').filter_map(|d| {
            d.trim().strip_prefix("tag: ").map(|t| t.trim().to_string())
        }).collect();
        let (kind, scope, breaking, description) = parse_conventional(&subject, &body);
        let pr = extract_pr(&subject);
        commits.push(Commit {
            hash: f[0].trim().to_string(), short: f[1].trim().to_string(),
            date: f[2].trim().to_string(), author: f[3].trim().to_string(),
            subject, body, tags, kind, scope, breaking, description, pr,
        });
    }
    commits
}

pub fn log_commits(repo: &Path, range: &str, include_merges: bool) -> Result<Vec<Commit>> {
    let format = "--pretty=format:%H%x1f%h%x1f%ad%x1f%an%x1f%s%x1f%b%x1f%D%x1e";
    let mut args = vec!["log", "--date=short", format];
    if !include_merges { args.push("--no-merges"); }
    if !range.is_empty() { args.push(range); }
    let raw = git(repo, &args).map_err(|e| GitError(format!("não consegui ler os commits de '{range}': {}", e.0)))?;
    Ok(parse_log(&raw))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Host { GitHub, GitLab, Bitbucket, Other }

#[derive(Clone, Debug)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
    pub web_url: Option<String>,
    pub host: Host,
}

pub fn web_url_from_remote(url: &str) -> Option<(String, Host)> {
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let (host, path) = if let Some(rest) = url.strip_prefix("git@") {
        let (h, p) = rest.split_once(':')?;
        (h.to_string(), p.to_string())
    } else if let Some(rest) = url.strip_prefix("ssh://git@") {
        let (h, p) = rest.split_once('/')?;
        (h.split(':').next().unwrap_or(h).to_string(), p.to_string())
    } else if url.starts_with("https://") || url.starts_with("http://") {
        let rest = url.split("://").nth(1)?;
        let rest = rest.rsplit('@').next().unwrap_or(rest);
        let (h, p) = rest.split_once('/')?;
        (h.to_string(), p.to_string())
    } else {
        return None;
    };
    if path.is_empty() { return None; }
    let kind = if host.contains("github") { Host::GitHub }
        else if host.contains("gitlab") { Host::GitLab }
        else if host.contains("bitbucket") { Host::Bitbucket }
        else { Host::Other };
    Some((format!("https://{host}/{path}"), kind))
}

pub fn remotes(repo: &Path) -> Vec<RemoteInfo> {
    let mut out = Vec::new();
    if let Some(names) = git_ok(repo, &["remote"]) {
        for name in names.lines() {
            let name = name.trim();
            if name.is_empty() { continue; }
            if let Some(url) = git_ok(repo, &["remote", "get-url", name]) {
                let (web_url, host) = match web_url_from_remote(&url) {
                    Some((w, h)) => (Some(w), h),
                    None => (None, Host::Other),
                };
                out.push(RemoteInfo { name: name.to_string(), url, web_url, host });
            }
        }
    }
    out
}

pub fn preferred_remote(repo: &Path) -> Option<RemoteInfo> {
    let all = remotes(repo);
    all.iter().find(|r| r.name == "origin").cloned().or_else(|| all.into_iter().next())
}

#[derive(Clone, Debug, Default)]
pub struct Worktree {
    pub path: String,
    pub head: String,
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
}

pub fn parse_worktrees(raw: &str) -> Vec<Worktree> {
    let mut list = Vec::new();
    let mut cur: Option<Worktree> = None;
    for line in raw.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if let Some(w) = cur.take() { list.push(w); }
            cur = Some(Worktree { path: p.trim().to_string(), ..Default::default() });
        } else if let Some(w) = cur.as_mut() {
            if let Some(h) = line.strip_prefix("HEAD ") { w.head = h.trim().chars().take(7).collect(); }
            else if let Some(b) = line.strip_prefix("branch ") {
                w.branch = Some(b.trim().strip_prefix("refs/heads/").unwrap_or(b.trim()).to_string());
            }
            else if line == "detached" { w.detached = true; }
            else if line == "bare" { w.bare = true; }
            else if line.starts_with("locked") { w.locked = true; }
            else if line.starts_with("prunable") { w.prunable = true; }
        }
    }
    if let Some(w) = cur.take() { list.push(w); }
    list
}

#[derive(Clone, Debug, Default)]
pub struct Doctor {
    pub root: String,
    pub git_version: String,
    pub branch: Option<String>,
    pub head: String,
    pub head_subject: String,
    pub detached: bool,
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub conflicts: usize,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub remotes: Vec<RemoteInfo>,
    pub tags: Vec<String>,
    pub latest_tag: Option<String>,
    pub commits_since_tag: Option<usize>,
    pub shallow: bool,
    pub worktrees: Vec<Worktree>,
    pub stash_count: usize,
}

pub fn doctor(repo: &Path) -> Result<Doctor> {
    let root = repo_root(repo)?;
    let mut d = Doctor { root: root.display().to_string(), ..Default::default() };
    d.git_version = Command::new("git").arg("--version").output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    d.branch = git_ok(&root, &["branch", "--show-current"]);
    d.detached = d.branch.is_none();
    d.head = git_ok(&root, &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "(sem commits)".into());
    d.head_subject = git_ok(&root, &["log", "-1", "--pretty=%s"]).unwrap_or_default();
    if let Some(status) = git_ok(&root, &["status", "--porcelain=v1"]) {
        for line in status.lines() {
            let b = line.as_bytes();
            if b.len() < 2 { continue; }
            let (x, y) = (b[0] as char, b[1] as char);
            if x == '?' && y == '?' { d.untracked += 1; continue; }
            if x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D') { d.conflicts += 1; }
            if x != ' ' && x != '?' { d.staged += 1; }
            if y != ' ' && y != '?' { d.unstaged += 1; }
        }
    }
    d.upstream = git_ok(&root, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"]);
    if d.upstream.is_some() {
        if let Some(counts) = git_ok(&root, &["rev-list", "--left-right", "--count", "@{upstream}...HEAD"]) {
            let parts: Vec<&str> = counts.split_whitespace().collect();
            if parts.len() == 2 {
                d.behind = parts[0].parse().unwrap_or(0);
                d.ahead = parts[1].parse().unwrap_or(0);
            }
        }
    }
    d.remotes = remotes(&root);
    if let Some(tags) = git_ok(&root, &["tag", "--sort=-v:refname"]) {
        d.tags = tags.lines().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    }
    d.latest_tag = git_ok(&root, &["describe", "--tags", "--abbrev=0"]);
    if let Some(tag) = &d.latest_tag {
        d.commits_since_tag = git_ok(&root, &["rev-list", "--count", &format!("{tag}..HEAD")])
            .and_then(|n| n.trim().parse().ok());
    }
    d.shallow = git_ok(&root, &["rev-parse", "--is-shallow-repository"]).map(|v| v == "true").unwrap_or(false);
    if let Some(raw) = git_ok(&root, &["worktree", "list", "--porcelain"]) {
        d.worktrees = parse_worktrees(&raw);
    }
    d.stash_count = git_ok(&root, &["stash", "list"]).map(|s| s.lines().count()).unwrap_or(0);
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conventional_with_scope_and_breaking() {
        let (k, s, b, d) = parse_conventional("feat(api)!: novo endpoint", "");
        assert_eq!(k, "feat"); assert_eq!(s.as_deref(), Some("api"));
        assert!(b); assert_eq!(d, "novo endpoint");
    }
    #[test]
    fn conventional_breaking_footer_and_other() {
        assert!(parse_conventional("fix: x", "BREAKING CHANGE: y").2);
        assert_eq!(parse_conventional("ajuste qualquer", "").0, "other");
        assert_eq!(parse_conventional("wip: algo", "").0, "other");
    }
    #[test]
    fn pr_extraction() {
        assert_eq!(extract_pr("feat: x (#42)").as_deref(), Some("42"));
        assert_eq!(extract_pr("feat: x").as_deref(), None);
    }
    #[test]
    fn remote_urls() {
        assert_eq!(web_url_from_remote("git@github.com:Oda2/git-changelog.git").unwrap().0,
                   "https://github.com/Oda2/git-changelog");
        assert_eq!(web_url_from_remote("https://gitlab.com/grupo/proj.git").unwrap().1, Host::GitLab);
        assert!(web_url_from_remote("/caminho/local").is_none());
    }
    #[test]
    fn worktrees_parse() {
        let raw = "worktree /repo\nHEAD abcdef1234\nbranch refs/heads/main\n\nworktree /repo-wt\nHEAD 1234567abc\ndetached\nlocked motivo\n";
        let w = parse_worktrees(raw);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].branch.as_deref(), Some("main"));
        assert!(w[1].detached && w[1].locked);
    }
    #[test]
    fn log_parse_with_tags() {
        let raw = "abc123full\u{1f}abc123\u{1f}2026-12-25\u{1f}Renato\u{1f}feat: algo (#7)\u{1f}corpo\u{1f}HEAD -> main, tag: v1.0.0\u{1e}";
        let c = parse_log(raw);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].tags, vec!["v1.0.0"]);
        assert_eq!(c[0].pr.as_deref(), Some("7"));
    }
}
