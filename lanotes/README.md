# lanotes

As notas do [latty](https://github.com/FeAlmassy/latty), no teclado. A ideia é a do Notas da Apple, só que simples e ao
lado do código.

É uma parte do latty: abre com `Cmd + N` ou, num terminal, com `lanotes`. `Cmd + Shift + N` começa uma nota nova de
qualquer lugar.

Na primeira vez em cada janela, o nome e as teclas principais aparecem até a primeira tecla. Depois, `Cmd + N` mostra,
foca e esconde, e volta sempre na nota em que você estava.

**Na lista:**

| Tecla | Ação |
|---|---|
| `n` | nota nova |
| `↑ ↓` | escolher |
| `Enter` | escrever nela |
| `/` | buscar em todas, sem ligar para acentos |
| `d` | mandar para a Lixeira (pergunta antes) |

**Na nota:**

| Tecla | Ação |
|---|---|
| `Cmd + D` | a linha vira tarefa (`- [ ]`); de novo, fica feita (`- [x]`) |
| `Enter` | numa lista, continua a lista; num item vazio, acaba com ela |
| `Cmd + Shift + F` | buscar na nota |
| `Esc` | voltar à lista |

Tudo é salvo sozinho, meio segundo depois da última letra. A primeira linha é o título. Num tile estreito aparece uma coisa
por vez, a lista ou a nota; com `Cmd + =` ele alarga e as duas ficam lado a lado.

**Onde ficam:** cada nota é um arquivo de texto em `~/Notas`, com o título no nome. Dá para abrir em outro programa ou pedir
ao Claude: "siga a nota `~/Notas/Login.md`". O que ele mudar, como marcar uma tarefa, aparece sozinho. Se os dois
mexerem ao mesmo tempo, ficam as duas versões.

Só texto: sem fotos, pastas nem sincronização com o iPhone.

## Código
- `src/notes.rs`: os arquivos, sem tela
- `src/text.rs`: tarefas e listas, sem tela
- `src/view.rs`: a tela

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes da lanotes; os da tela ficam no latty.
As regras do projeto, as decisões e o diário ficam em `~/latty/CLAUDE.md` e `~/latty/docs/`.
