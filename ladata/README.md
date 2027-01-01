# ladata

As tabelas do [latty](https://github.com/FeAlmassy/latty), no teclado: CSV, TSV, Excel (`xlsx`, `xlsm`, `xlsb`, `xls`), `ods`
e Parquet, e os bancos SQLite e DuckDB. É uma parte do latty. As tabelas só mostram: nunca escrevem no arquivo.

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
| `a` | próxima aba da planilha, ou tabela do banco |
| `s` | SQL nesta tabela |
| `t` | abrir o CSV como texto, para editar |
| `Cmd + C` | copiar a célula |

**Filtro:** `ana` busca em todas as colunas, sem ligar para acento nem maiúscula. `idade > 30`, `cidade = Recife`,
`dia < 15/01/2026`, `nome : silva` (contém) e `cidade != Recife` olham uma coluna; junte com `e`. `valor =` acha as
vazias. Entre aspas é sempre texto: `"a = b"`.

**O que ele entende sozinho:** separador vírgula, ponto e vírgula, tab ou barra; acentos do Excel antigo; `1.234,56` e
`1,234.56`; `R$` e `%`; datas `2026-12-31` e `31/12/2026`. CEP e CPF com zero na frente continuam texto. A coluna só é
de números ou datas se todas as células preenchidas forem.

Se o arquivo mudar no disco, a tabela se atualiza sozinha, com o mesmo filtro e a mesma ordem.

**Arquivos enormes:** só o que aparece na tela é lido, e o motor usa no máximo 2 GB de memória. Parquet e DuckDB são lidos
de onde estão. Um CSV acima de 20 MB mostra o começo na hora e é convertido uma vez, no fundo, para uma cópia rápida; da segunda
vez abre quase na hora. As cópias ficam numa pasta de passagem, até 10 GB, e somem após 15 dias sem uso. Excel, até 60 MB.

## SQL

SQL é a língua de fazer perguntas a tabelas: "some o valor por cidade", "quem comprou mais em maio". Não precisa saber para começar:

1. Abra uma planilha ou um banco e aperte `s`. O comando que mostra a tabela já vem escrito, e o resultado aparece embaixo.
2. Aperte `F4` e escolha um exemplo. Ele já usa as suas colunas, entra no fim do arquivo e roda.
3. Mude alguma coisa no texto e aperte `F5`.

| Tecla | Ação |
|---|---|
| `F5`, ou `Shift + Enter` | rodar o comando do cursor, ou o que estiver selecionado |
| `Shift + F5` | rodar todos |
| `F4` | exemplos prontos, com as suas tabelas e colunas |
| `F3` | as tabelas e colunas que existem; `Enter` escreve o nome |
| `F2` | escolher o banco, ou criar um vazio |
| `F9` | liberar mudanças no banco, ou proteger de novo |
| `F6` | guardar o resultado como CSV, ao lado do arquivo |
| `Esc` | parar o que está rodando; senão, ir para o resultado |
| `s` | no resultado: voltar ao comando |
| `Cmd + S` | salvar o `.sql` |

**O resultado é uma tabela como as outras:** filtro, ordem, gráfico e linha inteira funcionam nele. Passa de 1 milhão de
linhas? Vem só o começo, com um aviso.

**As planilhas da pasta já são tabelas.** `Vendas 2026.csv` se chama `vendas_2026`, e dá para juntar duas num comando só. Números e
datas do jeito brasileiro viram números e datas de verdade. Do Excel, vale a primeira aba, ou a que estava aberta ao apertar `s`.

**O banco** fica escrito na primeira linha do arquivo, e é só um comentário: `-- banco: loja.db`. Sem essa linha, nada do que você
cria fica guardado, então é um bom lugar para treinar: um `.sql` que monta tabelas roda inteiro na memória.

**Proteção:** o banco abre só para leitura. `F9` libera até você fechar o tile, e antes guarda uma cópia em
`~/.local/state/latty/copias-de-bancos` (as 5 últimas de cada banco). Os comandos só alcançam a pasta do `.sql` e a do banco.

**Limites:** os comandos rodam no DuckDB, mesmo num banco SQLite; quase tudo é igual, mas comandos só do SQLite (como `.tables`) não
valem. O primeiro SQLite precisa de internet, para baixar o leitor. Ainda não fala com servidores (Postgres, MySQL).

## Código
- `src/table.rs`: abre os arquivos
- `src/db.rs`: a ligação com o DuckDB, o motor
- `src/formula.rs`: números e datas, do jeito que o motor entende
- `src/value.rs`: números e datas
- `src/query.rs`: filtro, ordem, resumo e faixas do gráfico
- `src/view.rs`: a tela da tabela
- `src/sql.rs`: os comandos: separar, rodar, explicar erros, exemplos
- `src/console.rs`: a tela do SQL

Precisa do latty na pasta ao lado (`../latty`). `cargo test` aqui roda só os testes do ladata.
As decisões e o diário ficam em `~/latty/docs/`.
