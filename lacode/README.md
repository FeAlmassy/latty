# Lide

**L**azy **IDE**. E "lide", em português, é luta, trabalho pesado.

É a parte de IDE do [tpp](https://github.com/FeAlmassy/tpp): editor sem modos, explorador de
arquivos e buscas. Feita em Rust.

Ela não abre sozinha: abra com `tpp <pasta>`. Os atalhos estão no README do tpp.

## Código
- `src/editor.rs`: o editor
- `src/explorer.rs`: o explorador de arquivos
- `src/search.rs`: a busca de texto no projeto (`Cmd + T`)
- `src/files.rs`: a lista de arquivos da busca (`Cmd + P`)
- `neovim/`: a [Lide antiga](neovim/README.md), em Neovim

Precisa do tpp na pasta ao lado (`../tpp`). `cargo test` aqui roda só os testes da Lide.
As regras do projeto, as decisões e o diário ficam em `~/tpp/CLAUDE.md` e `~/tpp/docs/`.
