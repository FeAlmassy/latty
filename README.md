# latty (lazy tty)

**Um terminal com tudo o que um dev precisa para não se distrair.**

Normalmente há uma janela para o terminal, outra para o editor de código, outra para o Git, outra para as notas, outra para o
PDF, e o dia passa pulando entre elas. No latty, tudo isso fica lado a lado na mesma janela, e você anda de um para o outro
pelo teclado.

- **Eficiência:** tudo se faz sem o mouse, e sem decorar modos e comandos como os do Vim. `Cmd + K` mostra os atalhos do que
  está em uso.
- **Performance:** feito em Rust, desenhado pela placa de vídeo. Um PDF de 1.059 páginas abre em 11 milésimos de segundo, e uma
  tabela de 1,5 milhão de linhas mostra o começo em 0,1 s.
- **Escalabilidade:** cada parte é um programa próprio, no seu repositório. Dá para crescer uma, ou criar outra, sem mexer no
  resto. E arquivos enormes não travam: o ladata lê do disco só o que aparece na tela.
- **Feito para trabalhar com o Claude:** a conversa fica num lado, e no outro aparece o que ele está mudando no código. Não
  gostou de um trecho? `F6` desfaz só aquele.

## O que tem dentro

| Parte | Para que serve | Pasta |
|---|---|---|
| **latty** | o terminal e a janela que junta tudo | `~/latty` |
| **lacode** | escrever e rodar código, e ler Markdown formatado | `~/lacode` |
| **lagit** | ver e guardar as versões do projeto, com o Git | `~/lagit` |
| **lanotes** | anotar ao lado do código | `~/lanotes` |
| **lapdf** | ler PDFs, voltando na página em que parou, e ver imagens | `~/lapdf` |
| **ladata** | abrir tabelas (CSV, Excel, Parquet) e bancos (SQLite, DuckDB), e fazer perguntas a eles com SQL | `~/ladata` |

As seis pastas precisam ficar lado a lado: o latty usa as outras para compilar.

## Por que não o VS Code?

O VS Code faz muito mais coisas e tem extensão para tudo. O latty é para quem quer algo mais simples e direto, com tudo no teclado.

## A história

O latty é um projeto pessoal, começado em 31/12/2026. Quem o criou não programa: decide cada detalhe, e o Claude escreve o código.
O nome é lazy + tty, o nome clássico do terminal no Unix, como em kitty e ghostty.

> Ainda é novo. Roda no Mac; o código também é feito para Linux, mas ainda não foi aberto num Linux de verdade.

## Como abrir

No Mac, pelo Spotlight (`Cmd + espaço`, escreva `latty`), pelo Launchpad ou pelo Dock. Ou num terminal:

```sh
latty                 # terminal na pasta atual, com a tela de início por cima
latty ~/meu-projeto   # abre o explorador já nessa pasta
latty arquivo.txt     # abre o arquivo no editor
```

Já dentro do latty, vá até a pasta com `cd` e use `lacode`, como se usa o `nvim .`. Abre na mesma janela:

```sh
lacode .              # abre o explorador já nesta pasta, com o teclado nele
lacode arquivo.rs     # abre o arquivo no editor (se não existir, é criado ao salvar)
```

Para pôr vários agentes para trabalhar, `overkill` abre uma janela só deles (veja [Overkill](#overkill)):

```sh
overkill              # na pasta atual
overkill ~/projeto    # em outra pasta
```

E `lagit` abre o Git, também na mesma janela:

```sh
lagit                 # Git da pasta atual (o mesmo que Cmd + G)
lagit ~/outro-projeto # Git de outra pasta, sem sair da atual
```

E `lanotes` abre as suas notas (o mesmo que `Cmd + N`). `lapdf livro.pdf` abre um PDF,
`lapdf foto.png` uma imagem e `ladata vendas.csv` uma tabela.

Fora do latty, o `lacode`, o `lagit`, o `lanotes`, o `lapdf` e o `ladata` abrem um latty novo.

Para instalar, ou depois de mudar o código: `~/latty/bin/instalar`. Ele compila e põe o `latty.app` em
`~/Applications`; o comando `latty` abre esse mesmo app.

### No Linux (Omarchy e Arch)

> Ainda não foi aberto num Linux de verdade: o código passa na conferência para Linux, mas espere ajustes.

O Omarchy já traz quase tudo. Num terminal:

```sh
gh auth login         # uma vez, porque os repositórios são privados
cd ~
gh repo clone FeAlmassy/latty
gh repo clone FeAlmassy/lacode
gh repo clone FeAlmassy/lagit
gh repo clone FeAlmassy/lanotes
gh repo clone FeAlmassy/lapdf
gh repo clone FeAlmassy/ladata
~/latty/bin/instalar  # se faltar algum pacote, diz qual comando rodar
```

Depois, abra pelo menu de programas ou com `latty`. Para atualizar: `git pull` nas seis pastas e `bin/instalar` de novo.

- A tecla principal é `Alt`. O Omarchy usa a `Super`, então os dois não brigam.
- A força do desfoque é a do Hyprland, na configuração dele.
- Os terminais usam o shell do sistema (no Omarchy, o bash). O menu do `Tab`, as sugestões e as cores do Mac vêm do zsh
  de lá, e não aparecem.

## Overkill

Uma janela só de agentes, para brainstorm e para construir muita coisa de uma vez. Abre com o comando `overkill`, ou com `k` na tela
de início. Primeiro você escolhe quantos terminais quer de cada agente (Claude, Gemini, GPT), de 0 a 4; `espaço` desmarca um que
você não usa. A escolha fica guardada, e também está nas preferências (`Cmd + ,`, aba Comportamento). O GPT começa desmarcado.

Os terminais ficam soltos num mapa:

| Atalho | Ação |
|---|---|
| `Cmd + setas` | andar pelos terminais |
| `Cmd + +` / `Cmd + -` | aproximar / afastar |
| `Cmd + 0` | ver tudo |
| `Cmd + F` | chegar perto do terminal em uso; de novo, ver tudo |
| `Cmd + Shift + setas` | empurrar o terminal |
| `Cmd + Shift + C` / `G` / `O` | mais um Claude / Gemini / GPT |
| `Cmd + Enter` | um terminal comum |
| `Cmd + W` / `Cmd + Q` | fechar o terminal / o overkill |
| `Cmd + Shift + W` | tirar da tela os subagentes que terminaram |
| `Cmd + L` | ligar o agente em uso a outro |
| `Cmd + Shift + L` | mandar agora a última resposta dele |
| `Cmd + J` | trazer para o projeto o que ele fez na cópia |

Com o mouse: arraste o fundo para andar, e o título para mudar um terminal de lugar. Dois dedos andam pelo mapa (em cima do
terminal em uso, rolam o texto dele), e a pinça ou `Cmd` + rolagem dá zoom. Quem espera você fica com a borda laranja e um sino.

**Subagentes:** quando o Claude ou o Gemini chama um subagente, aparece um painel embaixo dele, ligado por uma linha, com o que ele
está fazendo. É para ler: não dá para escrever nele. Ao terminar, encolhe e mostra a resposta; `Enter` (ou a setinha no título)
abre de novo, e `↑ ↓` rolam. `Cmd + setas` também andam por eles. Fechar um painel só o tira da tela: o trabalho continua.

**Ligações:** `Cmd + L` mostra os outros agentes; `Enter` liga, e a linha aparece. Com o mouse, arraste o elo do título até o outro
terminal. Quando o primeiro termina, a resposta dele chega **escrita** no outro, e você aperta `Enter` (ou edita antes). Se o outro
estiver trabalhando, ela espera, e a etiqueta da linha vira uma ampulheta. Para irem e voltarem, ligue um de cada lado. Um subagente
também pode ser ligado a outro agente. Cada ligação pode ser "sozinho, até 5 vezes": aí ela aperta o `Enter`, menos se você já tiver
algo escrito ali, e na quinta vez volta a ser com você. O GPT recebe, mas não manda.

**Cópias:** sem elas, todos trabalham na mesma pasta: cuidado ao pedir a dois que mexam no mesmo arquivo. Marque "Uma cópia do projeto
para cada um" no menu, e cada agente ganha uma pasta ao lado do projeto (`projeto-claude-1`). Precisa de Git, e as mudanças ainda sem
commit não vão junto. `Cmd + J` mostra o que ele mudou, e `Enter` traz: um commit na cópia e a junção no projeto. Se dois mexeram no
mesmo lugar, abre o lagit para você escolher. Ao fechar, a cópia sem nada de novo some; com trabalho, fica, e o próximo agente
continua nela.

Fechar a janela fecha os agentes, sem perguntar.

## Atalhos

No Linux, troque `Cmd` por `Alt`.

| Atalho | Ação |
|---|---|
| `Cmd + ,` | menu iniciar e aparência |
| `Cmd + P` | buscar arquivo pelo nome |
| `Cmd + T` | buscar texto no projeto inteiro |
| `Cmd + Shift + P` | todos os comandos |
| `Cmd + J` | menu com os atalhos do tile em uso |
| `Cmd + setas` | mudar de tile |
| `Cmd + Shift + setas` | mover o tile |
| `Cmd + =` / `Cmd + -` / `Cmd + 0` | aumentar / diminuir / largura padrão |
| `Cmd + F` | tela cheia |
| `Cmd + W` | fechar tile (pergunta se houver algo não salvo) |
| `Cmd + Enter` / `Cmd + Shift + Enter` | terminal ao lado / embaixo |
| `Cmd + Shift + C` | Claude Code (abre ou foca) |
| `Cmd + Shift + G` | Gemini (abre ou foca) |
| `Cmd + Shift + O` | GPT (abre ou foca) |
| `Cmd + E` | explorador (mostra, foca, esconde) |
| `Cmd + G` | Git (mostra, foca, esconde) |
| `Cmd + N` | notas (mostra, foca, esconde) |
| `Cmd + Shift + N` | nota nova |
| `Cmd + R` | o que o Claude mudou desde o seu último pedido |
| `Cmd + S` | salvar |
| `Cmd + Shift + F` | buscar no arquivo, ou no que já passou no terminal |
| `F5` ou `Shift + Enter` | salvar e rodar o arquivo aberto; num `.md`, ler formatado |
| `Ctrl + espaço` | abrir as sugestões |
| `F1` | explicar o nome no cursor |
| `F12` / `Shift + F12` | ir para a definição / onde é usado |
| `Cmd + B` | voltar para onde estava |
| `F2` | renomear em todo o projeto |
| `F6` | como este trecho era no último commit; ali, `Enter` desfaz só ele e `Esc` fecha |
| `F7` / `Shift + F7` | próxima mudança desde o último commit / mudança anterior |
| `F8` / `Shift + F8` | próximo erro / erro anterior |
| `Cmd + .` | consertos sugeridos |
| `Cmd + /` | comentar a linha |
| `Cmd + K` | menu de atalhos |
| `Cmd + L` / `Cmd + Shift + L` | no tutorial: pular o passo / sair |
| `Cmd + Q` | sair |

**Terminal novo, Claude Code, Gemini e GPT:** abrem na pasta em que você está: a do terminal em uso (acompanha o `cd`) ou a do
arquivo aberto.

**Telas de início:** o latty abre com o nome em letras grandes e o que dá para fazer: a letra da linha escolhe, as setas e
o `Enter` também, `u` começa o tutorial, `,` leva às preferências e `Esc` vai direto ao terminal. Ao lado do nome sobem uns z, como no LazyVim, em todas as telas de início. Ao abrir uma pasta, a lacode se apresenta
ao lado do explorador até você abrir um arquivo ou outro tile. O lagit se apresenta na primeira vez que abre em cada janela, e sai
na primeira tecla, que já faz o que sempre faz. A lanotes faz o mesmo. Nas telas de início e no menu iniciar, cada parte
aparece pelo nome: `e` lacode (abre o explorador), `g` lagit e `n` lanotes. Para desligar todas: "Telas de início ao abrir", no menu iniciar.

**Tutorial:** letra `u` na tela de início ou no menu iniciar, ou "Tutorial" em todos os comandos. Um cartão embaixo dos
tiles pede um atalho por vez, e avança quando você o usa na janela de verdade: abrir, trocar de tile, mover, empilhar,
largura, tela cheia, fechar, explorador, busca, Git e a lista de atalhos.

**Menu iniciar (`Cmd + ,`):** três abas: Começar, Aparência e Comportamento. `Tab` troca de aba. Para as listas ficarem
curtas, algumas letras não aparecem, mas funcionam: `b` busca arquivo, `m` Gemini e `o` GPT (nas duas telas), e `x`
busca texto (só no menu).

**Continuar de onde parei:** primeiro item da tela de início e do menu iniciar (letra `r`). Traz de volta os tiles da última
vez, com as larguras, a pasta de cada terminal, os arquivos, o Git e o Claude na última conversa. Não
voltam os programas que estavam rodando, o texto dos terminais nem as variáveis dos notebooks.

**Gemini:** usa o Antigravity CLI (comando `agy`), o programa do Google que substituiu o Gemini CLI.
Instalar: `brew install --cask antigravity-cli`. Na primeira vez ele pede para entrar com a conta Google.
Para usar outro programa, mude `gemini` nas preferências.

**GPT:** usa o Codex CLI (comando `codex`), da OpenAI. Instalar: `brew install --cask codex`, ou no Omarchy
`sudo pacman -S openai-codex`. Na primeira vez
ele pede para entrar com a conta do ChatGPT. Para usar outro programa, mude `gpt` nas preferências.

**Barra de baixo:** mostra onde o teclado está (TERMINAL, IDE, EXPLORADOR, GIT, CLAUDE, GEMINI, GPT...). Num
terminal, acompanha o programa que está rodando, mesmo chamado à mão, e volta a TERMINAL quando ele fecha. Mostra também a
branch, quantos arquivos mudaram e o que falta enviar ou baixar. Acompanha o `cd` do terminal e
avisa quando a pasta não é um repositório.

No editor, ao lado de IDE, aparece o que as teclas estão fazendo: **INSERÇÃO** (escrevendo), **NORMAL**
(depois do `Esc` ou de andar), **ANDAR** (Shift segurado) e **PULAR**. É só informação: no
NORMAL, digitar escreve do mesmo jeito.

**Menu de atalhos (`Cmd + K`):** uma aba para cada parte do latty, e abre na do tile em uso. `←` `→`
trocam de aba. O `Cmd + J` lista só os do tile em uso, para escolher: no terminal ele **escreve** o
comando (`ls`, `cd`, `mkdir`...), e o `Enter` é sempre seu.

**Shift segurado, no editor** (as maiúsculas ficam com o Caps Lock; símbolos como `(` e `?` seguem normais):

| Tecla | Ação |
|---|---|
| `W` `A` `S` `D` | andar |
| `Q` / `E` ou `←` / `→` | palavra anterior / próxima |
| `↑` / `↓` | começo / fim da linha |
| `Option` + letras, ou + `←` `→` | selecionar (no Linux, `Ctrl`) |
| `R` / `F` | mover a linha para cima / para baixo |
| `C` / `X` | duplicar / apagar a linha |
| `V` | selecionar o próximo igual, para mudar todos juntos |
| `G` | pular: digite as primeiras letras do lugar e depois a letra laranja |

As teclas mudam na parte `[andar]` do `config.toml`. Vale só no texto do editor: nas buscas, no
terminal e no Git, o Shift continua fazendo maiúsculas.

**Copiar com o mouse:** o que você seleciona já fica copiado, no terminal e no editor. Para
limitar ao terminal ou desligar, use o menu iniciar.

**Buscas:** aceitam pedaços do nome e ignoram acentos. `wrks` acha `workspace.rs`.
A de texto (`Cmd + T`) procura exatamente o que você escreveu, sem ligar para acentos e maiúsculas,
nos arquivos salvos; `Enter` abre na linha. As duas olham o projeto da pasta em uso e pulam o que o
`.gitignore` manda.

**Editor:** sem modos, é só digitar. `Cmd+Z` desfaz, `Cmd+C/X/V`, `Shift+↑ ↓`
(ou `Ctrl+A` / `Ctrl+E`) vai ao começo / fim da linha, `Alt+setas` anda por palavra.

**Ajuda no código:** sugestões enquanto digita (`↑ ↓` escolhe, `Enter` aceita), erros sublinhados,
explicações, renomear e consertos. O erro da linha do cursor aparece na barra de baixo, no lugar do nome do arquivo, e
a barra de baixo conta erros e avisos. Precisa do programa de cada linguagem:

| Linguagem | No Mac | No Omarchy |
|---|---|---|
| Rust | `rustup component add rust-analyzer` | `sudo pacman -S rust-analyzer` |
| Python | `brew install ty ruff` | `sudo pacman -S ty ruff` |
| C e C++ | `xcode-select --install` (traz o `clangd`) | já vem (`clang`) |

Salvar também arruma a formatação. Em C e C++, só se o projeto tiver um `.clang-format`. Os dois se
desligam no menu iniciar. Código de bibliotecas abre só para leitura.

**Rodar (`F5`):** Rust, Python, C, C++, shell, JavaScript, Go e Lua, num terminal ao lado; `Enter`
fecha quando terminar. Projeto Rust sem programa principal roda os testes. Python usa o `.venv` do
projeto, se houver.

No Mac, as teclas `F1` a `F12` podem precisar do `fn` junto.

**Explorador:** setas, `Enter` abre, `←` fecha a pasta, `a` cria (termine com `/` para
pasta), `r` renomeia, `d` manda para a Lixeira, `.` mostra ocultos.
A árvore mostra a sua pasta pessoal inteira (ou o disco, se a pasta estiver fora dela), já aberta na pasta do projeto, que
tem o nome em negrito. A busca, o Git e os terminais novos seguem essa pasta. `Shift+C` faz da pasta escolhida a do projeto
e `-` passa para a de cima; a árvore continua inteira. `lacode .` de novo volta a ela.
Ícone laranja é a raiz de um repositório git; metade laranja, uma pasta dentro dele; azul, uma pasta sem git.

**Git:** `1` mudanças, `2` branches, `3` histórico, `4` guardadas, `5` Claude (ou `← →`). Nas branches, `Enter` troca, `n` cria,
`m` junta a escolhida na atual e `d` apaga. O histórico fica sempre à vista, com o desenho das branches; laranja = ainda não enviado. `u` desfaz o último
commit, e `i` inverte o escolhido. Nas mudanças, `espaço` marca o arquivo para o commit, `a` marca tudo, `d` descarta (a versão atual vai para a Lixeira), `c` faz o commit, `p` envia,
`b` baixa, `Enter` abre o arquivo na linha que mudou, `Shift+↑↓` rola as mudanças.
Caixinha verde = marcado. `t` entra no arquivo para marcar ou descartar só um trecho, e é onde se resolvem
conflitos: `e` fica com o desta branch, `o` com o da outra, `j` com os dois; `x` desiste da junção. `g` guarda tudo para
depois. Mais no [README do lagit](https://github.com/FeAlmassy/lagit).

**Notas:** ficam ao lado do código, e se salvam sozinhas. `Cmd + N` mostra e esconde, sempre na nota em que você estava. Na
lista, `n` cria, `Enter` escreve, `/` busca e `d` apaga. Na nota, `Cmd + D` faz da linha uma tarefa e depois a marca como feita,
e `Esc` volta à lista. São arquivos de texto em `~/Notas`, então o Claude também pode ler e marcar. Mais no
[README da lanotes](https://github.com/FeAlmassy/lanotes).

**PDFs:** abrem num tile, pelo explorador, pelo `Cmd + P` ou com `lapdf livro.pdf`, sempre na página em que você parou. `m`
marca a página, `v` mostra só as marcadas, e `g` vai para uma página. Mais no
[README do lapdf](https://github.com/FeAlmassy/lapdf).

**Tabelas:** CSV, TSV, Excel, `ods`, Parquet e DuckDB abrem num tile, pelo explorador, pelo `Cmd + P`, com `Cmd + clique` no
terminal ou com `ladata vendas.csv`. `/` filtra (`idade > 30`, `cidade = Recife`), `o` ordena, `g` mostra o gráfico da coluna,
`Enter` a linha inteira, e `t` abre o CSV como texto. Só mostra, nunca muda o arquivo. O resto está no README do ladata.

**SQL:** `s` numa tabela abre o SQL dela, com um comando pronto. Nos arquivos `.sql`, `F5` roda o comando do cursor, `F4` traz exemplos
com as suas colunas, `F3` mostra as tabelas e `F2` escolhe o banco (SQLite ou DuckDB). As planilhas da mesma pasta já são tabelas.
O banco fica protegido: `F9` libera mudanças, e guarda uma cópia antes. Mais no [README do ladata](https://github.com/FeAlmassy/ladata).

**Imagens:** abrem num tile, pelo explorador, pelo `Cmd + P`, com `Cmd + clique` no terminal ou com `lapdf foto.png`. `← →` passam
as outras da pasta, `=` e `-` mudam o tamanho, `0` volta a caber no tile, `1` mostra o tamanho real e `Cmd + C` copia. Abre PNG,
JPG, GIF (animado), WebP, SVG, BMP, TIFF e ICO; no Mac, também as fotos do iPhone (HEIC) e AVIF. No SVG, `t` abre o texto.

**Terminal:** é o seu zsh de sempre, com tudo do `~/.zshrc` (menu no Tab, sugestões,
cores). O prompt é só um `❯`: verde se deu certo, vermelho se deu erro. O do seu
Starship volta desligando "Prompt minimalista" no menu iniciar. `Shift+PageUp/PageDown` rola, `Cmd+C/V` copia e cola.

**Arrastar arquivos e prints:** solte num terminal e o caminho aparece escrito na linha, sem apertar `Enter`. No Claude Code,
uma imagem vira `[Image #1]`, e é só escrever o pedido. Nos outros tiles, soltar abre o arquivo ou a pasta. O print arrastado
direto da miniatura do Mac ganha uma cópia em `~/.cache/latty/arrastados`, porque o original some; cópias com mais de 7 dias são apagadas.

**Marcas ao lado da linha:** mostram o que mudou no arquivo desde o último commit. Verde = linha nova, amarelo = linha mudada,
vermelho = havia linhas ali e foram apagadas. Aparecem enquanto você digita ou o Claude mexe, e somem com o commit. Um arquivo
que ainda não entrou em nenhum commit fica sem marcas. `F6` abre o texto antigo em vermelho, logo acima da mudança: `Enter` volta só
aquele trecho (sem salvar, e `Cmd + Z` se arrepende), `F7` leva à próxima ainda mostrando o antigo, e qualquer outra tecla fecha.

**Modo leitura (`F5` num arquivo `.md`):** mostra o texto formatado, com tabelas, imagens e código colorido, e nenhuma tecla
escreve. `↑ ↓` rolam, `espaço` e `Shift + espaço` passam a página, `Home` e `End` vão às pontas. Um clique num link abre a página,
a parte do texto ou o outro arquivo (`Cmd + B` volta). `F5` ou `Esc` voltam a escrever. Se o Claude mudar o arquivo, o texto se atualiza.

**Arquivo `main.rs` novo ou vazio:** já vem com o `fn main()`, e o cursor dentro dele.

**Buscar no terminal (`Cmd + Shift + F`):** procura nas últimas 10 mil linhas, sem ligar para acentos e maiúsculas, a
partir do mais recente. `Enter` ou `↑` vai para o anterior, `Shift + Enter` ou `↓` para o seguinte. `Esc` fecha e deixa a tela
onde está; voltar a escrever no terminal leva ao fim. Em programas de tela cheia (`vim`, `htop`), procura só no que está à vista.

**Links:** segure o `Cmd` e clique para abrir no navegador. Com o `Cmd` segurado, o link embaixo
do mouse fica sublinhado. Vale nos terminais (também no Claude, no Gemini e no GPT), no editor e nos
notebooks. No texto formatado de um notebook, basta clicar.

**Arquivos no terminal:** o `Cmd` + clique também abre no editor um arquivo citado na tela, na linha certa se ela
vier junto (`src/app.py:42`). Só fica sublinhado o que existe de verdade.

**O que o Claude mudou:** `Cmd + R` mostra só o que mudou desde o seu último pedido. `espaço` aceita o arquivo, `a` aceita
tudo, `d` desfaz, `t` escolhe trechos e `v` compara com um pedido antes. Vale para o Claude aberto com
`Cmd + Shift + C`.

**Avisos:** quando um comando de mais de 10 segundos termina, um arquivo rodado com `F5` acaba, ou o Claude
termina ou pede permissão, o latty avisa. Com ele na frente, aparece um sino laranja no nome do tile, na barra de
cima; em outro programa, vem um aviso do Mac, e clicar nele leva ao tile. O tile que você está olhando não
avisa. O Mac pede permissão na primeira vez. Para desligar, use "Avisar quando algo terminar" no menu iniciar.
No Gemini e no GPT só há aviso se eles tocarem o sino do terminal.

## Notebooks Python

Abra um `.ipynb` como qualquer arquivo. Para começar um novo, crie no explorador um arquivo que termine
em `.ipynb`. As teclas são as do Jupyter: `Enter` escreve na célula e `Esc` volta à lista de células.

| Atalho | Ação |
|---|---|
| `Shift + Enter` / `Ctrl + Enter` | rodar e ir para a próxima / rodar e ficar |
| `F5` | rodar tudo (para no primeiro erro) |
| `a` / `b` | célula nova acima / abaixo |
| `d d` / `z` | apagar / trazer de volta |
| `x` `c` `v` | recortar, copiar e colar a célula |
| `m` / `y` | virar texto / virar código |
| `Option + ↑ ↓` | mover a célula |
| `o` / `Shift + C` | ver o resultado inteiro / copiar o resultado |
| `i i` / `0 0` | parar / reiniciar o Python |

As letras valem fora da célula. Tabelas do pandas e gráficos do matplotlib aparecem embaixo do código.
`%pip install`, `!comando` e `%%time` funcionam; não é preciso instalar o Jupyter.

**Qual Python:** o do ambiente mais perto do notebook (`.venv`, ou outra pasta de ambiente); sem nenhum,
o do sistema. A barra de baixo diz qual. Para criar um, no terminal, na pasta do projeto:
`python3 -m venv .venv`, e depois `0 0` no notebook.

## Preferências

Tema (Mocha, Tokyo Night, Gruvbox, Latte e Papel), transparência, desfoque, cantos, fonte e prompt
mudam na hora pelo menu iniciar (`Cmd + ,`). O desfoque vai de 0 a 100%, com `←` e `→`, e só aparece se houver
alguma transparência; no Linux, só liga e desliga. A ajuda
no código (`inteligencia`) e o `formatar_ao_salvar` também ficam lá, assim como os `avisos`.
O resto (tecla principal, larguras, animação) fica em `~/.config/latty/config.toml`; o modelo
é o `config.exemplo.toml`.

## Documentos

- [docs/ARQUITETURA.md](docs/ARQUITETURA.md): como o código funciona e as armadilhas
- [docs/DECISOES.md](docs/DECISOES.md): o que foi decidido e por quê
- [docs/ROTEIRO.md](docs/ROTEIRO.md): o que falta e limitações conhecidas
- [docs/DIARIO.md](docs/DIARIO.md): resumo de cada conversa
