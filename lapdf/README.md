# lapdf

Os PDFs de estudo do [latty](https://github.com/FeAlmassy/latty), no teclado. É uma parte do latty. O livro sempre volta na
página em que você parou, e dá para marcar páginas e ver só elas. O arquivo do PDF nunca é alterado.

Abre ao escolher o PDF no explorador ou na busca, com `Cmd + clique` no terminal, ou com `lapdf livro.pdf`.

| Tecla | Ação |
|---|---|
| `m`, ou clique na fita do canto | marcar ou desmarcar a página |
| `v` | ver só as marcadas; de novo, o livro todo |
| `n` / `b` | próxima marcada / anterior |
| `← →` | página anterior / próxima |
| `↑ ↓`, `espaço`, `Shift + espaço` | rolar um pouco / uma tela |
| `g` | ir para uma página |
| `Home` / `End` | começo / fim |
| `=` `-` `0` | aumentar, diminuir, tamanho normal |
| `Shift + ← →` | ir para o lado, com zoom |

**Só as marcadas (`v`):** o livro aparece apenas com elas, cada uma com o seu número. `Enter` abre a página no livro, e
`Esc` volta para onde você estava lendo: passear pelas marcas não muda o lugar guardado.

**Ao lado das páginas:** azul é onde você está no livro, vermelho são as marcas.

**O que fica guardado:** a página, as marcas e o zoom de cada livro, em `~/.local/state/latty/pdf`. O livro é reconhecido
pelo conteúdo: pode mudar de nome ou de pasta. Se o arquivo for trocado por uma edição nova no mesmo lugar, as marcas
continuam nos mesmos números de página.

**Limites:** o número é o da folha no arquivo, e não o impresso (num livro com prefácio, eles diferem). Ainda não busca
texto, não copia, não segue links e não abre PDF com senha.

## Código
- `src/doc.rs`: lê o arquivo e desenha uma página (com o `hayro`)
- `src/memory.rs`: o que fica guardado
- `src/pages.rs`: as contas da rolagem
- `src/view.rs`: a tela

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes do lapdf.
As decisões e o diário ficam em `~/latty/docs/`.
