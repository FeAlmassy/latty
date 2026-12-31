# tpp (terminal plus plus)

Terminal + IDE + Git em tiles, para Mac e Linux, em Rust. **tpp** é o app; **Lide** é a
parte de IDE dentro dele (editor e explorador). A Lide antiga, em Neovim, fica em `~/lide`. Quem usa não programa: o Claude
escreve todo o código. Fale em português simples, sem jargão.

## Antes de começar
1. Leia `docs/ARQUITETURA.md` (principalmente "Armadilhas") e `docs/ROTEIRO.md`.
2. `docs/DECISOES.md` tem o que já foi decidido. Não reabra sem motivo.

## Comandos
- `cargo test`: tudo, em menos de 1 s depois de compilado
- `cargo test foto -- --ignored`: gera imagens em `target/fotos/`. Mexeu no visual, olhe as fotos.
- `cargo clippy --all-targets` e `cargo fmt` antes de commitar
- `cargo build --release`: é o que o comando `tpp` abre

## Ao terminar uma mudança
1. Testes passando.
2. Atualize os documentos afetados e ponha uma entrada em `docs/DIARIO.md`.
3. Commit em português e push na `main`. Tag (`v0.2.0`...) quando a mudança for notável.

## Regras
- As versões do `gpui*` andam juntas: atualizar uma é atualizar todas.
- As APIs mudam rápido. Leia o código em `~/.cargo/registry/src/` em vez de confiar na memória.
- Não copie código do editor do Zed: é GPL. O `gpui` e o `gpui-component` são Apache-2.0.
- Testes nunca apertam Enter no zsh real, para não sujar o histórico.
