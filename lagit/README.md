# lagit

O Git do [latty](https://github.com/FeAlmassy/latty), no teclado. A ideia é a do lazygit, mas próprio.

É uma parte do latty: abre com `Cmd + G` ou, num terminal, com `lagit` (pasta atual) ou `lagit <pasta>`.

Na primeira vez em cada janela, o nome e as teclas principais aparecem no lugar do detalhe, até a primeira tecla.

São cinco abas: `1` mudanças, `2` branches, `3` histórico, `4` guardadas, `5` o que o Claude mudou. `← →` também muda de aba.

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

**Claude (`5`, ou `Cmd + R` no latty):** só o que mudou desde o seu último pedido, mesmo que já houvesse outras mudanças.

| Tecla | Ação |
|---|---|
| `espaço` / `a` | aceitar o arquivo / tudo: sai da lista, e o arquivo não muda |
| `d` | desfazer: o arquivo volta a ser como era no pedido (a versão de agora vai para a Lixeira) |
| `t` | escolher trechos, com as mesmas teclas |
| `v` | comparar com um pedido antes |
| `r` | outro repositório em que o mesmo pedido mexeu |

Vale para o Claude aberto pelo latty. Aceitar não marca para o commit. O que você mesmo mudar depois do pedido também
aparece. Ficam de fora os arquivos ignorados pelo git e os novos com mais de 5 MB. Guarda 20 pedidos, por até 7 dias.

## Código
- `src/git.rs`: conversa com o programa `git`, sem tela
- `src/conflict.rs`: conflitos: achar, mostrar e resolver
- `src/hunks.rs`: marcar e descartar um trecho
- `src/stash.rs`: mudanças guardadas
- `src/review.rs`: o que o Claude mudou desde um pedido
- `src/view.rs`: a tela

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes do lagit.
As regras do projeto, as decisões e o diário ficam em `~/latty/CLAUDE.md` e `~/latty/docs/`.
