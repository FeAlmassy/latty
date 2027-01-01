# Overkill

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
