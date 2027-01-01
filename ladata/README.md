# ladata

As tabelas do [latty](https://github.com/FeAlmassy/latty), no teclado: CSV, TSV, Excel (`xlsx`, `xlsm`, `xlsb`, `xls`), `ods`
e Parquet. É uma parte do latty. Só mostra: nunca escreve no arquivo.

Abre ao escolher o arquivo no explorador ou na busca, com `Cmd + clique` no terminal, ou com `ladata vendas.csv`.

| Tecla | Ação |
|---|---|
| `↑ ↓ ← →`, `PageUp`, `PageDown` | andar |
| `Home` / `End` | primeira / última linha |
| `Shift + ← →` | primeira / última coluna |
| `/` | filtrar |
| `espaço` | só as linhas com o mesmo valor desta célula; repetindo em outra coluna, soma |
| `Esc` | tirar o filtro |
| `o`, ou clique no nome | ordenar pela coluna: crescente, decrescente, como no arquivo |
| `g` | gráfico e resumo da coluna, só com as linhas filtradas |
| `Enter` | ver a linha inteira |
| `a` | próxima aba da planilha |
| `t` | abrir o CSV como texto, para editar |
| `Cmd + C` | copiar a célula |

**Filtro:** `ana` busca em todas as colunas, sem ligar para acento nem maiúscula. `idade > 30`, `cidade = Recife`,
`dia < 15/01/2026`, `nome : silva` (contém) e `cidade != Recife` olham uma coluna; junte com `e`. `valor =` acha as
vazias. Entre aspas é sempre texto: `"a = b"`.

**O que ele entende sozinho:** separador vírgula, ponto e vírgula, tab ou barra; acentos do Excel antigo; `1.234,56` e
`1,234.56`; `R$` e `%`; datas `2026-12-31` e `31/12/2026`. CEP e CPF com zero na frente continuam texto. A coluna só é
de números ou datas se todas as células preenchidas forem.

Se o arquivo mudar no disco, a tabela se atualiza sozinha, com o mesmo filtro e a mesma ordem.

**Limites:** acima de 300 MB de texto ou 40 milhões de células, mostra só o começo e avisa. Excel, até 60 MB.

## Código
- `src/table.rs`: lê os arquivos
- `src/value.rs`: números e datas
- `src/query.rs`: filtro, ordem, resumo e faixas do gráfico
- `src/view.rs`: a tela

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes do ladata.
As decisões e o diário ficam em `~/latty/docs/`.
