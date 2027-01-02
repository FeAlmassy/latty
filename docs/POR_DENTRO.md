# O latty por dentro

O manual do projeto: como ele é feito, onde fica cada coisa e como mudar você mesmo. O explorador ao lado está aberto na pasta
dele. Aqui, `espaço` desce a página, as setas andam, e os links abrem os arquivos de verdade.

Não precisa ler tudo. **Para entender**, leia do começo até "O caminho de uma tecla". **Para mudar algo**, vá direto às receitas.
**Para achar um arquivo**, use "Arquivo por arquivo".

**Entender**

- [A ideia em um minuto](#a-ideia-em-um-minuto)
- [As pastas](#as-pastas)
- [As tecnologias](#as-tecnologias)
- [As APIs](#as-apis)
- [Como as partes se falam](#como-as-partes-se-falam)
- [O caminho de uma tecla](#o-caminho-de-uma-tecla)

**Consultar**

- [Arquivo por arquivo](#arquivo-por-arquivo)
- [Onde ficam as suas coisas](#onde-ficam-as-suas-coisas)
- [Ler Rust sem saber Rust](#ler-rust-sem-saber-rust)

**Mudar**

- [Cuidar sozinho](#cuidar-sozinho)
- [Receitas](#receitas)
- [Os testes](#os-testes)
- [Os comandos](#os-comandos)
- [Se algo quebrar](#se-algo-quebrar)
- [Palavras que aparecem muito](#palavras-que-aparecem-muito)

## A ideia em um minuto

O latty é **uma janela com várias partes dentro**. O `latty` é a casa: abre a janela, divide o espaço e ouve o teclado. As
outras partes são os cômodos: código, Git, notas, PDFs e tabelas.

Tudo é texto escrito em Rust, uma linguagem de programação. Esse texto não roda sozinho: o computador precisa **compilar**, que
é transformar tudo num programa pronto. Por isso há duas coisas diferentes:

1. **O código**, nas pastas `~/latty`, `~/lacode` e as outras. É o que se muda.
2. **O app**, o `latty.app` em `~/Applications`. É o que se abre.

Mudar o código **não muda o app** até você rodar `bin/instalar`. É a regra mais importante deste guia.

## As pastas

São seis pastas lado a lado na sua pasta pessoal. Cada uma é um repositório, com o próprio histórico no Git e a própria página no
GitHub. No explorador, são as pastas laranja.

```
~
├── latty      a janela, os tiles e o terminal
├── lacode     o editor de código e o explorador
├── lagit      o Git
├── lanotes    as notas
├── lapdf      os PDFs e as imagens
└── ladata     as tabelas e o SQL
```

**Elas precisam ficar lado a lado, com esses nomes.** O latty procura as outras ali para compilar. Se mudar uma de lugar, ele não
instala mais.

### Dentro do latty

```
latty
├── README.md            como usar, com todos os atalhos
├── CLAUDE.md            as regras que o Claude lê
├── Cargo.toml           a versão, e as peças usadas
├── Cargo.lock           a versão exata de cada peça
├── config.exemplo.toml  todas as preferências
├── build.rs             um passo extra da compilação
├── bin                  os comandos, como o instalar
├── docs                 os documentos, como este
├── src                  o código da janela e do terminal
├── base                 o que as seis partes dividem
├── assets               o ícone do app, e o mascote em logo
└── target               o que a compilação gera
```

A `target` **não está no Git**: é grande, e pode ser apagada sem perder nada. A próxima instalação a refaz, só que demora mais.

### Dentro das outras

Todas têm o mesmo formato, mais simples:

```
lagit
├── README.md     o que esta parte faz
├── CLAUDE.md     as regras para o Claude
├── Cargo.toml    a versão
└── src           o código
```

A `lacode` tem duas pastas a mais: `assets`, com os desenhos das pastas do explorador, e `neovim`, com a versão antiga.

### Como ler uma pasta `src`

Cada arquivo terminado em `.rs` cuida de um assunto, e o nome diz qual. Três nomes se repetem:

- **`lib.rs`** é a porta de entrada da parte: lista os outros arquivos e as teclas dela. No latty, é o `main.rs`.
- **`view.rs`** é o que aparece na tela. Os outros arquivos fazem o trabalho por trás.
- **`tests`**, no fim de quase todo arquivo, são as conferências automáticas daquele assunto.

## As tecnologias

O latty é um programa comum do computador. Não é um site, e não usa navegador por dentro, como o VS Code. Por isso abre rápido.

**A linguagem é Rust**, na edição 2024. Ela é rápida e confere muita coisa antes de o programa existir: boa parte dos erros
aparece ao compilar, e não enquanto você usa.

**O resto são peças prontas**, feitas por outras pessoas, que o Rust chama de *crates*. O `cargo` baixa cada uma na primeira
compilação. A lista fica no `Cargo.toml` de cada parte.

### A tela

| Peça | Para que serve aqui |
|---|---|
| `gpui` 0.3 | desenha a janela usando a placa de vídeo, e entrega as teclas e o mouse. Veio do editor Zed |
| `gpui_platform` | liga o gpui ao Mac, e no Linux ao Wayland e ao X11 |
| `gpui-component` 1.2 | peças prontas sobre o gpui: o editor de texto, os campos, as listas de sugestões |
| `tree-sitter` | entende a estrutura do código para colorir. Vem dentro do `gpui-component`, uma por linguagem |

### Cada parte

| Parte | Peça | Para que serve aqui |
|---|---|---|
| latty | `alacritty_terminal` | o motor do terminal: entende o que os programas escrevem. O desenho na tela é nosso |
| lacode | `lsp-types` | as mensagens trocadas com os programas que entendem código |
| lacode | `ignore` | percorre as pastas pulando o que o `.gitignore` manda |
| lacode | `similar` | compara dois textos e acha o que mudou |
| lapdf | `hayro` | lê o PDF e transforma a página em imagem |
| lapdf | `image` | lida com as imagens |
| ladata | `duckdb` | o motor das tabelas: filtra, soma e roda SQL em milhões de linhas |
| ladata | `calamine` | lê planilhas do Excel |
| ladata | `csv`, `encoding_rs` | leem CSV, inclusive os antigos, com acento em outro formato |
| todas | `serde`, `serde_json`, `toml` | transformam dados em texto e de volta: sessão, notebooks, preferências |
| só no Mac | `objc2` | conversa direto com o macOS |
| só nos testes | `tempfile` | cria pastas que somem sozinhas |

O `lagit` e a `lanotes` quase não usam peças de fora: um chama o programa `git`, e a outra lê e grava arquivos de texto.

### Programas de fora que o latty chama

Estes não vêm dentro dele: precisam estar instalados. Sem um deles, só aquela função para.

| Programa | Para quê |
|---|---|
| o seu shell (`zsh`) | o que roda dentro do terminal |
| `git` | tudo do lagit, e as marcas ao lado das linhas no editor |
| `claude`, `agy`, `codex` | o Claude Code, o Gemini e o GPT |
| `rust-analyzer`, `ty`, `clangd` | sugestões e erros em Rust, Python e C |
| `python3` | roda os notebooks e os arquivos Python |
| `starship` | o desenho da linha em que você digita, se você o usa |
| `sips` e `trash` | já vêm no Mac: converter imagens, e mandar para a Lixeira |

## As APIs

API é **o combinado de como um programa pede algo a outro**. Muita gente usa a palavra só para serviços da internet, que pedem uma
chave e às vezes cobram. **O latty não usa nenhuma dessas.** Não há chave, senha nem conta dentro do código.

As conversas que existem são quase todas dentro do seu computador:

| Com quem | Como | Onde está |
|---|---|---|
| os programas que entendem código | LSP, um padrão que outros editores também usam: mensagens em JSON | [lsp.rs](../../lacode/src/lsp.rs) |
| o Claude Code | "ganchos": ele chama o latty quando termina, quando espera você e quando vai mexer num arquivo | [alerts.rs](../src/alerts.rs) |
| o Git | roda o comando `git` e lê a resposta em texto | [git.rs](../../lagit/src/git.rs) |
| o Python dos notebooks | linhas de JSON, num programinha nosso | [kernel.rs](../../lacode/src/notebook/kernel.rs) |
| o motor das tabelas | comandos SQL para o DuckDB, na memória | [db.rs](../../ladata/src/db.rs) |
| o macOS | funções do sistema: desfoque da janela, "Encerrar" do Dock | [mac.rs](../src/mac.rs) |
| os comandos `lacode`, `lagit`... | um arquivo especial (*socket*), por onde falam com a janela aberta | [remote.rs](../src/remote.rs) |

**O Claude não roda dentro do latty.** O latty abre o programa `claude` num terminal, como você faria. Quem fala com a internet é
ele, com a sua conta. O mesmo vale para o Gemini e o GPT.

**Quando a internet é usada:** por esses agentes; ao enviar e receber no Git; ao compilar, para baixar as peças; e uma vez, na
primeira abertura de um banco SQLite, para baixar o leitor dele.

**O ponto mais frágil** é a força do desfoque: ela usa uma função que a Apple não documenta. Se sumir numa atualização do macOS,
um teste avisa, e volta um desfoque de força única.

## Como as partes se falam

```
              latty  (a janela)
   ┌───────┬────┴───┬────────┬────────┐
lacode   lagit   lanotes   lapdf   ladata
   └───────┴────┬───┴────────┴────────┘
              base  (cores, preferências)
```

O latty conhece todas. Todas conhecem a `base`. Mas as cinco do meio **não se conhecem entre si**. Quando você abre um arquivo
pelo Git, o lagit só avisa "abra isto" (`OpenFile`), e o latty decide onde. Por isso dá para mexer numa sem estragar as outras.

A `base` é a exceção: ela é de todas, então uma mudança ali aparece em tudo.

### As quatro ideias do gpui

Quase todo arquivo de tela usa estas quatro. Entendendo elas, dá para acompanhar o resto:

1. **Cada coisa na tela é uma `Entity`**: uma ficha que guarda o estado. O terminal tem a dele, e cada arquivo aberto também.
2. **A função `render` desenha a partir da ficha.** Ela não diz "mude esta cor", e sim "com estes dados, a tela é assim".
3. **`cx.notify()`** diz "a ficha mudou, desenhe de novo". Mudou algo e a tela não acompanhou? Costuma faltar isto.
4. **`cx.emit(...)`** manda um aviso para quem estiver ouvindo, e **`cx.subscribe(...)`** ouve. É assim que as partes falam com
   a janela.

O que demora (ler um arquivo grande, chamar o Git) vai para segundo plano com **`cx.spawn`**, para a janela não travar.

## O caminho de uma tecla

O que acontece quando você aperta `Cmd + N`, para abrir as notas. Tudo no [workspace.rs](../src/workspace.rs):

1. O macOS entrega a tecla ao gpui.
2. O gpui procura na lista de teclas, em `fn bind_keys`, e acha `"n" => ToggleNotes`.
3. `ToggleNotes` é uma **ação**: só um nome, criado na lista `actions!`, no começo do arquivo.
4. O `render` da janela diz o que fazer com ela: `ToggleNotes => ... this.toggle_notes(window, cx)`.
5. `toggle_notes` cria o tile, e a **fita** ([strip.rs](../src/strip.rs)) calcula onde ele cabe.
6. A tela é desenhada de novo, com as notas.

**Tecla, ação, função, desenho.** Todo atalho do latty segue esse caminho. Para achar qualquer um, use `Cmd + T` e busque o nome da
ação.

### E quando o app abre

O [main.rs](../src/main.rs) lê o que foi pedido (uma pasta, um arquivo, nada), carrega as preferências, registra as teclas de cada
parte e abre a janela. Dali em diante, quem manda é o `Workspace`, no `workspace.rs`.

## Arquivo por arquivo

Está aqui todo arquivo `.rs` das seis partes, menos os que só têm testes e uns poucos de uso próprio. Um teste
automático confere isso.

### latty: a janela e o terminal

| Arquivo | O que faz |
|---|---|
| [main.rs](../src/main.rs) | o começo de tudo: lê o que foi pedido e abre a janela |
| [workspace.rs](../src/workspace.rs) | a janela: junta os tiles, a barra do topo, as teclas e a tela de início. É o maior arquivo |
| [strip.rs](../src/strip.rs) | as contas de onde cada tile fica. Nada de tela |
| [terminal.rs](../src/terminal.rs) | o terminal: liga o motor e desenha as letras |
| [keys.rs](../src/keys.rs) | traduz as suas teclas para o que os programas do terminal esperam |
| [ansi.rs](../src/ansi.rs) | as cores que os programas do terminal pedem |
| [find.rs](../src/find.rs) | a busca dentro do terminal |
| [links.rs](../src/links.rs) | links e arquivos clicáveis no terminal |
| [dropped.rs](../src/dropped.rs) | arquivos arrastados para o terminal |
| [menu.rs](../src/menu.rs) | o menu do `Cmd + ,`, com as três abas |
| [shortcuts.rs](../src/shortcuts.rs) | o menu de atalhos, do `Cmd + K` |
| [tips.rs](../src/tips.rs) | os textos dos atalhos de cada tile |
| [tutorial.rs](../src/tutorial.rs) | os passos do tutorial |
| [walk.rs](../src/walk.rs) | andar no editor com o Shift segurado |
| [alerts.rs](../src/alerts.rs) | avisos de que algo terminou, e os ganchos do Claude |
| [session.rs](../src/session.rs) | o "Continuar de onde parei" |
| [remote.rs](../src/remote.rs) | os comandos `lacode`, `lagit` e `lanotes` |
| [mac.rs](../src/mac.rs) | o que só existe no Mac |

### base: o que todas dividem

| Arquivo | O que faz |
|---|---|
| [theme.rs](../base/src/theme.rs) | cores, temas e fontes |
| [config.rs](../base/src/config.rs) | as preferências: quais existem, o valor padrão e como gravar |
| [welcome.rs](../base/src/welcome.rs) | o desenho da tela de início |
| [picker.rs](../base/src/picker.rs) | a lista com campo de busca |
| [ask.rs](../base/src/ask.rs) | a pergunta de uma linha, como o nome de um arquivo |
| [fuzzy.rs](../base/src/fuzzy.rs) | a busca que aceita pedaços e ignora acentos |
| [links.rs](../base/src/links.rs) | links clicáveis fora do terminal |
| [trash.rs](../base/src/trash.rs) | mandar para a Lixeira |
| [lib.rs](../base/src/lib.rs) | os avisos comuns, como `OpenFile` |

### lacode: código

| Arquivo | O que faz |
|---|---|
| [editor.rs](../../lacode/src/editor.rs) | o tile em que se escreve código |
| [explorer.rs](../../lacode/src/explorer.rs) | o explorador de arquivos |
| [files.rs](../../lacode/src/files.rs) | a lista de arquivos para buscar pelo nome |
| [search.rs](../../lacode/src/search.rs) | a busca de texto no projeto |
| [reading.rs](../../lacode/src/reading.rs) | o modo leitura, que você está usando agora |
| [run.rs](../../lacode/src/run.rs) | como rodar cada linguagem |
| [servers.rs](../../lacode/src/servers.rs) | qual programa entende cada linguagem |
| [lsp.rs](../../lacode/src/lsp.rs) | a conversa com esses programas |
| [assist.rs](../../lacode/src/assist.rs) | sugestões, explicações, renomear e consertos |
| [edits.rs](../../lacode/src/edits.rs) | as contas de posição no texto |
| [changes.rs](../../lacode/src/changes.rs) | as marcas do que mudou, ao lado da linha |
| [before.rs](../../lacode/src/before.rs) | como o trecho era antes |
| [hop.rs](../../lacode/src/hop.rs) | pular para um ponto da tela |
| [lib.rs](../../lacode/src/lib.rs) | as teclas da lacode |
| [notebook/mod.rs](../../lacode/src/notebook/mod.rs) | o tile de notebook |
| [notebook/ipynb.rs](../../lacode/src/notebook/ipynb.rs) | ler e gravar o arquivo `.ipynb` |
| [notebook/kernel.rs](../../lacode/src/notebook/kernel.rs) | ligar e parar o Python |
| [notebook/output.rs](../../lacode/src/notebook/output.rs) | os resultados das células |

### lagit: Git

| Arquivo | O que faz |
|---|---|
| [git.rs](../../lagit/src/git.rs) | toda a conversa com o programa `git` |
| [view.rs](../../lagit/src/view.rs) | o tile: o que cada tecla faz |
| [view/paint.rs](../../lagit/src/view/paint.rs) | o desenho do tile |
| [commits.rs](../../lagit/src/commits.rs) | desfazer, corrigir, inverter e copiar commits |
| [graph.rs](../../lagit/src/graph.rs) | as linhas das branches ao lado do histórico |
| [hunks.rs](../../lagit/src/hunks.rs) | marcar ou descartar só um trecho |
| [conflict.rs](../../lagit/src/conflict.rs) | resolver conflitos |
| [stash.rs](../../lagit/src/stash.rs) | mudanças guardadas para depois |
| [review.rs](../../lagit/src/review.rs) | o que o Claude mudou |
| [lib.rs](../../lagit/src/lib.rs) | as teclas do lagit |

### lanotes: notas

| Arquivo | O que faz |
|---|---|
| [notes.rs](../../lanotes/src/notes.rs) | os arquivos das notas: ler, gravar, dar nome |
| [text.rs](../../lanotes/src/text.rs) | tarefas e listas |
| [view.rs](../../lanotes/src/view.rs) | o tile |
| [lib.rs](../../lanotes/src/lib.rs) | as teclas da lanotes |

### lapdf: PDFs e imagens

| Arquivo | O que faz |
|---|---|
| [doc.rs](../../lapdf/src/doc.rs) | abrir o PDF e desenhar uma página |
| [pages.rs](../../lapdf/src/pages.rs) | as contas da rolagem |
| [memory.rs](../../lapdf/src/memory.rs) | onde você parou em cada PDF |
| [view.rs](../../lapdf/src/view.rs) | o tile de PDF |
| [view/bars.rs](../../lapdf/src/view/bars.rs) | as barras de cima e de baixo |
| [picture.rs](../../lapdf/src/picture.rs) | abrir imagens |
| [picture_view.rs](../../lapdf/src/picture_view.rs) | o tile de imagem |
| [lib.rs](../../lapdf/src/lib.rs) | as teclas do lapdf |

### ladata: tabelas

| Arquivo | O que faz |
|---|---|
| [table.rs](../../ladata/src/table.rs) | abrir CSV, Excel, Parquet e DuckDB |
| [query.rs](../../ladata/src/query.rs) | filtrar, ordenar e resumir |
| [value.rs](../../ladata/src/value.rs) | entender números e datas, do jeito brasileiro e do americano |
| [formula.rs](../../ladata/src/formula.rs) | as mesmas regras, escritas para o motor |
| [db.rs](../../ladata/src/db.rs) | a ligação com o DuckDB |
| [sql.rs](../../ladata/src/sql.rs) | rodar os comandos que você escreve |
| [console.rs](../../ladata/src/console.rs) | o tile de SQL |
| [view.rs](../../ladata/src/view.rs) | o tile de tabela |
| [lib.rs](../../ladata/src/lib.rs) | as teclas do ladata |

### Os documentos

| Arquivo | Responde |
|---|---|
| [ROTEIRO.md](ROTEIRO.md) | o que já foi feito, o que falta e o que não funciona |
| [DECISOES.md](DECISOES.md) | por que é assim? |
| [DIARIO.md](DIARIO.md) | o que mudou, e quando? |
| [ARQUITETURA.md](ARQUITETURA.md) | em que arquivo fica, e quais são as armadilhas? |

## Onde ficam as suas coisas

O que é seu fica **fora** das pastas do código. Reinstalar o latty não apaga nada disto.

| O quê | Onde |
|---|---|
| preferências | `~/.config/latty/config.toml` |
| notas | `~/Notas` |
| última sessão, e a página em que parou em cada PDF | `~/.local/state/latty` |
| coisas provisórias, que podem ser apagadas | `~/.cache/latty` |

**O GitHub não guarda as suas notas**, só o código. Para não perdê-las, copie a pasta `~/Notas` de vez em quando, ou use o Time
Machine.

## Ler Rust sem saber Rust

Não precisa escrever para conseguir acompanhar. Este trecho é do [run.rs](../../lacode/src/run.rs), que decide como rodar um
arquivo:

```rust
let command = match language {
    "bash" => format!("bash {q}"),
    "go" => format!("go run {q}"),
    _ => return None,
};
```

Em português: "conforme a linguagem: se for bash, o comando é `bash` e o nome do arquivo; se for go, é `go run` e o nome; se for
qualquer outra, não sei rodar".

| No código | Quer dizer |
|---|---|
| `// texto` | comentário: é para gente, o computador ignora |
| `/// texto` | comentário que explica o que vem logo abaixo |
| `"texto"` | um texto. Quase sempre dá para trocar sem medo |
| `let x = 5;` | dá o nome `x` ao valor 5 |
| `let mut x` | o mesmo, mas `x` pode mudar depois |
| `const ROW: f32 = 34.0;` | um valor fixo. Bom lugar para mudar tamanhos |
| `fn nome(...)` | uma função: um pedaço de trabalho com nome |
| `struct` | uma ficha com campos |
| `enum` | uma lista de opções: é uma delas por vez |
| `match` | "conforme o caso" |
| `if let Some(x) = ...` | "se existir, chame de `x` e faça isto" |
| `Option` | pode ter algo (`Some`) ou nada (`None`) |
| `Result` | deu certo (`Ok`) ou deu erro (`Err`) |
| `?` no fim | "se deu erro, pare aqui e avise quem chamou" |
| `self`, `this` | a própria ficha |
| `cx`, `window` | o contexto do app e a janela. Vão junto em quase tudo |
| `px(14.0)` | 14 pontos na tela |
| `#[test]` | o que vem abaixo é um teste |

**Cuidado com a pontuação.** Um número decimal precisa do ponto (`14.0`, e não `14`), e vírgulas e chaves precisam continuar onde
estavam.

## Cuidar sozinho

### O que dá para mudar sem programar

- **Aparência e comportamento:** `Cmd + ,`. Muda na hora, sem instalar nada.
- **O que não está no menu** (larguras, teclas): copie a linha de [config.exemplo.toml](../config.exemplo.toml) para
  `~/.config/latty/config.toml`, tire o `# ` do começo e abra o latty de novo.

### Uma primeira mudança no código, para treinar

1. Aperte `Cmd + T` e busque `agente no terminal`. É o texto ao lado de "Claude Code" na tela de início.
2. Abra o resultado que está em `src/workspace.rs` e troque só o que está entre as aspas. Salve com `Cmd + S`.
3. Num terminal, rode `~/latty/bin/instalar`. Leva alguns minutos.
4. Feche o latty e abra de novo. O seu texto está lá.
5. Para desfazer: `Cmd + G`, escolha o arquivo, `d` descarta a mudança. Depois, instale outra vez.

Quase toda mudança é isto: **achar, trocar, instalar, olhar**.

### O caminho de toda mudança

1. **Veja se está tudo guardado:** `Cmd + G` não deve mostrar mudanças. Assim, se der errado, é fácil voltar.
2. **Mude uma coisa só**, você ou o Claude.
3. **Teste:** `cd ~/latty && cargo test --workspace --no-fail-fast`. No fim de cada parte deve aparecer `0 failed`.
4. **Instale:** `~/latty/bin/instalar`, e abra o latty de novo.
5. **Use um pouco.** Os testes não veem se ficou feio ou ruim de usar.
6. **Guarde:** no Git, `a` marca tudo, `c` faz o commit e `p` envia ao GitHub. Repita em cada pasta que mudou.

### Com o Claude

Abra o Claude Code dentro de `~/latty`. Ele lê o [CLAUDE.md](../CLAUDE.md) sozinho e já sabe as regras. O que funciona bem:

- **Diga o que você quer ver**, e não como fazer: "a pasta do git tem que se destacar".
- **Peça uma coisa por vez**, e peça foto antes de instalar quando for visual.
- **Mostre o erro inteiro**, copiado, ou um print.
- **Pergunte "por quê?"** A resposta costuma evitar o próximo problema.
- **Diga não.** Cada novidade é mais uma coisa para cuidar.

### De vez em quando

- Leia o "Limitações conhecidas", no fim do [ROTEIRO.md](ROTEIRO.md).
- Confira se as seis pastas estão enviadas ao GitHub.
- Não atualize as peças de fora (`cargo update`) sem motivo. As que começam com `gpui` só funcionam juntas, na mesma versão.

## Receitas

As quatro de criar algo (comando, tema, preferência e linguagem) foram feitas de verdade e passaram nos testes antes de entrar
aqui. Depois de qualquer receita: testar, instalar, abrir de novo.

Um truque vale para quase tudo: **ache algo parecido que já existe, e faça igual em todos os lugares onde ele aparece.**

### Trocar um texto da tela

`Cmd + T`, busque o texto, troque entre as aspas. Se um teste falhar depois, é porque ele conferia o texto antigo: troque lá também.

### Mudar o tamanho de algo

Os tamanhos ficam no começo dos arquivos, em letras maiúsculas. No [workspace.rs](../src/workspace.rs):

```rust
const BAR: f32 = 40.0;    // altura da barra do topo
const PAD: f32 = 8.0;     // espaço entre a borda e os tiles
const TITLE: f32 = 28.0;  // altura do título do tile
const FOOT: f32 = 36.0;   // altura da barra de baixo
```

O tamanho do menu está no [menu.rs](../src/menu.rs): `WIDTH` é a largura, e `ROW`, a altura da linha.

### Mudar um atalho

No [workspace.rs](../src/workspace.rs), busque `fn bind_keys`. Cada par é a tecla e a ação:

```rust
"e" => ToggleExplorer, "g" => ToggleGit,
```

Troque só a tecla, e confira se ela não aparece em outro par. Depois, troque também a letra mostrada na lista `fn commands()`, no
mesmo arquivo, e nas dicas ([tips.rs](../src/tips.rs)). As teclas de dentro de cada tile ficam no `lib.rs` da parte dele.

### Criar um comando novo

Um comando que escreve "Olá!" na barra, com `Cmd + Y`. São quatro lugares no [workspace.rs](../src/workspace.rs):

**1.** Na lista `actions!`, no começo, o nome:

```rust
Hello,
```

**2.** Em `fn bind_keys`, a tecla:

```rust
"y" => Hello,
```

**3.** Em `fn commands()`, o que aparece na lista de comandos:

```rust
("Dizer olá", "Y", Box::new(Hello)),
```

**4.** No `render`, ao lado de `ToggleNotes => |this`, o que fazer:

```rust
Hello => |this, _window, cx| this.say("Olá!", cx),
```

O `_` na frente de `window` diz "não vou usar este". Se usar, tire o `_`.

### Pôr uma linha na tela de início

No mesmo arquivo, em `fn home_rows`. A ordem é: letra, nome, explicação, ação:

```rust
Row::new("n", "lanotes", "notas", ShowNotes),
```

A letra não pode repetir, nem entre as escondidas (as que terminam em `.hidden()`). `.quiet()` deixa a linha discreta.

### Mudar uma cor, ou criar um tema

As cores estão no [theme.rs](../base/src/theme.rs). `0x89b4fa` é a cor `#89b4fa` dos sites: troque o `#` por `0x`.

Para **mudar** uma cor, troque o número dentro do tema. Os nomes dizem o uso: `base` é o fundo, `text` é o texto, `blue` é o
destaque. `ansi` são as 16 cores do terminal.

Para **criar** um tema:

1. Copie um bloco inteiro, como o `const GRUVBOX`, e cole logo abaixo.
2. Troque o nome em três lugares: `const MEU`, `id: "meu"` e `name: "Meu"`. Depois, troque as cores.
3. Na linha `pub const THEMES`, ponha `MEU` **no fim** da lista. No meio, um teste do menu falha.
4. Mais abaixo, um teste conta os temas: são 2 claros e 3 escuros. Some 1 no certo.
5. No [config.rs](../base/src/config.rs), busque `tema deve ser` e ponha o nome na mensagem.

Ele aparece sozinho no menu.

### Mudar o valor padrão de uma preferência

No [config.rs](../base/src/config.rs), busque `impl Default`. Mude o valor ali e no
[config.exemplo.toml](../config.exemplo.toml). Quem já tem a preferência gravada continua com a dela.

### Criar uma preferência de ligar e desligar

Copie o caminho da que já existe, `avisos`. Busque a palavra com `Cmd + T` e faça igual para a nova:

1. No [config.rs](../base/src/config.rs), em três lugares: o campo (`pub avisos: bool`), o padrão (`avisos: true`) e a gravação (a
   linha que começa com `put(old.avisos`).
2. No [config.exemplo.toml](../config.exemplo.toml), uma linha com o mesmo valor padrão.
3. No [menu.rs](../src/menu.rs), em todo lugar onde aparece `Alerts`, que é o nome dela ali. Em `const BEHAVIOR`, aumente também o
   número: `[Row; 8]` vira `[Row; 9]`.
4. Onde ela deve valer, use `config::get().nome_dela`.

Se esquecer um lugar do menu, a compilação costuma apontar a linha que falta.

### Ensinar o F5 a rodar outra linguagem

Com Ruby de exemplo, são dois lugares na lacode. No [editor.rs](../../lacode/src/editor.rs), em `pub fn language`, a terminação
do arquivo:

```rust
"rb" => "ruby",
```

No [run.rs](../../lacode/src/run.rs), o comando:

```rust
"ruby" => format!("ruby {q}"),
```

Isso só faz rodar. Para colorir, é preciso ligar a peça da linguagem no `Cargo.toml` da lacode, se existir. Para ter sugestões e
erros, acrescente em [servers.rs](../../lacode/src/servers.rs).

### O que pedir ao Claude

Estas mudanças mexem em muitos lugares, ou têm armadilhas: um tipo novo de tile; qualquer coisa em `lsp.rs`, `edits.rs`,
`terminal.rs` ou `mac.rs`; o que apaga ou reescreve arquivos seus; e atualizar as peças `gpui`.

## Os testes

Teste é código que usa o latty sozinho e confere o resultado. Eles abrem a janela sem mostrar, apertam as teclas e olham o que
aconteceu. Os maiores estão em [app_tests.rs](../src/app_tests.rs); os outros, no fim de cada arquivo.

**Quando um falha**, procure a linha com `panicked at`. Ela diz o arquivo e a linha. Logo abaixo vêm dois valores: `left` é o que
aconteceu, e `right`, na maioria dos testes, o que se esperava. Aí há duas possibilidades:

- **Você mudou aquilo de propósito:** o teste ficou velho. Atualize o valor nele.
- **Você não queria mudar aquilo:** o teste achou um estrago. Conserte o código, e não o teste.

**As fotos** são testes que guardam imagens da janela em `target/fotos`. Servem para ver o visual antes de instalar.

## Os comandos

Rode dentro de `~/latty`:

| Comando | O que faz |
|---|---|
| `cargo check --workspace` | só confere se o código está certo. É o mais rápido |
| `cargo test --workspace --no-fail-fast` | roda os testes das seis partes, sem parar no primeiro erro |
| `cargo test -p latty menu` | só os testes do latty com "menu" no nome |
| `cargo test -p latty foto_inicio -- --ignored` | gera as fotos da tela de início |
| `cargo clippy --workspace --all-targets` | aponta código estranho |
| `cargo fmt` | arruma os espaços e as quebras de linha. Rode em cada pasta que mudou |
| `bin/instalar` | compila e troca o app. **É o que muda o latty que você abre** |
| `bin/baixar` | para outro computador, ou para atualizar: baixa as seis pastas e chama o `bin/instalar` |

### A versão

Fica na linha `version` do [Cargo.toml](../Cargo.toml), e aparece na tela de início. O número do meio sobe com novidade (`0.47.0`
para `0.48.0`), e o último, com conserto (`0.47.0` para `0.47.1`).

### O que a instalação faz

O [instalar](../bin/instalar) é um texto curto, que dá para ler. Ele compila, monta a pasta `latty.app` com o programa, o ícone e a
biblioteca do DuckDB, assina o app para o Mac aceitar abrir, e só então troca o antigo.

## Se algo quebrar

**O app abre, mas algo está estranho.** Feche e abra. Se continuar, leia o começo do que mudou por último no fim do
[DIARIO.md](DIARIO.md).

**A instalação deu erro.** O app antigo continua funcionando: ele só é trocado quando tudo dá certo. O erro que importa é o
**primeiro** que começa com `error`; os de baixo costumam ser consequência.

**Estragou, e ainda não fiz o commit.** `Cmd + G`, escolha o arquivo e `d`. A versão estragada vai para a Lixeira, e volta a do
último commit.

**Estragou, e já fiz o commit.** No histórico do Git (`3`), escolha o commit e aperte `i`. Ele cria um commit novo que faz o
contrário daquele, sem apagar o histórico. Depois, instale.

**O latty nem abre.** Use o Terminal do Mac: entre na pasta com `cd ~/latty` e chame o `claude`, ou desfaça o último commit com
`git revert HEAD` e rode `bin/instalar`.

**Perdi o computador.** O código está no GitHub. No computador novo, um comando baixa as seis pastas e instala: está no README do latty, em
"Instalar em outro computador".

## Palavras que aparecem muito

| Palavra | O que é |
|---|---|
| **repositório** | uma pasta com histórico: dá para voltar a qualquer versão guardada |
| **commit** | uma versão guardada, com uma frase dizendo o que mudou |
| **enviar (push)** | mandar os commits para o GitHub |
| **branch** | uma linha separada do histórico, para testar sem mexer na principal (`main`) |
| **tag** | um nome num commit, como `v0.47.0` |
| **compilar** | transformar o código no programa que abre |
| **teste** | um pedaço de código que usa o latty sozinho e confere se deu certo |
| **Rust** | a linguagem em que o latty é escrito |
| **cargo** | o programa que compila e testa projetos em Rust |
| **gpui** | a peça de fora que desenha a janela |
| **tile** | cada quadro da janela: um terminal, um arquivo, o Git |
| **crate** | uma peça pronta de Rust, feita por outra pessoa |
| **API** | o combinado de como um programa pede algo a outro |
| **LSP** | o combinado entre editores e programas que entendem código |
| **JSON** e **TOML** | jeitos de escrever dados em texto. O TOML é o das preferências |
| **shell** | o programa que lê o que você digita no terminal |
| **ação** | o nome de algo que dá para fazer, ligado a uma tecla |
