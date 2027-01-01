# lagit

O Git do [latty](https://github.com/FeAlmassy/latty), no teclado. A ideia é a do lazygit, mas próprio.

Não abre sozinho: é uma parte do latty, aberta com `Cmd + G`.

São três abas: `1` mudanças, `2` branches, `3` histórico. `← →` também muda de aba.

**Em todas:** `↑ ↓` escolhe, `Shift + ↑ ↓` rola o detalhe, `p` envia para o GitHub (na hora, sem
perguntar), `b` baixa (só avança; se houver commits dos dois lados, avisa).

**Branches:** `Enter` troca, `n` cria a partir da atual, `m` junta a escolhida na atual e `d` apaga
(só se nenhum commit se perder). Para juntar, tudo precisa estar em commits; se der conflito, a
junção é desfeita e ele mostra os arquivos.

**Histórico:** os últimos 500 commits. Laranja = ainda não enviado.

**Mudanças:**

| Tecla | Ação |
|---|---|
| `espaço` | marcar / desmarcar para o commit |
| `a` | marcar / desmarcar tudo |
| `d` | descartar: o arquivo volta ao último commit e a versão atual vai para a Lixeira |
| `c` | commit |
| `Enter` | abrir o arquivo na linha que mudou |

Verde = marcado, vermelho = ainda não.

## Código
- `src/git.rs`: conversa com o programa `git`, sem tela
- `src/view.rs`: a tela

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes do lagit.
As regras do projeto, as decisões e o diário ficam em `~/latty/CLAUDE.md` e `~/latty/docs/`.

## Falta
- [ ] Stash
- [ ] Conflitos
