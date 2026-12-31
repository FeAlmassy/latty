# lagit

O Git do [tpp](https://github.com/FeAlmassy/tpp), no teclado. A ideia é a do lazygit, mas próprio.

Não abre sozinho: é uma parte do tpp, aberta com `Cmd + G`.

São três abas: `1` mudanças, `2` branches, `3` histórico. `← →` também muda de aba.

**Em todas:** `↑ ↓` escolhe, `Shift + ↑ ↓` rola o detalhe, `p` envia para o GitHub (na hora, sem
perguntar), `b` baixa (só avança; se houver commits dos dois lados, avisa).

**Branches:** `Enter` troca, `n` cria a partir da atual, `d` apaga (só se nenhum commit se perder).

**Histórico:** os últimos 500 commits. Laranja = ainda não enviado.

**Mudanças:**

| Tecla | Ação |
|---|---|
| `espaço` | marcar / desmarcar para o commit |
| `a` | marcar / desmarcar tudo |
| `c` | commit |
| `Enter` | abrir o arquivo na linha que mudou |

Verde = marcado, vermelho = ainda não.

## Código
- `src/git.rs`: conversa com o programa `git`, sem tela
- `src/view.rs`: a tela

Precisa do tpp na pasta ao lado (`../tpp`). `cargo test` aqui roda só os testes do lagit.
As regras do projeto, as decisões e o diário ficam em `~/tpp/CLAUDE.md` e `~/tpp/docs/`.

## Falta
- [ ] Juntar branches (merge)
- [ ] Descartar mudanças
- [ ] Stash
- [ ] Conflitos
