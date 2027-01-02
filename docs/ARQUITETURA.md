# Arquitetura

## Peças de fora
| Peça | Papel |
|---|---|
| `gpui` + `gpui_platform` 0.3 | janela, desenho pela placa de vídeo, teclado (base do Zed) |
| `gpui-component` 1.2 | editor de código, busca, cores por Tree-sitter |
| `alacritty_terminal` 0.26 | motor do terminal: roda o shell e interpreta a saída |

## Partes
`latty` usa `lacode`, `lagit`, `lanotes`, `lapdf` e `ladata`; todos usam `latty-base`, e não se conhecem entre si.
Quando um deles quer abrir um arquivo, emite `latty_base::OpenFile` e o latty decide onde.
As versões das bibliotecas ficam num lugar só: `[workspace.dependencies]` do latty.

| Arquivo | O que faz |
|---|---|
| `src/main.rs` | argumentos, cria a janela |
| `src/workspace.rs` | junta tudo: tiles, barras, atalhos (`bind_keys`), `commands()`, o que abre por cima (`Overlay`) |
| `src/overkill.rs` | o overkill: a janela dos agentes, o menu dela, mouse, teclas e desenho |
| `src/helpers.rs` | os subagentes, lidos do que o Claude e o Antigravity gravam no disco, sem tela |
| `src/overkill/links.rs` | as ligações entre agentes: painel, entrega da resposta e linhas |
| `src/overkill/bring.rs` | as cópias na tela: abrir nelas e trazer o trabalho |
| `src/copies.rs` | as cópias do projeto (`git worktree`), sem tela |
| `src/board.rs` | o mapa do overkill, só matemática: câmera, zoom, vizinho, lugar livre |
| `src/menu.rs` | menu iniciar, em três abas |
| `src/dropped.rs` | arquivos arrastados para o terminal: o caminho escrito e a cópia dos prints provisórios |
| `src/find.rs` | achar um texto no que já passou no terminal |
| `src/tutorial.rs` | o tutorial: os passos e como saber que foram feitos |
| `src/session.rs` | o que estava aberto, guardado em `~/.local/state/latty/sessao.json` |
| `src/strip.rs` | a fita de tiles, só matemática, sem tela |
| `src/terminal.rs` | tile de terminal: processo, texto/acentos, mouse, desenho |
| `src/remote.rs`, `bin/lacode`, `bin/lagit`, `bin/lanotes` | os comandos `lacode`, `lagit` e `lanotes`, que abrem na janela de onde foram chamados |
| `src/links.rs` | acha o link ou o arquivo embaixo do mouse no terminal |
| `src/walk.rs` | o que cada letra faz com o Shift segurado |
| `src/shortcuts.rs` | menu de atalhos, em abas, e o "como usar" de cada uma |
| `src/guide.rs` | os textos do "como usar", uma função para cada aba |
| `src/tips.rs` | dicas do terminal, do Claude, do Gemini, do GPT e do editor (as do Git e do explorador vêm de lá) |
| `src/prompt.toml` | o prompt minimalista (Starship) |
| `src/alerts.rs` | avisos: qual programa está com o terminal, e os ganchos do Claude |
| `src/ansi.rs` | cores pedidas pelos programas → cores do tema |
| `src/dock.rs` | o latty no Dock: quando dorme e quando acorda, sem falar com o Mac |
| `src/keys.rs` | tecla → bytes que o terminal espera (clássico e protocolo kitty) |
| `src/app_tests.rs` | testes do latty inteiro, apertando teclas, e as fotos |
| `base/src/config.rs` | preferências (`~/.config/latty/config.toml`): ler, mudar na hora, gravar |
| `base/src/theme.rs` | temas (Mocha, Tokyo Night, Gruvbox, Latte e Papel), cores, fonte e cantos |
| `base/src/links.rs` | o que é um link, e a camada que os abre por cima de um texto |
| `base/src/picker.rs` | lista com campo de busca (arquivos, comandos, fontes) |
| `base/src/welcome.rs` | tela de início: o nome em letras grandes, a frase embaixo dele e a lista de ações |
| `base/src/mascot.rs` | as formas do latty, o computadorzinho, em cada humor, sem tela |
| `base/src/fuzzy.rs` | dá nota a cada resultado da busca |
| `base/src/trash.rs` | manda para a Lixeira |
| `base/src/ask.rs` | pergunta de uma linha dentro de um tile |
| `lacode/src/editor.rs` | tile de arquivo: ler, salvar, vigiar o disco |
| `lacode/src/explorer.rs` | árvore de arquivos: navegar, criar, renomear, Lixeira, e quais pastas são repositórios (têm `.git`) ou estão dentro de um |
| `lacode/src/files.rs` | lista os arquivos do projeto para a busca |
| `lacode/src/search.rs` | busca de texto no projeto |
| `lacode/src/servers.rs` | qual programa entende cada linguagem, a pasta do projeto, o PATH da pessoa |
| `lacode/src/lsp.rs` | liga o programa e conversa com ele (protocolo LSP); mudanças em vários arquivos |
| `lacode/src/assist.rs` | liga o editor ao programa: sugestões, definição, renomear, consertos |
| `lacode/src/edits.rs` | posições e mudanças no texto, sem tela |
| `lacode/src/notebook/mod.rs` | tile de notebook: células, teclas, fila do que roda |
| `lacode/src/notebook/ipynb.rs` | o arquivo `.ipynb`, sem tela; tabelas em HTML e texto com `\r` |
| `lacode/src/notebook/output.rs` | resultados na tela |
| `lacode/src/notebook/kernel.rs`, `kernel.py`, `latty_graficos.py` | o Python que roda as células |
| `lacode/src/run.rs` | o comando para rodar cada tipo de arquivo |
| `ladata/src/table.rs`, `value.rs` | lê CSV, Excel e Parquet; entende números e datas, sem tela |
| `ladata/src/query.rs` | filtro, ordem, resumo e faixas do gráfico, sem tela |
| `ladata/src/view.rs` | tile de tabela |
| `ladata/src/sql.rs` | SQL sem tela: separa os comandos, liga banco e planilhas, roda, explica erros, exemplos |
| `ladata/src/console.rs` | tile de SQL |
| `lagit/src/git.rs` | conversa com o programa `git`, sem tela |
| `lagit/src/conflict.rs`, `hunks.rs`, `stash.rs` | conflitos, trechos e mudanças guardadas, sem tela |
| `lagit/src/commits.rs`, `graph.rs` | mexer em commits e tags, e o desenho das branches, sem tela |
| `lagit/src/view.rs` | tile de Git: abas de mudanças, branches, histórico, guardadas e Claude; o desenho é em `view/paint.rs` |
| `lagit/src/review.rs` | o que o Claude mudou desde um pedido, sem tela |
| `lanotes/src/notes.rs` | as notas no disco, sem tela: ler, salvar sem perder nada, dar nome |
| `lanotes/src/text.rs` | tarefas e listas no texto, sem tela |
| `lanotes/src/view.rs` | tile de notas: a lista e a nota |
| `lapdf/src/doc.rs` | lê o PDF e desenha uma página numa imagem, com o `hayro` |
| `lapdf/src/memory.rs` | onde a pessoa parou e o que marcou, um arquivo por livro |
| `lapdf/src/pages.rs` | as contas da rolagem, sem tela |
| `lapdf/src/view.rs` | tile de PDF; as barras de cima e de baixo são em `view/bars.rs` |
| `lapdf/src/picture.rs`, `picture_view.rs` | as imagens: abrir, e o tile |

## Como as coisas acontecem
- **Tiles:** `Strip` guarda colunas, foco e larguras. `Strip::layout` devolve a posição
  de todos, inclusive os fora da tela. `Workspace::animate` desliza até lá em 180 ms.
  Tile fora da tela não é desenhado, mas o processo dele continua.
- **Overkill:** é outro processo (`latty --overkill <pasta>`), com `Overkill` no lugar do `Workspace`. Cada `Node` tem um lugar no mapa;
  `Camera` diz o ponto do meio da tela e o zoom. O terminal fica com 100 colunas e 30 linhas sempre (`put_on_map`), e o zoom só
  muda a escala do desenho (`show_on_map`): se mudasse o tamanho, cada programa refaria a tela a cada passo. Não atende
  `lacode`, `lagit` e `lanotes` (`LATTY_SOCKET` vazio): dali, eles abrem um latty. Agente que fecha em menos de 4 s fica na
  tela, com o erro.
- **Subagentes no overkill:** cada terminal tem um `Watcher`, lido em segundo plano a cada 0,5 s, e um arquivo de anotações em
  `~/.local/state/latty/overkill/<processo>-<terminal>`, apagado ao fechar. No Claude, o gancho `SessionStart` chama
  `latty --conversa <arquivo>`, que anota a conversa; ao lado dela está `subagents/agent-*.jsonl`, com a ficha `.meta.json` (nome e
  `finished`). No Antigravity o arquivo é o próprio registro (`--log-file`), que cita a conversa; nela, o resultado de
  `invoke_subagent` traz a conversa de cada subagente. Não usamos os ganchos dele: só existem na configuração da pessoa.
  Os painéis são `Node` também (`Body::Helper`), para andar, arrastar e zoom valerem igual.
- **Ligações no overkill:** o mesmo `Watcher` diz de quem é a vez (`Turn`): no Claude, `stop_reason: end_turn` na conversa; no
  Antigravity, uma resposta pronta sem ferramenta. Com subagentes ainda trabalhando, não conta como resposta final. A entrega
  (`deliver`) só acontece com o outro livre e aceitando colagem protegida: no meio do trabalho o texto poderia cair numa pergunta
  de permissão, e sem a colagem cada linha seria um Enter. O Enter sozinho vai 0,4 s depois, senão faria parte do texto colado.
- **Cópias no overkill:** `Twin` é um `git worktree` em `../<projeto>-<agente>-<n>`, branch `overkill/<agente>-<n>`, travado com
  `overkill <processo>` enquanto em uso. Ao soltar, só é apagado se estiver igual ao projeto, contando os arquivos que o Git ignora.
- **Sobra de espaço:** vai para o último editor, menos se ele for a coluna focada que o
  usuário redimensionou (senão `Cmd =` não faria nada).
- **Terminal:** uma thread lê o shell e manda avisos por um canal. A interface junta os
  avisos e redesenha uma vez. `snapshot` copia a tela, agrupando letras do mesmo estilo.
- **Digitação no terminal:** teclas especiais passam por `keys.rs`. Texto comum vem do
  sistema (`EntityInputHandler`), por isso acentos funcionam.
- **Avisos:** a cada 1 s, `Workspace::watch` pergunta ao sistema qual programa está com cada terminal
  (`alerts::program`), sem mexer no zsh. Se voltou ao shell depois de 10 s, chama a pessoa. O sino (`\a`) também
  chama. `call` decide: nada no tile que ela está vendo, sino na barra com o latty na frente, aviso do sistema
  fora dele. `seen` apaga o chamado.
- **Nome na barra de baixo:** vem da mesma olhada de 1 em 1 s (`Workspace::running`). `alerts::called` usa o que foi
  digitado, e não o nome que o sistema dá: o do Claude é o número da versão, e o de um script é `node` ou `python`.
  `Workspace::ai` junta a IA aberta pelo latty e a chamada à mão (ícone, dicas e avisos também usam). Outros programas só
  aparecem na segunda olhada, para um `ls` não piscar.
- **Sino do Claude:** `alerts::with_hooks` abre o `claude` com `--settings` e dois ganchos (`Stop` e `Notification`).
  Gancho não pode escrever no terminal; ele devolve `terminalSequence`, e o Claude escreve.
- **O que o Claude mudou:** outros dois ganchos (`UserPromptSubmit` e `PreToolUse`) chamam `latty --pedido`, que não abre
  janela: guarda como o repositório está numa lista (`index`) só nossa, em `.git/latty/<pedido>.index`, e anota em
  `~/.local/state/latty/claude` em quais repositórios o pedido mexeu. A tela compara os arquivos com essa lista.
  Aceitar é pôr a mudança nela; desfazer é voltar ao que está nela. O `index` da pessoa nunca é tocado.
  O `--pedido` não pode escrever nada na tela (o Claude leria); erros vão para `claude/erro.txt`.
- **Comando `lacode`:** cada janela escuta num endereço só dela (`~/.local/state/latty/janelas/<processo>.sock`) e o passa aos
  seus terminais em `LATTY_SOCKET`. O `bin/lacode` chama `latty --lacode <caminho>`, que não abre janela: manda o caminho
  e sai. `Workspace::listen` recebe e abre. Sem janela para atender (código 3), o `bin/lacode` abre um latty novo.
- **Tabelas:** `Workspace::open_file` manda para `open_table` o que `ladata::is` reconhece; `open_text` abre no editor (tecla
  `t`, ou quando se pede uma linha do CSV). O mesmo arquivo pode estar nos dois. `DataView` desenha só as células à vista,
  com a própria rolagem: a lista do gpui conta em pixels e treme com milhões de linhas. Trocar a tabela corta na hora as
  linhas que não existem mais, porque a busca nova só chega depois.
- **SQL:** `Session` tem uma ligação só com o motor, para o que um comando cria valer no seguinte. O banco entra como `banco`; cada
  planilha citada vira uma view, lida na primeira vez (a cópia convertida fica em `~/Library/Caches/latty/tabelas`). O resultado
  vira uma tabela `latty_resultadoN` na memória, mostrada pelo mesmo `DataView`, e some com ele. Depois de ligar tudo,
  `enable_external_access = false` fecha o resto do disco. O leitor de SQLite é baixado pelo motor uma vez (`caches/latty/motor`).
- **`is_autocommit` da biblioteca do DuckDB responde sempre "sim":** para saber se sobrou um `BEGIN`, o jeito é tentar o `ROLLBACK`.
- **Comando `ladata`:** confere o arquivo e chama o `bin/lacode`, que já abre qualquer arquivo na janela certa.
- **Comando `lagit`:** usa o mesmo endereço, com `git:` antes da pasta (`latty --lagit <pasta>`). Confere antes se a pasta
  tem Git. A janela responde `ok`; um latty aberto antes da v0.24.0 não responde, e o comando pede para reabri-lo.
  Sem janela, o `bin/lagit` abre uma nova com `latty --git <pasta>` (`Start::Git`).
- **Comando `lanotes`:** igual, com `notas:` e sem pasta (`latty --lanotes`). Sem janela, `latty --notas` (`Start::Notes`).
- **PDFs:** `Workspace::open_file` abre um `PdfView` para `.pdf`. Só as páginas à vista e as vizinhas são desenhadas, uma por
  vez, em segundo plano; as outras saem da memória (`cx.drop_image`, senão ficariam na placa de vídeo). O lugar é página e
  fração dela (`Place`), para não mudar com o tamanho do tile. O global `lapdf::Folder` diz onde guardar
  (`~/.local/state/latty/pdf`); sem ele, como nos testes, nada é guardado. O nome do arquivo guardado vem do conteúdo do PDF.
- **Comando `lapdf`:** confere o arquivo e chama o `bin/lacode`, que já abre qualquer arquivo na janela certa.
- **Notas:** o global `lanotes::Folder` diz a pasta (`~/Notas`; nos testes, uma do teste). Salva 0,5 s depois da última letra
  (`flush`) e ao sair da nota (`settle`), quando o arquivo também ganha o nome do título, se ela foi editada. Antes de gravar,
  `notes::save` confere se o disco ainda tem o que foi lido; se não, o texto vai para uma nota nova. A cada 1 s a pasta é
  relida, e `version` descarta uma leitura que começou antes de uma mudança daqui. Fechar o tile não joga a tela fora
  (`Workspace::notes_view`), para voltar ao mesmo lugar. Se não der para salvar, o tile não fecha e sair pergunta.
- **Topo e projeto no explorador:** `Tree`, em `explorer.rs`, tem `top`, onde a árvore começa (`~`, ou `/` se a pasta estiver fora dela), e
  `project`, a pasta em negrito. Mudar o projeto emite `ExplorerEvent::Root`, e a busca, o Git e os terminais novos vão
  junto; a árvore fica. Renomear ou apagar o projeto pelo explorador também o muda (apagado: vai para a pasta de cima).
  Pastas ocultas no caminho até ele aparecem sempre. O global `explorer::Home` troca a pasta pessoal nos testes.
- **Links:** com a tecla principal segurada, `links::link_at` procura na hora o link embaixo do mouse: o que o
  programa marcou (OSC 8) ou um endereço escrito, mesmo quebrado em linhas pelo terminal. Abre ao soltar o
  botão no mesmo link (`cx.open_url`). O `Workspace` redesenha quando a tecla muda, porque só o tile em uso recebe teclas.
- **Um clique abre a página no terminal**, sem a tecla; arquivos pedem a tecla. O clique também começa uma seleção, e mais de duas
  letras selecionadas ao soltar contam como arrastar. Sem a tecla, o mouse só redesenha quando o link embaixo dele muda.
- **Link quebrado pelo programa:** quem desenha a tela linha por linha não marca a quebra, e `term.line_search_*` não a vê.
  `links::goes_on` junta quando a linha vai até perto da borda (`MARGIN`) e o começo da seguinte não parece uma frase.
- **Arquivos no terminal:** se não há link, `links::file_at` tenta os pedaços de texto em volta do mouse e fica com
  o que for um arquivo existente, a partir da pasta do terminal ou das de cima, até a do repositório. O terminal
  emite `TerminalEvent::Open` e o `Workspace` abre.
- **Links fora do terminal:** `latty_base::links::layer` é uma camada invisível por cima do texto. Ela pega o
  clique antes dele (`Capture`), e só com a tecla segurada e um link embaixo. O editor e as células usam
  `editor::link_layer`; os resultados, `links::text`; o texto formatado, `output::markdown`.
- **Arquivos:** a cada 700 ms o editor olha se o arquivo mudou no disco. Sem edição
  pendente, recarrega. Com edição, avisa no título e pergunta antes de salvar por cima.
- **Por cima dos tiles:** só uma coisa por vez, em `Overlay`. `sync` fecha o que estiver aberto e
  devolve o teclado ao tile; por isso toda ação que muda de tile também fecha o menu.
- **Busca de texto:** o `Picker` com `searching` só avisa o que foi digitado (`Query`); `find_text`
  espera 120 ms, busca em segundo plano e devolve com `set_results`. Cada letra para a busca anterior.
- **Onde buscar:** `Workspace::project`, o repositório da pasta em uso.
- **Ajuda no código:** ao abrir, `FileEditor::connect` pede a `lsp::client_for` o programa daquela
  linguagem e projeto. Ler e escrever acontecem em threads próprias. O texto vai inteiro 200 ms depois
  da última letra, e sempre antes de uma pergunta. Erros chegam sozinhos (`set_problems`). As
  janelinhas são do `gpui-component`.
- **Da lacode para a janela:** o editor emite `Jump` (ir para um lugar), `Found` (lista de usos) e `Say`
  (aviso); o `Workspace` abre o arquivo e guarda o caminho de volta em `trail`.
- **Salvar:** se der para formatar, espera até 2 s; com erro no código, salva como está.
- **Rodar:** `Workspace::run` abre um terminal com `/bin/sh -c`, que espera um Enter no final.
- **Notebook:** `kernel.py` é um processo só nosso (não é o do Jupyter, e não precisa de nada instalado).
  O latty o grava em `~/.cache/latty/notebook` e conversa com ele por linhas de JSON. Ele desvia os caminhos
  1 e 2, para pegar também o que outros programas escrevem. Parar é um `SIGINT`; fechar mata o grupo.
  Se o latty cair, a entrada fecha e ele sai sozinho.
- **Continuar de onde parei:** a cada 2 s, e ao fechar, `Workspace::remember` guarda os tiles se algo mudou.
  Uma janela só com um terminal não é guardada, senão abrir o app apagaria a sessão anterior. `restore`
  abre cada tile pelo caminho normal e depois `Strip::arrange` refaz as colunas. Só o `main` define o
  arquivo (`SessionFile`); sem ele, como nos testes, nada é guardado. Tile novo: acrescente em `Saved`.
- **Linguagem nova:** `Kind` em `servers.rs`; para só rodar, `run.rs`.
- **Comando novo:** ação em `actions!`, tecla em `bind_keys`, linha em `commands()` (aparece
  sozinha na paleta e na ajuda) e o que fazer no `render`.
- **Dicas:** cada tile tem uma lista de `latty_base::Tip`, que alimenta o menu de atalhos (`Cmd+K`,
  `src/shortcuts.rs`) e o menu do tile (`Cmd+J`). Não há atalhos fixos na tela.
- **Como usar:** `Page::guide`, com os passos de `src/guide.rs`. O `Enter` troca entre ele e os atalhos; aba sem passos (há no
  overkill) só tem atalhos. Mudou uma tecla ou o que ela faz: reveja o texto da aba. Nos textos escreva `Cmd`: `step` troca pela tecla das preferências. Os comandos de instalar mudam entre Mac e Linux.
- **Shift segurado:** `Workspace::intercept` vê cada tecla antes de todos e, no editor, troca as letras
  com Shift por ações. Só letras: o macOS entrega os símbolos já prontos (`(`), sem o Shift, e o Caps
  Lock também chega sem o Shift. `Workspace::shift` serve só para mostrar ANDAR.
- **Pular:** `lacode/src/hop.rs` acha os lugares e escolhe as letras; o editor desenha e recebe as teclas.
- **Pasta em uso:** `Workspace::folder`. No terminal, pergunta ao sistema a pasta do processo do
  shell (`folder_of`). É onde `new_terminal` abre. `read_git` lê o git dela a cada 2 s e ao mudar de tile; o lagit avisa com
  `Worked` quando termina um comando.
- **Aparência:** `config::set` + `theme::init` + redesenhar. Só o programa de verdade chama
  `config::load`; sem isso (nos testes) nada é lido nem gravado na pasta do usuário.
  Nos testes do latty (`test-support` do `base`), cada thread tem as suas preferências, para um teste não mudar as do outro.
- **Tela de início** (`menu_ao_abrir`): `welcome::Welcome`, num `Overlay::Home`. O nome é desenhado em quadradinhos (`letter`), não
  com a fonte. Os tiles ficam invisíveis, mas continuam sendo medidos, para o terminal nascer no tamanho certo. Só o terminal já
  vai carregando: `open_fresh` põe o explorador ao lado, e `open_code` troca o terminal sem uso pelo explorador.
- **Explorador e terminal na pasta do projeto é sessão trivial** (`Session::trivial`): é como o latty abre, e gravar isso apagaria
  a sessão de antes. Se o terminal foi para outra pasta, já vale guardar.
- **Terminal pelo explorador:** `new_terminal` sem comando usa `Explorer::folder`; o `t` e o ícone mandam `ExplorerEvent::Terminal`.
  O Claude e os outros agentes continuam abrindo na pasta do projeto.
- **Os z da tela de início** (`breathe`, em `welcome.rs`): um relógio só, global. Quem desenha os z pede o próximo passo,
  33 ms depois, e cada passo redesenha a janela. Fora da tela ou com a janela parada ninguém pede, e o relógio para.
  O mesmo relógio conta quanto falta para o latty dormir de novo depois de uma tecla (`wake` e `mood`), e
  quantas teclas ele aguenta até ficar bravo (`PATIENCE`, mais que as linhas da lista, para passear por ela não o irritar).
- **O latty no Dock:** `dock::wake` vai junto com o aviso do sistema, e `dock::calm`, com a volta à janela. Cada pedido muda o
  `turn`, e o que estava em andamento para.
  Sem ninguém vir em 5 minutos (`PATIENCE`), ele fica bravo até a volta. Quem troca o desenho é `mac::dock_icon`, ligado só no `main.rs`: nos testes não há Dock.
- **Menu iniciar:** três abas (`tabs`), com a altura da maior, para não pular. Nunca passa do tamanho da janela; a lista
  rola até a linha escolhida. Linha nova: `ACTIONS`, `LOOK` ou `BEHAVIOR`, em `menu.rs`. `HIDDEN` são letras que
  funcionam sem aparecer; na tela de início, o mesmo com `Row::hidden`.
- **Busca no terminal:** `find::hits` lê as células direto, juntando as linhas quebradas. Para pintar, procura só no que
  está na tela, a cada desenho; a lista inteira é refeita quando o texto da busca muda, ao andar e, com texto chegando,
  a cada 0,3 s. Os números das linhas mudam quando o texto sobe: `Find::follow` acerta. A barra fica fora do contexto
  `Terminal`, senão as teclas iriam para o shell.
- **Tutorial:** `Tutorial::look` compara a janela (`Seen`) do começo do passo com a de agora, a cada `notify`. Não olha a
  tecla, e sim o resultado: vale também pelo mouse ou pela lista de comandos. Passo novo: `STEPS`. O cartão ocupa um
  espaço próprio (`HEIGHT`) embaixo dos tiles, sem pegar o teclado.
- **Por dentro do latty:** `Workspace::open_guide` abre o `docs/POR_DENTRO.md` em modo leitura, com o explorador na pasta do código
  (`CARGO_MANIFEST_DIR`, gravada na compilação). Sem essa pasta, usa a cópia que vai dentro do app, em `~/.cache/latty`. Os testes
  `guia_completo` e `guia_sem_link_quebrado` cobram os arquivos e os links; o texto é por conta de quem muda.
- **Prompt:** o latty grava `~/.cache/latty/prompt.toml` e aponta `STARSHIP_CONFIG` para ele. Os
  dotfiles do usuário não são tocados. Vale para terminais abertos depois da mudança.
- **Git:** a cada 2 s, com a janela ativa, o tile lê o estado de novo. Comandos rodam em segundo
  plano, um por vez, e nunca pedem senha (falham com erro). `--no-optional-locks` evita
  atrapalhar o Claude usando o git ao mesmo tempo.
- **Trechos e conflitos no lagit:** `GitView::inside` diz qual trecho está escolhido. Toda ação leva junto o que estava na
  tela (`seen`) e só acontece se o arquivo ainda for aquele; senão, pede para conferir.
- **Listas do lagit:** todas são lidas juntas (`Lists`), porque o histórico e outra aba ficam à vista ao mesmo tempo. `shown` diz
  quais itens passam no filtro: a posição na tela não é a posição na lista. `side` é a última aba fora do histórico.
- **Tamanho do tile no lagit:** `measure` anota a largura no desenho e pede outro se mudou; abaixo de `NARROW`, uma aba por vez.

## O app do Mac
- `bin/baixar` serve para um computador novo e para atualizar: confere o que falta, baixa ou atualiza o latty (`--ff-only`,
  nunca perde mudança local), cria o comando `latty` e chama o `bin/instalar`. Com `LATTY_PACOTES=1`, que só ele usa, o
  `bin/instalar` chama o `pacman` no Linux em vez de só dizer o que falta.
- **O app pronto do brew** é montado pelo GitHub a cada tag, em `.github/workflows/montar.yml`: roda o `bin/instalar` num Mac Apple e
  num Intel, confere a assinatura e publica `latty-macos-*.tar.gz` na página da versão. A receita só baixa. A assinatura é a
  `ad hoc`, sem conta da Apple: o brew não marca o que baixa como vindo da internet, e por isso o Mac abre sem reclamar.
- **O filme do README** (`assets/latty-filme.webp`) sai do próprio latty, numa janela escondida, com o projeto de exemplo de `assets/filme`:
  `cargo test -p latty filme -- --ignored` e depois `python3 assets/logo/filme.py assets/latty-filme.webp`. O roteiro é a lista
  `scenes`, em `src/app_tests.rs`. Mudou o visual, grave de novo.
- `bin/instalar` monta o `latty.app` com `assets/Info.plist` e `assets/latty.icns`. O ícone é o
  `assets/logo/latty-icone.png`; mudou o desenho, gere de novo o `.icns` (`sips` e `iconutil`) e o `assets/latty.png`, de 512 pontos, do Linux.
- Para medir a abertura, use `open -n`, como o Dock. Rodando o executável direto, o macOS às vezes deixa
  a janela pronta fora da tela por até 30 s, e parece que o app é lento.
- `src/mac.rs` faz o "Encerrar" do Dock perguntar sobre arquivos não salvos, dá a força do desfoque e troca o desenho do Dock.
- Aberto pelo Dock não há `LANG` nem o PATH do usuário: o terminal define o idioma, e o PATH vem do
  shell (`-l -i`). O lagit roda fora do shell, só com o PATH básico do Mac.
- `assets/logo`: o mascote, acordado e dormindo, em SVG e PNG. Está no ícone do app e no README. Quem desenha é o `logo.swift`:
  `swift assets/logo/logo.swift <pasta>`. A animação do README é a `latty-acordando.svg`, gerada pelo `acordando.py` da mesma pasta.

## No Linux
- `bin/instalar` confere os pacotes (`pacman -T`), compila, cria o comando `latty` e a entrada no menu de programas, com
  `assets/latty.png`. O nome `latty.desktop` precisa ser igual ao `app_id` da janela, senão o ícone não aparece.
- **Conferir a partir do Mac:** `cargo check --workspace --all-targets --target x86_64-unknown-linux-gnu`, com outro
  `CARGO_TARGET_DIR`. Pede `CC`, `AR` e `PKG_CONFIG` para Linux; como nada é montado, servem scripts que só criam
  arquivos vazios. Acha erro de código, não de funcionamento.

## Armadilhas
- **O Claude marca o subagente como `finished` antes de gravar a resposta.** Só conta como pronto na olhada seguinte, sem nada novo.
  E a resposta é o que ele entregou (`Kind::Report`): o Gemini ainda diz "já avisei" depois.
- **Os registros dos subagentes não são um formato prometido:** uma atualização do Claude ou do Antigravity pode mudá-los, e os
  painéis param de aparecer, sem erro. Para conferir, `registros_de_verdade` em `helpers.rs`, com um registro que já exista; ou
  `overkill_de_verdade`, com o Claude e o Gemini de verdade numa janela escondida: ligações, cópias e subagentes (gasta a cota).
- **Terminal com zoom:** use `Terminal::cell()` e `font_size()`, nunca `theme::line_height()` direto, senão o mouse e o desenho
  saem do lugar no overkill. O tamanho da letra anda de 1/4 em 1/4 de ponto, para não encher a placa de vídeo.
- **Rodar o programa de testes sem o `cargo`** pede `DYLD_LIBRARY_PATH` com a pasta do DuckDB (em `target/duckdb-download`).
- **Olhar dentro da Mesa, dos Documentos ou dos Downloads faz o macOS pedir permissão.** O explorador só procura o `.git`
  delas depois de abertas.
- **O `Root` do gpui-component pinta um fundo sólido** na janela toda, e a transparência some. Abra janelas com
  `frame` (em `main.rs`), nunca com `Root::new` direto. Nas fotos não dá para ver a diferença de cara: atrás é tudo preto.
- **Nos testes, a janela nasce sem estar na frente:** use `activate_window` se isso importar. E os avisos do
  sistema só são registrados depois de `set_app_identity`.
- **Avisos do Mac só funcionam pelo `latty.app`.** Rodando o executável direto, são ignorados.
- **Duas sessões do Claude ao mesmo tempo:** a segunda usa `git worktree`. As seis partes vão juntas na cópia.
- **Os programas de linguagem não veem o que muda no disco por fora.** `Client::refresh` conta a eles
  antes de renomear e de pedir consertos. `apply_all` ainda confere cada trecho, e grava tudo ou nada.
- **Quem o editor chama (`Assist`) não pode ler o editor na hora**, porque ele está no meio de uma
  mudança, e o app cairia. Leia dentro da tarefa (`cx.spawn`).
- **`set_value` não avisa que o texto mudou:** depois dele, chame `doc.sync`.
- **Programas de linguagem só ligam depois de `lacode::lsp::enable`**, que o `main` chama. Nos testes,
  fica desligado, a não ser nos que pedem.
- **Colunas:** o programa pode contar em UTF-16, o editor conta em caracteres, e as mudanças são em
  bytes. Passe sempre por `edits.rs`, senão acento e emoji deslocam tudo.
- **Pelo Dock, o app não acha o Rust nem o `ty`.** `servers::user_path` pergunta o PATH ao shell.
- **A lista de sugestões fecha a cada letra** e só reabre com a resposta. Por isso `assist.rs` guarda a
  última e filtra na hora.
- **Testes com programas de verdade:** `ide_em_c` roda sempre (se houver `clangd`); `ide_em_rust` e
  `ide_em_python` só com `--ignored`. `foto_codigo` gera as fotos 20 a 26 e precisa do `ty`.
- **`mac.rs` depende do nome de uma classe interna do gpui.** Se mudar numa atualização, um teste falha.
- **A força do desfoque usa uma função do macOS que a Apple não documenta** (`CGSSetWindowBackgroundBlurRadius`), porque o
  gpui só liga e desliga. Se ela sumir, um teste falha e volta o desfoque do gpui, de força única. Mude o fundo da
  janela sempre por `workspace::set_background`, senão os dois desfoques se somam.
- **`on_mouse_move` só vale com o mouse em cima do elemento.** Para arrastar para fora, registre
  com `window.on_mouse_event` no `paint` (veja o terminal).
- **Depois de digitar, o GPUI ignora arquivos soltos na janela** até o mouse se mexer, e arrastar não conta como mexer.
  `Workspace::wake_mouse` contorna isso; o teste `arrastar_arquivos` cobre.
- **DuckDB (`ladata/src/db.rs`):** é uma biblioteca à parte, baixada na compilação para `target/duckdb-download`. O `build.rs` diz
  ao programa onde procurar, e o `bin/instalar` a leva junto; só `cargo build` não basta para o app abrir.
- **Imagem na placa de vídeo:** um lado acima de 8.000 pontos é reduzido (`lapdf/src/picture.rs`), e `drop_image` precisa ser
  chamado ao trocar, senão a memória só cresce. O gpui desenha SVG com o dobro do tamanho pedido.
- **Modo leitura (`lacode/src/reading.rs`):** é o mesmo tile e o mesmo `FileEditor`, só que o teclado fica com o texto formatado
  (`focus_handle` muda). O `intercept` da janela segura as teclas, para nenhuma escrever. Pôr o cursor no editor rouba o foco:
  depois disso, `show_reading_place` o devolve.
- **Texto antigo no meio do arquivo (`lacode/src/before.rs`):** o editor só abre linhas vazias (`SpacerProvider`); o texto é
  pintado por cima. Qualquer mudança no texto ou no commit fecha, senão o `Enter` trocaria o trecho errado.
- **Marcas ao lado da linha (`lacode/src/changes.rs`):** para saber de um commit feito por fora, o editor olha a data de
  `.git/logs/HEAD` a cada 700 ms. Uma linha marcada inclui a quebra dela: trecho vazio quer dizer "apagaram aqui".
- **`cfg!(test)` só vale na parte que está sendo testada:** a `base` não sabe que o latty está em teste.
- **Notebook: as letras são comandos só com o contexto `Notebook`.** Dentro da célula ele vira
  `NotebookEdit`. `notebook::bind_keys` vem por último, senão o `Shift+Enter` seria o do editor.
- **`serde_json` com `preserve_order`:** sem isso, salvar um notebook embaralharia o arquivo. Para tirar
  um campo, `shift_remove`.
- **Testes com `simulate_input` e maiúscula:** no editor e nas células, `Shift+letra` anda e não escreve.
- **Canto redondo não corta o conteúdo.** O espaço interno precisa crescer junto: `corner_pad`.
- **Atalho de uma letra só** (`a`, `c`, `espaço`): o contexto (`Explorer`, `Git`) fica só na
  lista, nunca em volta de um campo de texto, senão a letra não chega no campo.
- **O contexto mais de dentro ganha o atalho.** O editor (contexto `Input`) tem
  `Cmd+setas` e `Cmd+F` próprios. Por isso `bind_keys` registra cada atalho em `Latty` e
  em `Latty > Input`.
- **O gpui-component pega teclas da janela toda** (`Tab`, `Ctrl+C` no Linux...). No
  terminal elas são desligadas com `NoAction`. Tecla que não chega ao shell: olhe ali.
- **`KeyBinding::new` só aceita texto fixo** (`&'static str`), daí o `leak` em `with_mod`.
- **`set_cursor_position` do editor puxa o foco.** Ao recarregar do disco, devolvemos.
- **Sem Xcode:** a opção `runtime_shaders` compila os shaders ao abrir. Não tire.
- **Linhas e blocos (`│ ╭ █`)** são desenhados à mão em `paint_box`; com a fonte sobram frestas.
- **O tile em uso é sempre desenhado**, mesmo fora da tela: no GPUI, o que não é desenhado não recebe teclas.
- **`screencapture` não funciona** pelo Claude Code (falta permissão). Use o teste `foto`.
- **Na `foto`, uma tecla que depende da tela anterior** precisa de outro `shot`: ali a tela só
  é redesenhada entre um e outro.
- **Duas pastas de trabalho não podem dividir o `target`:** uma usa o que a outra compilou, e surgem erros sem
  sentido. Dê a cada uma o seu `CARGO_TARGET_DIR` (mas não ao rodar `bin/instalar`, que lê `target/`).
- **lagit: `--literal-pathspecs` estraga o `git stash push`:** os arquivos novos são guardados, mas não saem da pasta.
  Ali usamos `--no-literal-pathspecs`.
- **`git stash apply` que falha já pôs os arquivos novos na pasta.** `stash::restore` confere antes e limpa depois.
- **Um trecho sozinho precisa do número de linha refeito** (`hunks::only`), senão o git pode acertar um lugar parecido.
- **`git reset` sem caminho, numa junção, faz o git esquecer a junção.**
- **Terminal nos testes:** vive em outra thread, então use `wait`, que espera de verdade.
