# lagit

O Git do [latty](https://github.com/FeAlmassy/latty), no teclado. A ideia é a do lazygit, mas próprio.

Não abre sozinho: é uma parte do latty, aberta com `Cmd + G`.

São quatro abas: `1` mudanças, `2` branches, `3` histórico, `4` guardadas. `← →` também muda de aba.

**Em todas:** `↑ ↓` escolhe, `Shift + ↑ ↓` rola o detalhe, `p` envia para o GitHub (na hora, sem
perguntar), `b` baixa (só avança; se houver commits dos dois lados, avisa, e `m` na aba 1 ou 3 junta).

**Branches:** `Enter` troca, `n` cria a partir da atual, `m` junta a escolhida na atual e `d` apaga
(só se nenhum commit se perder). Para juntar, tudo precisa estar em commits. Se der conflito, veja abaixo.

**Histórico:** os últimos 500 commits. Laranja = ainda não enviado.

**Mudanças:**

| Tecla | Ação |
|---|---|
| `espaço` | marcar / desmarcar para o commit |
| `a` | marcar / desmarcar tudo |
| `d` | descartar: o arquivo volta ao último commit e a versão atual vai para a Lixeira |
| `c` | commit |
| `t` | entrar no arquivo e escolher trechos |
| `g` | guardar tudo para depois, com um nome se quiser |
| `Enter` | abrir o arquivo na linha que mudou |

Verde = marcado, vermelho = ainda não.

**Trechos (`t`, ou um clique):** `↑ ↓` escolhe um pedaço do arquivo. `espaço` marca só ele para o commit, `d`
descarta só ele (uma cópia do arquivo vai para a Lixeira), `Enter` abre nele e `Esc` volta à lista.

**Conflitos:** acontecem quando os dois lados mudaram a mesma parte. O arquivo aparece com `U U`, e o `t` mostra cada
conflito: verde é o desta branch, azul o que está chegando.

| Tecla | Ação |
|---|---|
| `e` / `o` / `j` | ficar com o desta branch / com o da outra / com os dois |
| `Enter` | abrir o arquivo para consertar à mão; depois, `espaço` na lista marca como resolvido |
| `z` | recomeçar o arquivo |
| `c` | terminar a junção, quando não houver mais conflitos |
| `x` | desistir: tudo volta a ser como antes |

**Guardadas:** `Enter` traz de volta e tira da lista; `d` apaga de vez. Arquivos ignorados pelo git não são guardados.
Se trazer de volta der conflito, a cópia continua na lista até você apagar.

## Código
- `src/git.rs`: conversa com o programa `git`, sem tela
- `src/conflict.rs`: conflitos: achar, mostrar e resolver
- `src/hunks.rs`: marcar e descartar um trecho
- `src/stash.rs`: mudanças guardadas
- `src/view.rs`: a tela

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes do lagit.
As regras do projeto, as decisões e o diário ficam em `~/latty/CLAUDE.md` e `~/latty/docs/`.
