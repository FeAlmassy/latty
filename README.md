# tpp (terminal plus plus)

Terminal, IDE e Git na mesma janela, em tiles, tudo no teclado.
Feito em Rust, para Mac e Linux. O nome é provisório.

São três partes, cada uma no seu repositório:

| Parte | O que é | Pasta |
|---|---|---|
| **tpp** | o terminal e a janela que junta tudo | `~/tpp` |
| **Lide** | a IDE: editor, explorador e busca de arquivos | `~/lide` |
| **lagit** | o Git | `~/lagit` |

As três pastas precisam ficar lado a lado: o tpp usa as outras duas para compilar.

> Status: **v0.7.0, protótipo** (31/12/2026). Usado só no Mac até agora.

## Como abrir

No Mac, pelo Spotlight (`Cmd + espaço`, escreva `tpp`), pelo Launchpad ou pelo Dock. Ou num terminal:

```sh
tpp                 # terminal na pasta atual, com o menu iniciar por cima
tpp ~/meu-projeto   # abre a pasta no explorador
tpp arquivo.txt     # abre o arquivo no editor
```

Para instalar, ou depois de mudar o código: `~/tpp/bin/instalar`. Ele compila e põe o `tpp.app` em
`~/Applications`; o comando `tpp` abre esse mesmo app.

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
| `Cmd + E` | explorador (mostra, foca, esconde) |
| `Cmd + G` | Git (mostra, foca, esconde) |
| `Cmd + S` | salvar |
| `Cmd + Shift + F` | buscar no arquivo |
| `Cmd + K` | todos os atalhos |
| `Cmd + Q` | sair |

**Barra de baixo:** mostra onde o teclado está (TERMINAL, IDE, EXPLORADOR, GIT, CLAUDE...), a
branch, quantos arquivos mudaram e o que falta enviar ou baixar. Acompanha o `cd` do terminal e
avisa quando a pasta não é um repositório.

**Barra de atalhos:** logo acima, os principais comandos do tile em uso (`ls`, `cd`, `mkdir`... no
terminal). Clicar, ou escolher pelo `Cmd + J`, **escreve** o comando; o `Enter` é sempre seu.

**Copiar com o mouse:** o que você seleciona já fica copiado, no terminal e no editor. Para
limitar ao terminal ou desligar, use o menu iniciar.

**Buscas:** aceitam pedaços do nome e ignoram acentos. `wrks` acha `workspace.rs`.
A de texto (`Cmd + T`) procura exatamente o que você escreveu, sem ligar para acentos e maiúsculas,
nos arquivos salvos; `Enter` abre na linha. As duas olham o projeto da pasta em uso e pulam o que o
`.gitignore` manda.

**Editor:** sem modos, é só digitar. `Cmd+Z` desfaz, `Cmd+C/X/V`, `Shift+setas`
seleciona, `Alt+setas` anda por palavra, `Ctrl+A` / `Ctrl+E` vão ao começo / fim da linha.

**Explorador:** setas, `Enter` abre, `←` fecha a pasta, `a` cria (termine com `/` para
pasta), `r` renomeia, `d` manda para a Lixeira, `-` sobe uma pasta, `Shift+C` entra na
pasta, `.` mostra ocultos.

**Git:** `1` mudanças, `2` branches, `3` histórico (ou `← →`). Nas branches, `Enter` troca, `n` cria,
`m` junta a escolhida na atual e `d` apaga. No histórico, laranja = ainda não enviado. Nas mudanças, `espaço` marca o arquivo para o commit, `a` marca tudo, `d` descarta (a versão atual vai para a Lixeira), `c` faz o commit, `p` envia,
`b` baixa, `Enter` abre o arquivo na linha que mudou, `Shift+↑↓` rola as mudanças.
Verde = marcado, vermelho = ainda não.

**Terminal:** é o seu zsh de sempre, com tudo do `~/.zshrc` (menu no Tab, sugestões,
cores). O prompt é só um `❯`: verde se deu certo, vermelho se deu erro. O do seu
Starship volta desligando "Prompt minimalista" no menu iniciar. `Shift+PageUp/PageDown` rola, `Cmd+C/V` copia e cola.

## Preferências

Transparência, desfoque, cantos, fonte e prompt mudam na hora pelo menu iniciar (`Cmd + ,`).
O resto (tecla principal, larguras, animação) fica em `~/.config/tpp/config.toml`; o modelo
é o `config.exemplo.toml`.

## Documentos

- [docs/ARQUITETURA.md](docs/ARQUITETURA.md): como o código funciona e as armadilhas
- [docs/DECISOES.md](docs/DECISOES.md): o que foi decidido e por quê
- [docs/ROTEIRO.md](docs/ROTEIRO.md): o que falta e limitações conhecidas
- [docs/DIARIO.md](docs/DIARIO.md): resumo de cada conversa
