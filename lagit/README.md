# lagit

O Git do [tpp](https://github.com/FeAlmassy/tpp), no teclado. A ideia é a do lazygit, mas próprio.

Não abre sozinho: é uma parte do tpp, aberta com `Cmd + G`.

| Tecla | Ação |
|---|---|
| `↑ ↓` | escolher o arquivo |
| `espaço` | marcar / desmarcar para o commit |
| `a` | marcar / desmarcar tudo |
| `c` | commit |
| `p` | enviar para o GitHub, na hora, sem perguntar |
| `b` | baixar (só avança; se houver commits dos dois lados, avisa) |
| `Enter` | abrir o arquivo na linha que mudou |
| `Shift + ↑ ↓` | rolar as mudanças |

Verde = marcado, vermelho = ainda não.

## Código
- `src/git.rs`: conversa com o programa `git`, sem tela
- `src/view.rs`: a tela

Precisa do tpp na pasta ao lado (`../tpp`). `cargo test` aqui roda só os testes do lagit.
As regras do projeto, as decisões e o diário ficam em `~/tpp/CLAUDE.md` e `~/tpp/docs/`.

## Falta
- [ ] Branches
- [ ] Histórico
- [ ] Descartar mudanças
- [ ] Stash
- [ ] Conflitos
