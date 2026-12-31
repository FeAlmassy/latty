# LIDE (app próprio)

**L**azy **IDE**: terminal e IDE na mesma janela, em tiles, tudo no teclado.
Feita em Rust, para Mac e Linux.

É a sucessora da [Lide em Neovim](https://github.com/FeAlmassy/lide) (`~/lide`),
que continua funcionando até esta ficar melhor.

> Status: **v0.1.0, primeiro protótipo** (31/12/2026). Usada só no Mac até agora.

## Como abrir

```sh
lide-app                 # terminal na pasta atual
lide-app ~/meu-projeto   # abre a pasta no explorador
lide-app arquivo.txt     # abre o arquivo no editor
```

Depois de mudar o código: `cd ~/lide-app && cargo build --release`.

## Atalhos

No Linux, troque `Cmd` por `Alt`.

| Atalho | Ação |
|---|---|
| `Cmd + setas` | mudar de tile |
| `Cmd + Shift + setas` | mover o tile |
| `Cmd + =` / `Cmd + -` / `Cmd + 0` | aumentar / diminuir / largura padrão |
| `Cmd + F` | tela cheia |
| `Cmd + W` | fechar tile (pergunta se houver algo não salvo) |
| `Cmd + Enter` / `Cmd + Shift + Enter` | terminal ao lado / embaixo |
| `Cmd + Shift + C` | Claude Code (abre ou foca) |
| `Cmd + E` | explorador (mostra, foca, esconde) |
| `Cmd + S` | salvar |
| `Cmd + Shift + F` | buscar no arquivo |
| `Cmd + K` | todos os atalhos |
| `Cmd + Q` | sair |

**Editor:** sem modos, é só digitar. `Cmd+Z` desfaz, `Cmd+C/X/V`, `Shift+setas`
seleciona, `Alt+setas` anda por palavra, `Ctrl+A` / `Ctrl+E` vão ao começo / fim da linha.

**Explorador:** setas, `Enter` abre, `←` fecha a pasta, `.` mostra ocultos.

**Terminal:** é o seu zsh de sempre, com tudo do `~/.zshrc` (menu no Tab, sugestões,
cores, starship). `Shift+PageUp/PageDown` rola, `Cmd+C/V` copia e cola.

## Documentos

- [docs/ARQUITETURA.md](docs/ARQUITETURA.md): como o código funciona e as armadilhas
- [docs/DECISOES.md](docs/DECISOES.md): o que foi decidido e por quê
- [docs/ROTEIRO.md](docs/ROTEIRO.md): o que falta e limitações conhecidas
- [docs/DIARIO.md](docs/DIARIO.md): resumo de cada conversa
