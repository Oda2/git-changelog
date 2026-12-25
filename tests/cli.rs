use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> &'static str { env!("CARGO_BIN_EXE_git-changelog") }

fn temp_repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("git-changelog-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.email", "teste@exemplo.dev"]);
    git(&dir, &["config", "user.name", "Teste"]);
    git(&dir, &["remote", "add", "origin", "git@github.com:Oda2/git-changelog.git"]);
    dir
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn commit(dir: &Path, file: &str, content: &str, message: &str) {
    fs::write(dir.join(file), content).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(bin()).current_dir(dir).arg("--repo").arg(dir).args(args)
        .env("NO_COLOR", "1").output().unwrap()
}

fn stdout(out: &Output) -> String { String::from_utf8_lossy(&out.stdout).to_string() }

fn seeded(name: &str) -> PathBuf {
    let dir = temp_repo(name);
    commit(&dir, "a.txt", "1", "feat: primeira versão");
    git(&dir, &["tag", "v1.0.0"]);
    commit(&dir, "b.txt", "2", "feat(api): novo endpoint (#12)");
    commit(&dir, "c.txt", "3", "fix: corrige crash");
    git(&dir, &["tag", "v1.1.0"]);
    commit(&dir, "d.txt", "4", "docs: atualiza readme");
    dir
}

#[test]
fn default_writes_changelog_grouped_by_tags() {
    let dir = seeded("default");
    let out = run(&dir, &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let md = fs::read_to_string(dir.join("changelog.md")).unwrap();
    assert!(md.contains("## Não lançado"), "{md}");
    assert!(md.contains("## v1.1.0") && md.contains("## v1.0.0"), "{md}");
    assert!(md.contains("Novidades") && md.contains("Correções"), "{md}");
    assert!(md.contains("https://github.com/Oda2/git-changelog/commit/"), "{md}");
    assert!(md.contains("[#12](https://github.com/Oda2/git-changelog/pull/12)"), "{md}");
    assert!(md.contains("/compare/v1.0.0...v1.1.0"), "{md}");
}

#[test]
fn release_notes_only_that_tag() {
    let dir = seeded("release");
    let out = run(&dir, &["--release", "v1.1.0", "-o", "-", "-q"]);
    assert!(out.status.success());
    let md = stdout(&out);
    assert!(md.contains("novo endpoint") && md.contains("corrige crash"), "{md}");
    assert!(!md.contains("primeira versão") && !md.contains("atualiza readme"), "{md}");
}

#[test]
fn unreleased_and_json() {
    let dir = seeded("json");
    let out = run(&dir, &["--unreleased", "--format", "json", "-o", "-", "-q"]);
    assert!(out.status.success());
    let json = stdout(&out);
    assert!(json.contains("\"name\": \"Não lançado\""), "{json}");
    assert!(json.contains("\"type\": \"docs\""), "{json}");
    assert!(!json.contains("corrige crash"), "{json}");
}

#[test]
fn update_is_idempotent_and_check_works() {
    let dir = seeded("update");
    let file = dir.join("CHANGELOG.md");
    let path = file.to_str().unwrap();
    assert!(run(&dir, &["--release", "v1.1.0", "--update", path, "-q"]).status.success());
    let first = fs::read_to_string(&file).unwrap();
    assert!(run(&dir, &["--release", "v1.1.0", "--update", path, "-q"]).status.success());
    assert_eq!(first, fs::read_to_string(&file).unwrap());
    assert!(run(&dir, &["--release", "v1.1.0", "--update", path, "--check", "-q"]).status.success());
    fs::write(&file, "# Changelog\n").unwrap();
    assert_eq!(run(&dir, &["--release", "v1.1.0", "--update", path, "--check", "-q"]).status.code(), Some(1));
}

#[test]
fn doctor_reports_worktrees_and_dirty() {
    let dir = seeded("doctor");
    fs::write(dir.join("novo.txt"), "x").unwrap();
    let wt = dir.with_file_name(format!("{}-wt", dir.file_name().unwrap().to_str().unwrap()));
    let _ = fs::remove_dir_all(&wt);
    git(&dir, &["worktree", "add", "-q", "-b", "feature/x", wt.to_str().unwrap()]);
    let out = Command::new(bin()).arg("doctor").arg("--repo").arg(&dir).arg("--json").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let json = stdout(&out);
    assert!(json.contains("\"branch\": \"main\""), "{json}");
    assert!(json.contains("\"untracked\": 1"), "{json}");
    assert!(json.contains("\"latest_tag\": \"v1.1.0\""), "{json}");
    assert!(json.contains("feature/x"), "{json}");
    git(&dir, &["worktree", "remove", "--force", wt.to_str().unwrap()]);
}

#[test]
fn errors_are_friendly() {
    let dir = seeded("errors");
    let out = run(&dir, &["--release", "v9.9.9", "-q"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("não existe"));
    let out = Command::new(bin()).arg("--repo").arg("/tmp").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = Command::new(bin()).arg("--formato-errado").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}
