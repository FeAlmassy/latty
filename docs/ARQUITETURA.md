# Arquitetura

## Peças de fora
| Peça | Papel |
|---|---|
| `gpui` + `gpui_platform` 0.3 | janela, desenho pela placa de vídeo, teclado (base do Zed) |
| `gpui-component` 1.2 | editor de código, busca, cores por Tree-sitter |
| `alacritty_terminal` 0.26 | motor do terminal: roda o shell e interpreta a saída |

## Partes
`tpp` usa `lide` e `lagit`; os três usam `tpp-base`. A Lide e o lagit não se conhecem.
Quando um deles quer abrir um arquivo, emite `tpp_base::OpenFile` e o tpp decide onde.
As versões das bibliotecas ficam num lugar só: `[workspace.dependencies]` do tpp.

| Arquivo | O que faz |
|---|---|
| `src/main.rs` | argumentos, cria a janela |
| `src/workspace.rs` | junta tudo: tiles, barras, atalhos (`bind_keys`), `commands()`, o que abre por cima (`Overlay`) |
| `src/menu.rs` | menu iniciar e aparência |
| `src/strip.rs` | a fita de tiles, só matemática, sem tela |
| `src/terminal.rs` | tile de terminal: processo, texto/acentos, mouse, desenho |
| `src/tips.rs` | dicas do terminal, do Claude e do editor (as do Git e do explorador vêm de lá) |
| `src/prompt.toml` | o prompt minimalista (Starship) |
| `src/ansi.rs` | cores pedidas pelos programas → cores do tema |
| `src/keys.rs` | tecla → bytes que o terminal espera (clássico e protocolo kitty) |
| `src/app_tests.rs` | testes do tpp inteiro, apertando teclas, e as fotos |
| `base/src/config.rs` | preferências (`~/.config/tpp/config.toml`): ler, mudar na hora, gravar |
| `base/src/theme.rs`, `theme.json` | cores, fonte, cantos; o JSON é do editor |
| `base/src/picker.rs` | lista com campo de busca (arquivos, comandos, fontes) |
| `base/src/fuzzy.rs` | dá nota a cada resultado da busca |
| `base/src/trash.rs` | manda para a Lixeira |
| `base/src/ask.rs` | pergunta de uma linha dentro de um tile |
| `~/lide/src/editor.rs` | tile de arquivo: ler, salvar, vigiar o disco |
| `~/lide/src/explorer.rs` | árvore de arquivos: navegar, criar, renomear, Lixeira |
| `~/lide/src/files.rs` | lista os arquivos do projeto para a busca |
| `~/lide/src/search.rs` | busca de texto no projeto |
| `~/lagit/src/git.rs` | conversa com o programa `git`, sem tela |
| `~/lagit/src/view.rs` | tile de Git: abas de mudanças, branches e histórico |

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
- **Por cima dos tiles:** só uma coisa por vez, em `Overlay`. `sync` fecha o que estiver aberto e
  devolve o teclado ao tile; por isso toda ação que muda de tile também fecha o menu.
- **Busca de texto:** o `Picker` com `searching` só avisa o que foi digitado (`Query`); `find_text`
  espera 120 ms, busca em segundo plano e devolve com `set_results`. Cada letra para a busca anterior.
- **Onde buscar:** `Workspace::project`, o repositório da pasta em uso.
- **Comando novo:** ação em `actions!`, tecla em `bind_keys`, linha em `commands()` (aparece
  sozinha na paleta e na ajuda) e o que fazer no `render`.
- **Dicas:** cada tile tem uma lista de `tpp_base::Tip`. A mesma lista vira a barra (`render_tips`) e
  o menu do `Cmd+J`. A barra tem altura fixa para os terminais não mudarem de tamanho.
- **Pasta em uso:** `Workspace::folder`. No terminal, pergunta ao sistema a pasta do processo do
  shell (`folder_of`). `read_git` lê o git dela a cada 2 s e ao mudar de tile; o lagit avisa com
  `Worked` quando termina um comando.
- **Aparência:** `config::set` + `theme::init` + redesenhar. Só o programa de verdade chama
  `config::load`; sem isso (nos testes) nada é lido nem gravado na pasta do usuário.
- **Prompt:** o tpp grava `~/.cache/tpp/prompt.toml` e aponta `STARSHIP_CONFIG` para ele. Os
  dotfiles do usuário não são tocados. Vale para terminais abertos depois da mudança.
- **Git:** a cada 2 s, com a janela ativa, o tile lê o estado de novo. Comandos rodam em segundo
  plano, um por vez, e nunca pedem senha (falham com erro). `--no-optional-locks` evita
  atrapalhar o Claude usando o git ao mesmo tempo.

## O app do Mac
- `bin/instalar` monta o `tpp.app` com `assets/Info.plist` e `assets/tpp.icns`. O ícone é desenhado
  por `assets/icone.swift`; mudou o desenho, gere o `.icns` de novo (`sips` e `iconutil`).
- `src/mac.rs` faz o "Encerrar" do Dock perguntar sobre arquivos não salvos.
- Aberto pelo Dock não há `LANG` nem o PATH do usuário: o terminal define o idioma, e o PATH vem do
  shell (`-l -i`). O lagit roda fora do shell, só com o PATH básico do Mac.

## Armadilhas
- **`mac.rs` depende do nome de uma classe interna do gpui.** Se mudar numa atualização, um teste falha.
- **`on_mouse_move` só vale com o mouse em cima do elemento.** Para arrastar para fora, registre
  com `window.on_mouse_event` no `paint` (veja o terminal).
- **`cfg!(test)` só vale na parte que está sendo testada:** a `base` não sabe que o tpp está em teste.
- **Canto redondo não corta o conteúdo.** O espaço interno precisa crescer junto: `corner_pad`.
- **Atalho de uma letra só** (`a`, `c`, `espaço`): o contexto (`Explorer`, `Git`) fica só na
  lista, nunca em volta de um campo de texto, senão a letra não chega no campo.
- **O contexto mais de dentro ganha o atalho.** O editor (contexto `Input`) tem
  `Cmd+setas` e `Cmd+F` próprios. Por isso `bind_keys` registra cada atalho em `Tpp` e
  em `Tpp > Input`.
- **O gpui-component pega teclas da janela toda** (`Tab`, `Ctrl+C` no Linux...). No
  terminal elas são desligadas com `NoAction`. Tecla que não chega ao shell: olhe ali.
- **`KeyBinding::new` só aceita texto fixo** (`&'static str`), daí o `leak` em `with_mod`.
- **`set_cursor_position` do editor puxa o foco.** Ao recarregar do disco, devolvemos.
- **Sem Xcode:** a opção `runtime_shaders` compila os shaders ao abrir. Não tire.
- **Linhas e blocos (`│ ╭ █`)** são desenhados à mão em `paint_box`; com a fonte sobram frestas.
- **`screencapture` não funciona** pelo Claude Code (falta permissão). Use o teste `foto`.
- **Na `foto`, uma tecla que depende da tela anterior** precisa de outro `shot`: ali a tela só
  é redesenhada entre um e outro.
- **Terminal nos testes:** vive em outra thread, então use `wait`, que espera de verdade.
