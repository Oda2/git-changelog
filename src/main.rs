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
    eprintln!("✖ {msg}\n  Rode `git-changelog --help` para ver o uso.");
    std::process::exit(2);
}

fn take_value(args: &[String], i: &mut usize, flag: &str) -> String {
    if let Some((_, v)) = args[*i].split_once('=') {
        if !v.is_empty() { return v.to_string(); }
    }
    *i += 1;
    match args.get(*i) {
        Some(v) => v.clone(),
        None => usage_error(&format!("a opção {flag} precisa de um valor")),
    }
}

fn parse_format(v: &str) -> Format {
    match v {
        "markdown" | "md" => Format::Markdown,
        "json" => Format::Json,
        "text" | "txt" => Format::Text,
        other => usage_error(&format!("formato desconhecido '{other}' (use markdown, json ou text)")),
    }
}

fn parse_color(v: &str) -> ColorMode {
    match v {
        "auto" => ColorMode::Auto,
        "always" => ColorMode::Always,
        "never" => ColorMode::Never,
        other => usage_error(&format!("--color desconhecido '{other}' (use auto, always ou never)")),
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
                other => usage_error(&format!("opção desconhecida para doctor: {other}")),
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
                else { usage_error(&format!("argumento inesperado '{other}' (intervalo usa o formato A..B)")); }
            }
            other => usage_error(&format!("opção desconhecida: {other}")),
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
git-changelog — changelog bonito e robusto a partir do histórico git

USO
  git-changelog [generate] [opções]     Gera o changelog (padrão)
  git-changelog doctor [--json]         Diagnóstico do repositório
  git-changelog example github-actions  Exemplo de pipeline de release
  git-changelog example gitlab-ci       Exemplo de pipeline GitLab CI

EXEMPLOS
  git-changelog                                  # histórico completo → changelog.md
  git-changelog --release v1.2.0 -o notes.md     # notas da tag (ideal p/ pipeline)
  git-changelog --unreleased --update CHANGELOG.md
  git-changelog v1.0.0..HEAD --format json -o -  # JSON no stdout p/ outra ferramenta
  git-changelog doctor                           # branch, dirty, worktrees, tags…

Sem argumentos em terminal, mostra um resumo amigável; em pipe/CI a saída
é determinística, sem cores nem prompts. Detalhes: git-changelog generate --help
";

const GENERATE_HELP: &str = "\
git-changelog generate — gera o changelog

INTERVALO (escolha um; padrão: histórico completo agrupado por tags)
  --release <tag>      Da tag anterior até <tag> (notas de release p/ pipeline)
  --unreleased         Da última tag até HEAD
  --from <ref> --to <ref>
  --range <A..B>       Ou posicional: git-changelog A..B

SAÍDA
  -o, --output <arq>   Arquivo de saída ('-' = stdout; padrão: changelog.md)
  -f, --format <fmt>   markdown (padrão) | json | text
  --update <arq>       Insere/atualiza a seção no CHANGELOG sem duplicar
  --check              Não escreve; sai com código 1 se o arquivo mudaria
  --title <texto>      Título do documento (padrão: Changelog)
  --repo-url <url>     URL web do repo p/ links (padrão: inferida do remote)
  --no-links           Sem links de commit/PR/comparação
  --authors            Inclui o autor de cada commit
  --include-merges     Inclui merge commits (padrão: fora)

GERAL
  --repo <caminho>     Repositório (padrão: diretório atual)
  -i, --interactive    Pergunta intervalo/formato/saída no terminal
  -q, --quiet          Sem o resumo amigável (só erros)
  --color <modo>       auto (padrão) | always | never  (respeita NO_COLOR)

CÓDIGOS DE SAÍDA: 0 ok · 1 erro ou --check desatualizado · 2 uso incorreto
";

const DOCTOR_HELP: &str = "\
git-changelog doctor — diagnóstico do repositório

Mostra branch/HEAD (incl. detached), arquivos staged/modificados/não
rastreados/conflitos, upstream (ahead/behind), remotes, tags, commits
desde a última tag, clone shallow, stash e todas as worktrees
(branch, detached, locked, prunable) com avisos do que merece atenção.

  --repo <caminho>   Repositório (padrão: diretório atual)
  --json             Saída JSON para scripts/pipelines
  -q, --quiet        Sem enfeites
  --color <modo>     auto | always | never
";

const GITHUB_EXAMPLE: &str = r#"# .github/workflows/release.yml — gera as notas da tag e publica na Release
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
          fetch-depth: 0 # histórico e tags completos (obrigatório)
      # Baixe o binário da release do git-changelog ou compile:
      #   cargo install --git https://github.com/Oda2/git-changelog
      - name: Gerar notas da versão
        run: git-changelog generate --release "${{ github.ref_name }}" --output release-notes.md --quiet
      - name: Publicar GitHub Release
        env:
          GH_TOKEN: ${{ github.token }}
        run: gh release create "${{ github.ref_name }}" --title "${{ github.ref_name }}" --notes-file release-notes.md
"#;

const GITLAB_EXAMPLE: &str = r#"# .gitlab-ci.yml — gera o changelog da tag e publica como artefato/release
release-notes:
  stage: release
  image: rust:latest
  variables:
    GIT_DEPTH: "0" # histórico completo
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
        eprintln!("⚠ --interactive precisa de um terminal; seguindo com as opções passadas.");
        return;
    }
    let mode = prompt("Intervalo: 1=histórico 2=release 3=não lançado 4=personalizado", "1");
    match mode.as_str() {
        "2" => o.release = Some(prompt("Tag da release", "v0.1.0")),
        "3" => o.unreleased = true,
        "4" => {
            o.from = Some(prompt("De (ref)", ""));
            o.to = prompt("Até (ref)", "HEAD");
            if o.from.as_deref() == Some("") { o.from = None; }
        }
        _ => {}
    }
    o.format = parse_format(&prompt("Formato (markdown/json/text)", "markdown"));
    o.output = Some(prompt("Arquivo de saída (- = stdout)", "changelog.md"));
}

fn previous_tag(repo: &Path, tag: &str) -> Option<String> {
    git_ok(repo, &["describe", "--tags", "--abbrev=0", &format!("{tag}^")])
}

fn collect_releases(repo: &Path, o: &GenerateOpts, ui: &Ui) -> Result<Vec<Release>, String> {
    if let Some(tag) = &o.release {
        git_cmd(repo, &["rev-parse", "--verify", &format!("refs/tags/{tag}")])
            .map_err(|_| format!("a tag '{tag}' não existe neste repositório.\n  Dica: `git tag --list` mostra as tags; em CI use fetch-depth: 0."))?;
        let prev = previous_tag(repo, tag);
        let range = match &prev {
            Some(p) => format!("{p}..{tag}"),
            None => tag.clone(),
        };
        ui.step(&format!("release {tag} ({})", prev.as_deref().map(|p| format!("desde {p}")).unwrap_or_else(|| "desde o início".into())));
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
        ui.step(&format!("não lançado ({})", latest.as_deref().map(|t| format!("desde {t}")).unwrap_or_else(|| "sem tags ainda".into())));
        let commits = log_commits(repo, &range, o.include_merges).map_err(|e| e.0)?;
        return Ok(vec![Release { name: "Não lançado".into(), date: None, commits, compare_from: latest, compare_to: Some("HEAD".into()) }]);
    }
    if let Some(range) = &o.range {
        ui.step(&format!("intervalo {range}"));
        let commits = log_commits(repo, range, o.include_merges).map_err(|e| e.0)?;
        let to = range.rsplit("..").next().unwrap_or("HEAD").to_string();
        let from = range.split("..").next().filter(|s| !s.is_empty()).map(|s| s.to_string());
        return Ok(vec![Release { name: to.clone(), date: None, commits, compare_from: from, compare_to: Some(to) }]);
    }
    if let Some(from) = &o.from {
        let range = format!("{from}..{}", o.to);
        ui.step(&format!("intervalo {range}"));
        let commits = log_commits(repo, &range, o.include_merges).map_err(|e| e.0)?;
        return Ok(vec![Release { name: o.to.clone(), date: None, commits, compare_from: Some(from.clone()), compare_to: Some(o.to.clone()) }]);
    }
    ui.step("histórico completo, agrupado por tags");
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
    ui.header("changelog a partir do histórico git");
    if o.interactive { interactive(&mut o); }

    let repo = match repo_root(&o.repo) {
        Ok(r) => r,
        Err(e) => { eprintln!("  {} {}", ui.bad("✖"), e.0); return 1; }
    };
    ui.field("repositório", &repo.display().to_string());

    if git_ok(&repo, &["rev-parse", "--is-shallow-repository"]).as_deref() == Some("true") {
        ui.warning("clone shallow: o changelog pode ficar incompleto (em CI use fetch-depth: 0)");
    }

    let releases = match collect_releases(&repo, &o, &ui) {
        Ok(r) => r,
        Err(e) => { eprintln!("  {} {e}", ui.bad("✖")); return 1; }
    };
    let total: usize = releases.iter().map(|r| r.commits.len()).sum();
    let breaking: usize = releases.iter().flat_map(|r| &r.commits).filter(|c| c.breaking).count();
    let remote = resolve_remote(&repo, &o);
    if o.links && remote.as_ref().and_then(|r| r.web_url.as_ref()).is_none() {
        ui.warning("sem remote reconhecível: links de commit/PR desativados (use --repo-url)");
    }
    let opts = RenderOpts { title: &o.title, remote: remote.as_ref(), links: o.links, authors: o.authors };

    if let Some(path) = &o.update {
        if o.format != Format::Markdown {
            eprintln!("  {} --update só faz sentido com --format markdown", ui.bad("✖"));
            return 2;
        }
        let marker = releases.first().map(|r| r.name.clone()).unwrap_or_else(|| "unreleased".into());
        let section = render_markdown(&releases, &opts, 2);
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        let updated = upsert_section(&existing, &marker, &section, &format!("# {}", o.title));
        if o.check {
            if updated == existing {
                ui.ok(&format!("{path} já está atualizado"));
                return 0;
            }
            eprintln!("  {} {path} está desatualizado (rode sem --check para atualizar)", ui.bad("✖"));
            return 1;
        }
        if let Err(e) = std::fs::write(path, &updated) {
            eprintln!("  {} não consegui escrever {path}: {e}", ui.bad("✖"));
            return 1;
        }
        ui.ok(&format!("seção '{marker}' atualizada em {path} ({total} commits)"));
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
            ui.ok(&format!("{output} já está atualizado"));
            return 0;
        }
        eprintln!("  {} {output} está desatualizado (rode sem --check para gerar)", ui.bad("✖"));
        return 1;
    }
    if output == "-" {
        print!("{content}");
        let _ = std::io::stdout().flush();
    } else {
        if let Some(parent) = Path::new(&output).parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    eprintln!("  {} não consegui criar {}: {e}", ui.bad("✖"), parent.display());
                    return 1;
                }
            }
        }
        if let Err(e) = std::fs::write(&output, &content) {
            eprintln!("  {} não consegui escrever {output}: {e}", ui.bad("✖"));
            return 1;
        }
        ui.ok(&format!("{output} gerado"));
    }
    if !o.quiet {
        ui.field("releases", &releases.iter().filter(|r| !r.commits.is_empty()).count().to_string());
        ui.field("commits", &total.to_string());
        if breaking > 0 { ui.field("breaking", &breaking.to_string()); }
        if total == 0 { ui.warning("nenhum commit no intervalo — confira refs/tags (fetch-depth: 0 em CI)"); }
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
    ui.header("diagnóstico do repositório");
    ui.field("raiz", &d.root);
    ui.field("git", &d.git_version);
    match &d.branch {
        Some(b) => ui.field("branch", b),
        None => ui.field("branch", &format!("{} (HEAD detached)", ui.warn("—"))),
    }
    ui.field("HEAD", &format!("{} {}", d.head, ui.dim(&d.head_subject)));
    let dirty = d.staged + d.unstaged + d.untracked;
    if dirty == 0 && d.conflicts == 0 {
        ui.field("working tree", &ui.good("limpa ✔"));
    } else {
        ui.field("working tree", &format!("{} staged · {} modificados · {} não rastreados{}",
            d.staged, d.unstaged, d.untracked,
            if d.conflicts > 0 { format!(" · {} em conflito", d.conflicts) } else { String::new() }));
    }
    match &d.upstream {
        Some(up) => ui.field("upstream", &format!("{up} (↑{} ↓{})", d.ahead, d.behind)),
        None => ui.field("upstream", &ui.dim("nenhum configurado")),
    }
    if d.remotes.is_empty() {
        ui.field("remotes", &ui.dim("nenhum"));
    } else {
        for r in &d.remotes {
            ui.field("remote", &format!("{} → {}", r.name, r.web_url.as_deref().unwrap_or(&r.url)));
        }
    }
    match (&d.latest_tag, d.commits_since_tag) {
        (Some(tag), Some(0)) => ui.field("última tag", &format!("{tag} (HEAD está nela)")),
        (Some(tag), Some(n)) => ui.field("última tag", &format!("{tag} (+{n} commits desde ela)")),
        (Some(tag), None) => ui.field("última tag", tag),
        _ => ui.field("última tag", &ui.dim("nenhuma — o changelog sai como 'Não lançado'")),
    }
    ui.field("tags", &d.tags.len().to_string());
    if d.shallow { ui.warning("clone shallow: histórico parcial (fetch-depth: 0 em CI)"); }
    if d.stash_count > 0 { ui.field("stash", &format!("{} entrada(s)", d.stash_count)); }

    ui.section(&format!("Worktrees ({})", d.worktrees.len()));
    if d.worktrees.len() <= 1 {
        ui.step("só a principal — nenhuma worktree extra");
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

    ui.section("Sugestões");
    if let Some(tag) = &d.latest_tag {
        if d.commits_since_tag == Some(0) {
            ui.step(&format!("notas desta release:  git-changelog --release {tag} -o release-notes.md"));
        } else {
            ui.step("prévia do que vem:   git-changelog --unreleased -o -");
        }
    } else {
        ui.step("crie a primeira tag e gere:  git-changelog --release <tag> -o release-notes.md");
    }
    ui.step("pipeline de exemplo:  git-changelog example github-actions");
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
                other => usage_error(&format!("exemplo desconhecido '{other}' (use github-actions ou gitlab-ci)")),
            }
            0
        }
        Action::Help(topic) => { print_help(topic.as_deref()); 0 }
        Action::Version => { println!("git-changelog {VERSION}"); 0 }
    };
    std::process::exit(code);
}
