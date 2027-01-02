# lacode

**La**zy + **code**. Até a v0.8.1 se chamava Lide (lazy IDE), nome que continua na versão antiga, em Neovim.

É a parte de IDE do [latty](https://github.com/FeAlmassy/latty): editor sem modos, explorador de
arquivos, buscas, notebooks Python e ajuda no código (Rust, Python e C/C++). Feita em Rust.

Ela abre dentro do latty: num terminal dele, `lacode .` abre o explorador já nessa pasta, com as outras à mão, e `lacode arquivo` abre o arquivo. Os atalhos estão no README do latty.

## Código
- `src/editor.rs`: o editor
- `src/before.rs`: como um trecho era no último commit, aberto acima dele
- `src/reading.rs`: o modo leitura dos arquivos Markdown
- `src/changes.rs`: as marcas ao lado da linha, com o que mudou desde o último commit
- `src/explorer.rs`: o explorador de arquivos (pasta laranja com um galho = raiz de um repositório; os desenhos estão em `assets/`; as linhas à esquerda ligam o que há dentro dele, uma cor por profundidade)
- `src/search.rs`: a busca de texto no projeto (`Cmd + T`)
- `src/files.rs`: a lista de arquivos da busca (`Cmd + P`)
- `src/lsp.rs`: a conversa com o programa que entende cada linguagem
- `src/servers.rs`: qual programa usar, em que pasta e onde achá-lo
- `src/assist.rs`: sugestões, definição, renomear e consertos no editor
- `src/edits.rs`: posições e mudanças no texto
- `src/notebook/`: notebooks Python (`.ipynb`). `mod.rs` é o tile, `ipynb.rs` o arquivo, `output.rs` os
  resultados na tela, `kernel.rs` liga o Python, e `kernel.py` é o que roda as células dentro dele
- `src/run.rs`: como rodar cada tipo de arquivo
- `neovim/`: a [Lide antiga](neovim/README.md), em Neovim

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes da lacode.
As regras do projeto, as decisões e o diário ficam em `~/latty/CLAUDE.md` e `~/latty/docs/`.
