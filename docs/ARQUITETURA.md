# Arquitetura

## Peças de fora
| Peça | Papel |
|---|---|
| `gpui` + `gpui_platform` 0.3 | janela, desenho pela placa de vídeo, teclado (base do Zed) |
| `gpui-component` 1.2 | editor de código, busca, cores por Tree-sitter |
| `alacritty_terminal` 0.26 | motor do terminal: roda o shell e interpreta a saída |

## Arquivos
| Arquivo | O que faz |
|---|---|
| `src/main.rs` | argumentos, cria a janela |
| `src/workspace.rs` | junta tudo: tiles, barra, atalhos (`bind_keys`), perguntas, ajuda |
| `src/strip.rs` | a fita de tiles, só matemática, sem tela |
| `src/terminal.rs` | tile de terminal: processo, texto/acentos, mouse, desenho |
| `src/keys.rs` | tecla → bytes que o terminal espera (clássico e protocolo kitty) |
| `src/editor.rs` | tile de arquivo: ler, salvar, vigiar o disco |
| `src/explorer.rs` | árvore de arquivos |
| `src/theme.rs`, `src/theme.json` | cores e fonte; o JSON é do editor |
| `src/app_tests.rs` | testes da Lide inteira, apertando teclas, e as fotos |

## Como as coisas acontecem
- **Tiles:** `Strip` guarda colunas, foco e larguras. `Strip::layout` devolve a posição
  de todos, inclusive os fora da tela. `Workspace::animate` desliza até lá em 180 ms.
  Tile fora da tela não é desenhado, mas o processo dele continua.
- **Sobra de espaço:** vai para o último editor, menos se ele for a coluna focada que o
  usuário redimensionou (senão `Cmd =` não faria nada).
- **Terminal:** uma thread lê o shell e manda avisos por um canal. A interface junta os
  avisos e redesenha uma vez. `snapshot` copia a tela, agrupando letras do mesmo estilo.
- **Digitação no terminal:** teclas especiais passam por `keys.rs`. Texto comum vem do
  sistema (`EntityInputHandler`), por isso acentos funcionam.
- **Arquivos:** a cada 700 ms o editor olha se o arquivo mudou no disco. Sem edição
  pendente, recarrega. Com edição, avisa no título e pergunta antes de salvar por cima.

## Armadilhas
- **O contexto mais de dentro ganha o atalho.** O editor (contexto `Input`) tem
  `Cmd+setas` e `Cmd+F` próprios. Por isso `bind_keys` registra cada atalho em `Lide` e
  em `Lide > Input`.
- **O gpui-component pega teclas da janela toda** (`Tab`, `Ctrl+C` no Linux...). No
  terminal elas são desligadas com `NoAction`. Tecla que não chega ao shell: olhe ali.
- **`KeyBinding::new` só aceita texto fixo** (`&'static str`), daí a macro `with_mod!`.
- **`set_cursor_position` do editor puxa o foco.** Ao recarregar do disco, devolvemos.
- **Sem Xcode:** a opção `runtime_shaders` compila os shaders ao abrir. Não tire.
- **Linhas e blocos (`│ ╭ █`)** são desenhados à mão em `paint_box`; com a fonte sobram frestas.
- **`screencapture` não funciona** pelo Claude Code (falta permissão). Use o teste `foto`.
- **Terminal nos testes:** vive em outra thread, então use `wait`, que espera de verdade.
