# latty (lazy tty)

Terminal + IDE + Git + notas + PDFs + tabelas em tiles, para Mac e Linux, em Rust. São seis repositórios, em
pastas lado a lado, que compilam juntos (o `Cargo.toml` daqui é o principal):
- `~/latty` (FeAlmassy/latty): janela, tiles, terminal, menu iniciar. `base/` é o que os seis dividem.
- `~/lacode` (FeAlmassy/lacode): editor, explorador, buscas, ajuda no código. A Lide antiga, em Neovim,
  está em `~/lacode/neovim` e o comando `lide` ainda a usa: não apague.
- `~/lagit` (FeAlmassy/lagit): o Git.
- `~/lanotes` (FeAlmassy/lanotes): as notas.
- `~/lapdf` (FeAlmassy/lapdf): os PDFs.
- `~/ladata` (FeAlmassy/ladata): as tabelas (CSV, Excel, Parquet, DuckDB) e o SQL.

Quem usa não programa: o Claude
escreve todo o código. Fale em português simples, sem jargão.

## Antes de começar
1. Leia `docs/ARQUITETURA.md` (principalmente "Armadilhas") e `docs/ROTEIRO.md`.
2. `docs/DECISOES.md` tem o que já foi decidido. Não reabra sem motivo.

## Comandos
- `cargo test --workspace`: as seis partes, em menos de 1 s depois de compilado
- `cargo test -p latty foto -- --ignored`: gera imagens em `target/fotos/`. Mexeu no visual, olhe as fotos.
- `cargo test -p latty ide_em_ -- --include-ignored`: a ajuda no código com os programas de verdade
  (`rust-analyzer`, `ty`, `clangd`). Mexeu em `lsp.rs`, `assist.rs` ou `edits.rs`, rode.
- `cargo clippy --workspace --all-targets`, e `cargo fmt` em cada uma das seis pastas, antes de commitar
- `bin/instalar`: compila e põe o `latty.app` em `~/Applications`, que é o que o Dock e o comando `latty`
  abrem. **Só `cargo build --release` não atualiza o app do usuário.**

## Ao terminar uma mudança
1. Testes passando.
2. **Sempre** atualize os documentos afetados (pedido do usuário) e ponha uma entrada em
   `docs/DIARIO.md`. Mudou arquivo, pasta, peça de fora, ou algo que uma receita usa: reveja o `docs/POR_DENTRO.md`, o manual que o
   usuário lê no app (`d` na tela de início). O teste `guia_completo` só cobra os arquivos, não o texto. Mexeu na lacode, no lagit, na lanotes, no lapdf ou no ladata, veja também o README de lá.
3. Commit em português e push na `main` **de cada repositório que mudou**. Tag (`v0.2.0`...) quando a mudança for notável.

## Regras
- As versões do `gpui*` andam juntas: atualizar uma é atualizar todas.
- As APIs mudam rápido. Leia o código em `~/.cargo/registry/src/` em vez de confiar na memória.
- Não copie código do editor do Zed: é GPL. O `gpui` e o `gpui-component` são Apache-2.0.
- Testes nunca apertam Enter no zsh real, para não sujar o histórico.
