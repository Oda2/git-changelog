# git-changelog

> Changelog bonito e robusto a partir do histórico git — terminal amigável
> para pessoas, saída determinística para pipelines.

[![License](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)

Um CLI em Rust, **sem dependências**, que gera o changelog de qualquer
repositório git: agrupa por tags e por tipo de commit
([Conventional Commits](https://www.conventionalcommits.org/)), cria links
de commit/PR/comparação a partir do remote e funciona igual no terminal,
numa pipeline do GitHub Actions/GitLab CI ou como entrada JSON para outra
ferramenta.

## Instalação

```bash
cargo install --git https://github.com/Oda2/git-changelog
# ou baixe o binário na página de Releases e coloque no PATH
```

## Uso rápido

```bash
git-changelog                                   # histórico completo → changelog.md
git-changelog --release v1.2.0 -o notes.md      # notas só da tag v1.2.0
git-changelog --unreleased -o -                 # prévia do que vem, no stdout
git-changelog --unreleased --update CHANGELOG.md
git-changelog v1.0.0..HEAD --format json -o -   # JSON para outra ferramenta
git-changelog doctor                            # diagnóstico do repositório
git-changelog -i                                # modo interativo
```

Sem argumentos, o comportamento antigo continua: gera `changelog.md` no
diretório atual — agora agrupado por release e tipo, com links.

## O que sai

```markdown
# Changelog

## v1.1.0 — 2026-12-25

[Comparar mudanças](https://github.com/voce/projeto/compare/v1.0.0...v1.1.0)

### ✨ Novidades

- **api:** novo endpoint ([#12](https://github.com/voce/projeto/pull/12)) ([`abc1234`](https://github.com/voce/projeto/commit/abc1234…))

### 🐛 Correções

- corrige crash ([`def5678`](https://github.com/voce/projeto/commit/def5678…))
```

- Tipos reconhecidos: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`,
  `build`, `ci`, `chore`, `style`, `revert` (com escopo opcional);
  o resto cai em "Outros". `!` ou rodapé `BREAKING CHANGE:` ganha seção
  própria de mudanças incompatíveis.
- Links inferidos do remote (`origin`): GitHub, GitLab e Bitbucket,
  via SSH ou HTTPS. `--repo-url` força, `--no-links` desliga.
- Formatos: `markdown` (padrão), `json` (estruturado, para pipelines e
  ferramentas) e `text`.

## Intervalos

| Modo | Comando |
|---|---|
| Histórico completo por tags | `git-changelog` |
| Notas de uma release | `git-changelog --release v1.2.0` |
| Desde a última tag | `git-changelog --unreleased` |
| Intervalo livre | `git-changelog v1.0.0..HEAD` ou `--from v1.0.0 --to HEAD` |

## Manter um CHANGELOG.md

```bash
git-changelog --release v1.2.0 --update CHANGELOG.md   # insere/atualiza a seção
git-changelog --release v1.2.0 --update CHANGELOG.md --check  # CI: falha se desatualizado
```

Cada seção é delimitada por um marcador invisível
(`<!-- git-changelog:v1.2.0 -->`), então rodar de novo **atualiza** a seção
em vez de duplicar.

## Pipeline: publicar na tag

Exemplos prontos em [`docs/examples/`](docs/examples/) — ou peça ao próprio
CLI: `git-changelog example github-actions`.

GitHub Actions (resumo): checkout com `fetch-depth: 0`, gere as notas com
`--release "${{ github.ref_name }}"` e publique com
`gh release create --notes-file`. GitLab CI: `GIT_DEPTH: "0"` e o mesmo
comando gerando o artefato. Em CI não há prompts nem cores, a saída é
determinística e os códigos de saída são `0` ok, `1` erro/`--check`
desatualizado, `2` uso incorreto.

> ⚠️ Clone raso gera changelog incompleto: a ferramenta avisa, mas a
> correção é buscar o histórico completo (`fetch-depth: 0`).

## Doctor: diagnóstico do repositório

```bash
git-changelog doctor          # leitura humana
git-changelog doctor --json   # para scripts
```

Mostra branch (incl. HEAD detached), working tree
(staged/modificados/não rastreados/conflitos), upstream com ahead/behind,
remotes, última tag e quantos commits vieram depois dela, clone shallow,
stash e **todas as worktrees** — caminho, branch/detached, locked e
prunable — com sugestões do próximo comando.

## Terminal amigável

Em terminal interativo: cabeçalho, progresso, resumo (releases, commits,
breaking) e cores. Em pipe/CI: silêncio no stdout, sem cores
(`--color`, `--no-color` e `NO_COLOR` são respeitados), `--quiet` para
só erros e `-i` para escolher intervalo/formato/saída respondendo
perguntas. Erros explicam o problema e a correção provável.

## Desenvolvimento

```bash
cargo test            # unitários + integração com repositórios git reais
cargo build --release
```

## Licença

MIT — veja [LICENSE](LICENSE).
