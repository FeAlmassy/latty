# latty (lazy tty)

Terminal + IDE + Git + notas + PDFs + tabelas em tiles, para Mac e Linux, em Rust. Um repositório só, público, com seis partes
que compilam juntas:
- raiz (`src/`): janela, tiles, terminal, menu iniciar. `base/` é o que as seis dividem.
- `lacode/`: editor, explorador, buscas, ajuda no código.
- `lagit/`: o Git.
- `lanotes/`: as notas.
- `lapdf/`: os PDFs e as imagens.
- `ladata/`: as tabelas (CSV, Excel, Parquet, DuckDB) e o SQL.

**O repositório é público.** `docs/DIARIO.md` e `docs/DECISOES.md` são particulares: estão no `.gitignore`, só existem no computador
do usuário, e nunca vão para o GitHub daqui. Não cite conversas nem dados pessoais em commits, código ou documentos públicos.

Quem usa não programa: o Claude
escreve todo o código. Fale em português simples, sem jargão.

## Antes de começar
1. Leia `docs/ARQUITETURA.md` (principalmente "Armadilhas") e `docs/ROTEIRO.md`.
2. `docs/DECISOES.md`, se existir, tem o que já foi decidido. Não reabra sem motivo.

## Comandos
- `cargo test --workspace`: as seis partes, em menos de 1 s depois de compilado
- `cargo test -p latty foto -- --ignored`: gera imagens em `target/fotos/`. Mexeu no visual, olhe as fotos.
- `cargo test -p latty ide_em_ -- --include-ignored`: a ajuda no código com os programas de verdade
  (`rust-analyzer`, `ty`, `clangd`). Mexeu em `lsp.rs`, `assist.rs` ou `edits.rs`, rode.
- `cargo clippy --workspace --all-targets`, e `cargo fmt --all`, antes de commitar
- `bin/instalar`: compila e põe o `latty.app` em `~/Applications`, que é o que o Dock e o comando `latty`
  abrem. **Só `cargo build --release` não atualiza o app do usuário.**

## Ao terminar uma mudança
1. Testes passando.
2. **Sempre** atualize os documentos afetados (pedido do usuário) e ponha uma entrada em
   `docs/DIARIO.md` (particular) e, se saiu versão nova, no `NOVIDADES.md` (público). Mudou arquivo, pasta, peça de fora, ou algo que uma receita usa: reveja o `docs/POR_DENTRO.md`, o manual que o
   usuário lê no app (`d` na tela de início). O teste `guia_completo` só cobra os arquivos, não o texto. Mexeu na lacode, no lagit, na lanotes, no lapdf ou no ladata, veja também o README da pasta.
3. Commit em português e push na `main`. Tag (`v0.2.0`...) quando a mudança for notável.
4. Saiu tag nova? O GitHub monta o app para os dois tipos de Mac (`.github/workflows/montar.yml`, uns 20 minutos ou mais, conforme a
   fila) e o põe na página da versão. Depois, atualize a receita do brew, em `FeAlmassy/homebrew-latty`: `version`, e os dois `url` e
   `sha256` no `Formula/latty.rb` (`gh release view <tag> --json assets` mostra os sha256). Sem isso, quem usa o brew não recebe a
   versão. Se faltou Mac no GitHub: `gh run rerun <número> --failed`.

## Regras
- As versões do `gpui*` andam juntas: atualizar uma é atualizar todas.
- As APIs mudam rápido. Leia o código em `~/.cargo/registry/src/` em vez de confiar na memória.
- Não copie código do editor do Zed: é GPL. O `gpui` e o `gpui-component` são Apache-2.0.
- Testes nunca apertam Enter no zsh real, para não sujar o histórico.
