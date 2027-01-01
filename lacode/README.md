# Lide

**L**azy **IDE**. E "lide", em português, é luta, trabalho pesado.

É a parte de IDE do [tpp](https://github.com/FeAlmassy/tpp): editor sem modos, explorador de
arquivos, buscas e ajuda no código (Rust, Python e C/C++). Feita em Rust.

Ela não abre sozinha: abra com `tpp <pasta>`. Os atalhos estão no README do tpp.

## Código
- `src/editor.rs`: o editor
- `src/explorer.rs`: o explorador de arquivos
- `src/search.rs`: a busca de texto no projeto (`Cmd + T`)
- `src/files.rs`: a lista de arquivos da busca (`Cmd + P`)
- `src/lsp.rs`: a conversa com o programa que entende cada linguagem
- `src/servers.rs`: qual programa usar, em que pasta e onde achá-lo
- `src/assist.rs`: sugestões, definição, renomear e consertos no editor
- `src/edits.rs`: posições e mudanças no texto
- `src/run.rs`: como rodar cada tipo de arquivo
- `neovim/`: a [Lide antiga](neovim/README.md), em Neovim

Precisa do tpp na pasta ao lado (`../tpp`). `cargo test` aqui roda só os testes da Lide.
As regras do projeto, as decisões e o diário ficam em `~/tpp/CLAUDE.md` e `~/tpp/docs/`.
