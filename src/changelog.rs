use crate::git::{Commit, Host, RemoteInfo};

#[derive(Clone, Debug)]
pub struct Release {
    pub name: String,
    pub date: Option<String>,
    pub commits: Vec<Commit>,
    pub compare_from: Option<String>,
    pub compare_to: Option<String>,
}

pub const GROUPS: &[(&str, &str)] = &[
    ("feat", "✨ Novidades"),
    ("fix", "🐛 Correções"),
    ("perf", "⚡ Performance"),
    ("refactor", "♻️ Refatorações"),
    ("docs", "📚 Documentação"),
    ("test", "🧪 Testes"),
    ("build", "📦 Build"),
    ("ci", "🤖 CI"),
    ("chore", "🧹 Manutenção"),
    ("style", "🎨 Estilo"),
    ("revert", "⏪ Reversões"),
    ("other", "📌 Outros"),
];

/// Agrupa commits (mais novos primeiro) em releases pelas tags encontradas.
pub fn releases_from_history(commits: Vec<Commit>) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    let mut current = Release { name: "Não lançado".into(), date: None, commits: Vec::new(), compare_from: None, compare_to: None };
    for commit in commits {
        if let Some(tag) = commit.tags.first() {
            if !current.commits.is_empty() || current.name != "Não lançado" {
                releases.push(current);
            }
            current = Release {
                name: tag.clone(), date: Some(commit.date.clone()),
                commits: Vec::new(), compare_from: None, compare_to: Some(tag.clone()),
            };
        }
        current.commits.push(commit);
    }
    if !current.commits.is_empty() { releases.push(current); }
    // compare_from = tag seguinte (mais antiga) de cada release
    let names: Vec<Option<String>> = releases.iter()
        .map(|r| if r.name == "Não lançado" { None } else { Some(r.name.clone()) }).collect();
    for i in 0..releases.len() {
        if releases[i].compare_to.is_none() {
            releases[i].compare_to = Some("HEAD".into());
        }
        for name in names.iter().skip(i + 1) {
            if name.is_some() { releases[i].compare_from = name.clone(); break; }
        }
    }
    releases
}

pub struct RenderOpts<'a> {
    pub title: &'a str,
    pub remote: Option<&'a RemoteInfo>,
    pub links: bool,
    pub authors: bool,
}

fn commit_link(c: &Commit, opts: &RenderOpts) -> String {
    if opts.links {
        if let Some(r) = opts.remote {
            if let Some(web) = &r.web_url {
                let path = match r.host { Host::GitLab => "/-/commit/", _ => "/commit/" };
                return format!("[`{}`]({web}{path}{})", c.short, c.hash);
            }
        }
    }
    format!("`{}`", c.short)
}

fn pr_link(c: &Commit, opts: &RenderOpts) -> String {
    let Some(pr) = &c.pr else { return String::new() };
    if opts.links {
        if let Some(r) = opts.remote {
            if let Some(web) = &r.web_url {
                return match r.host {
                    Host::GitHub => format!(" ([#{pr}]({web}/pull/{pr}))"),
                    Host::GitLab => format!(" ([!{pr}]({web}/-/merge_requests/{pr}))"),
                    _ => format!(" (#{pr})"),
                };
            }
        }
    }
    format!(" (#{pr})")
}

fn compare_link(r: &Release, opts: &RenderOpts) -> Option<String> {
    if !opts.links { return None; }
    let remote = opts.remote?;
    let web = remote.web_url.as_ref()?;
    let from = r.compare_from.as_ref()?;
    let to = r.compare_to.as_ref()?;
    if from == to { return None; }
    Some(match remote.host {
        Host::GitLab => format!("{web}/-/compare/{from}...{to}"),
        _ => format!("{web}/compare/{from}...{to}"),
    })
}

fn entry_line(c: &Commit, opts: &RenderOpts) -> String {
    let scope = c.scope.as_ref().map(|s| format!("**{s}:** ")).unwrap_or_default();
    let breaking = if c.breaking { " ⚠️ **BREAKING**" } else { "" };
    let author = if opts.authors { format!(" — {}", c.author) } else { String::new() };
    format!("- {scope}{}{breaking}{} ({}){author}", c.description, pr_link(c, opts), commit_link(c, opts))
}

pub fn render_markdown(releases: &[Release], opts: &RenderOpts, heading_level: usize) -> String {
    let h = "#".repeat(heading_level.max(1));
    let mut out = String::new();
    if heading_level == 1 {
        out.push_str(&format!("# {}\n\n", opts.title));
    }
    if releases.iter().all(|r| r.commits.is_empty()) {
        out.push_str("_Nenhuma mudança encontrada no intervalo._\n");
        return out;
    }
    for release in releases {
        if release.commits.is_empty() { continue; }
        let date = release.date.as_ref().map(|d| format!(" — {d}")).unwrap_or_default();
        out.push_str(&format!("{h}# {}{date}\n\n", release.name));
        if let Some(url) = compare_link(release, opts) {
            out.push_str(&format!("[Comparar mudanças]({url})\n\n"));
        }
        let breaking: Vec<&Commit> = release.commits.iter().filter(|c| c.breaking).collect();
        if !breaking.is_empty() {
            out.push_str(&format!("{h}## ⚠️ Mudanças incompatíveis\n\n"));
            for c in &breaking { out.push_str(&entry_line(c, opts)); out.push('\n'); }
            out.push('\n');
        }
        for (kind, title) in GROUPS {
            let items: Vec<&Commit> = release.commits.iter().filter(|c| c.kind == *kind).collect();
            if items.is_empty() { continue; }
            out.push_str(&format!("{h}## {title}\n\n"));
            for c in items { out.push_str(&entry_line(c, opts)); out.push('\n'); }
            out.push('\n');
        }
    }
    out
}

pub fn render_text(releases: &[Release], opts: &RenderOpts) -> String {
    let mut out = format!("{}\n{}\n\n", opts.title, "=".repeat(opts.title.chars().count()));
    for release in releases {
        if release.commits.is_empty() { continue; }
        let date = release.date.as_ref().map(|d| format!(" — {d}")).unwrap_or_default();
        out.push_str(&format!("{}{date}\n", release.name));
        for (kind, title) in GROUPS {
            let items: Vec<&Commit> = release.commits.iter().filter(|c| c.kind == *kind).collect();
            if items.is_empty() { continue; }
            out.push_str(&format!("\n  {title}\n"));
            for c in items {
                let scope = c.scope.as_ref().map(|s| format!("{s}: ")).unwrap_or_default();
                out.push_str(&format!("  - {scope}{} ({})\n", c.description, c.short));
            }
        }
        out.push('\n');
    }
    out
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn json_opt(v: &Option<String>) -> String {
    match v { Some(s) => format!("\"{}\"", json_escape(s)), None => "null".into() }
}

pub fn render_json(releases: &[Release], title: &str) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!("  \"title\": \"{}\",\n  \"releases\": [\n", json_escape(title)));
    let visible: Vec<&Release> = releases.iter().filter(|r| !r.commits.is_empty()).collect();
    for (i, r) in visible.iter().enumerate() {
        out.push_str("    {\n");
        out.push_str(&format!("      \"name\": \"{}\",\n", json_escape(&r.name)));
        out.push_str(&format!("      \"date\": {},\n", json_opt(&r.date)));
        out.push_str(&format!("      \"compare_from\": {},\n", json_opt(&r.compare_from)));
        out.push_str(&format!("      \"compare_to\": {},\n", json_opt(&r.compare_to)));
        out.push_str("      \"commits\": [\n");
        for (j, c) in r.commits.iter().enumerate() {
            out.push_str("        {");
            out.push_str(&format!("\"hash\": \"{}\", ", json_escape(&c.hash)));
            out.push_str(&format!("\"short\": \"{}\", ", json_escape(&c.short)));
            out.push_str(&format!("\"date\": \"{}\", ", json_escape(&c.date)));
            out.push_str(&format!("\"author\": \"{}\", ", json_escape(&c.author)));
            out.push_str(&format!("\"type\": \"{}\", ", json_escape(&c.kind)));
            out.push_str(&format!("\"scope\": {}, ", json_opt(&c.scope)));
            out.push_str(&format!("\"breaking\": {}, ", c.breaking));
            out.push_str(&format!("\"description\": \"{}\", ", json_escape(&c.description)));
            out.push_str(&format!("\"subject\": \"{}\", ", json_escape(&c.subject)));
            out.push_str(&format!("\"pr\": {}}}", json_opt(&c.pr)));
            if j + 1 < r.commits.len() { out.push(','); }
            out.push('\n');
        }
        out.push_str("      ]\n    }");
        if i + 1 < visible.len() { out.push(','); }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");
    out
}

/// Insere/atualiza uma seção delimitada por marcador, sem duplicar em re-execuções.
pub fn upsert_section(existing: &str, marker: &str, section: &str, default_header: &str) -> String {
    let begin = format!("<!-- git-changelog:{marker} -->");
    let end = format!("<!-- /git-changelog:{marker} -->");
    let block = format!("{begin}\n{}\n{end}\n", section.trim_end());
    if let Some(start) = existing.find(&begin) {
        if let Some(rel_end) = existing[start..].find(&end) {
            let stop = start + rel_end + end.len();
            let mut out = String::new();
            out.push_str(&existing[..start]);
            out.push_str(block.trim_end());
            out.push_str(&existing[stop..]);
            if !out.ends_with('\n') { out.push('\n'); }
            return out;
        }
    }
    if existing.trim().is_empty() {
        return format!("{default_header}\n\n{block}");
    }
    // Insere depois do primeiro título "# ..." (e linhas em branco seguintes).
    let mut insert_at = 0;
    for line in existing.split_inclusive('\n') {
        insert_at += line.len();
        if line.starts_with("# ") { break; }
        if !line.trim().is_empty() { insert_at = 0; break; }
    }
    let mut out = String::new();
    out.push_str(&existing[..insert_at]);
    if insert_at > 0 && !out.ends_with("\n\n") { out.push('\n'); }
    out.push_str(&block);
    out.push('\n');
    out.push_str(existing[insert_at..].trim_start_matches('\n'));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Commit;

    fn commit(kind: &str, desc: &str, tag: Option<&str>) -> Commit {
        Commit { hash: "abc123full".into(), short: "abc123".into(), date: "2026-12-25".into(),
            author: "Renato".into(), subject: desc.into(), kind: kind.into(),
            description: desc.into(), tags: tag.map(|t| vec![t.to_string()]).unwrap_or_default(),
            ..Default::default() }
    }

    #[test]
    fn history_grouping() {
        let releases = releases_from_history(vec![
            commit("feat", "novo", None),
            commit("fix", "correção", Some("v1.0.0")),
            commit("docs", "readme", None),
        ]);
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].name, "Não lançado");
        assert_eq!(releases[1].name, "v1.0.0");
        assert_eq!(releases[0].compare_from.as_deref(), Some("v1.0.0"));
    }

    #[test]
    fn markdown_groups_and_json() {
        let releases = vec![Release { name: "v1.0.0".into(), date: Some("2026-12-25".into()),
            commits: vec![commit("feat", "algo", None), commit("fix", "outro", None)],
            compare_from: None, compare_to: None }];
        let opts = RenderOpts { title: "Changelog", remote: None, links: false, authors: false };
        let md = render_markdown(&releases, &opts, 1);
        assert!(md.contains("## v1.0.0") && md.contains("Novidades") && md.contains("Correções"));
        let json = render_json(&releases, "Changelog");
        assert!(json.contains("\"type\": \"feat\""));
    }

    #[test]
    fn upsert_does_not_duplicate() {
        let once = upsert_section("", "v1.0.0", "## v1.0.0\n\n- a\n", "# Changelog");
        let twice = upsert_section(&once, "v1.0.0", "## v1.0.0\n\n- b\n", "# Changelog");
        assert_eq!(twice.matches("<!-- git-changelog:v1.0.0 -->").count(), 1);
        assert!(twice.contains("- b") && !twice.contains("- a"));
        let with_other = upsert_section(&twice, "v1.1.0", "## v1.1.0\n\n- c\n", "# Changelog");
        assert!(with_other.find("v1.1.0").unwrap() < with_other.find("## v1.0.0").unwrap());
    }
}
