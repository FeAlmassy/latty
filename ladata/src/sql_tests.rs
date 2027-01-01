use super::*;
use crate::query::{self, Filter};

fn one(text: &str) -> Vec<&str> {
    split(text).into_iter().map(|r| &text[r]).collect()
}

/// O resultado de um comando, como texto: colunas separadas por `|`, linhas por `/`.
fn ask(s: &Session, sql: &str) -> Result<String, String> {
    let c = Control::default();
    let all: Vec<String> = one(sql).into_iter().map(String::from).collect();
    match s.run(&all, &c)?.0 {
        Done::Changed(n) => Ok(format!("mudou {n}")),
        Done::Rows { table, cut } => {
            assert!(!cut);
            let table = Arc::new(*table);
            let all = query::find(&table, &Filter::default(), None, false, &c).unwrap();
            let page = query::page(&all, 0..all.len, 0..99, &c).unwrap();
            let row = |r| {
                let cells = (0..table.columns.len()).map(|i| page.cell(r, i).unwrap().text.clone());
                cells.collect::<Vec<_>>().join("|")
            };
            Ok((0..all.len).map(row).collect::<Vec<_>>().join("/"))
        }
    }
}

struct Place(tempfile::TempDir);

impl Place {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            fs::write(dir.path().join(name), text).unwrap();
        }
        Self(dir)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn setup(&self) -> Setup {
        Setup {
            folder: self.at(""),
            ..Setup::default()
        }
    }

    fn sqlite(&self, name: &str, sql: &str) -> PathBuf {
        let path = self.at(name);
        let made = std::process::Command::new("sqlite3")
            .arg(&path)
            .arg(sql)
            .status();
        assert!(made.unwrap().success());
        path
    }
}

fn open(setup: &Setup) -> Session {
    Session::open(setup, &Control::default()).unwrap()
}

#[test]
fn separa_os_comandos() {
    assert_eq!(one("select 1; select 2"), ["select 1", "select 2"]);
    assert_eq!(one("  ; -- nada\n ; /* ; */"), Vec::<&str>::new());
    assert_eq!(
        one("select ';', \"a;b\" -- c;d\n;\nselect $$x;y$$; select 'it''s;'"),
        [
            "select ';', \"a;b\" -- c;d",
            "select $$x;y$$",
            "select 'it''s;'"
        ]
    );
    // aspas sem fim, e letras com acento, não derrubam
    for text in ["select 'abc", "é;ç $ é$", "$a$ ;", "\"", "/*", "--"] {
        split(text);
    }
    let text = "select 1;\n\nselect 2;\n";
    let here = |n| &text[at(text, n).unwrap()];
    assert_eq!(
        (here(0), here(9), here(10)),
        ("select 1", "select 1", "select 1")
    );
    assert_eq!((here(11), here(text.len())), ("select 2", "select 2"));
    assert_eq!(at("-- só isto", 3), None);
}

#[test]
fn banco_escrito_no_arquivo() {
    let text = "-- minhas contas\n-- Banco: loja.db\nselect 1";
    assert_eq!(bank(text), Some("loja.db"));
    assert_eq!(
        with_bank(text, Some("b.db")),
        "-- minhas contas\n-- banco: b.db\nselect 1"
    );
    assert_eq!(with_bank(text, None), "-- minhas contas\nselect 1");
    assert_eq!(
        with_bank("select 1", Some("b.db")),
        "-- banco: b.db\nselect 1"
    );
    assert_eq!(bank("select 1\n-- banco: x.db"), None);
    assert_eq!(bank("-- é\n-- banc"), None);
}

#[test]
fn nomes() {
    assert_eq!(
        plain_name("Vendas São Paulo (2026)"),
        "vendas_sao_paulo_2026"
    );
    assert_eq!(
        (plain_name("2026"), plain_name("-")),
        ("t_2026".into(), "tabela".into())
    );
    assert_eq!(written("idade"), "idade");
    assert_eq!(written("Valor Total"), "\"Valor Total\"");
    assert_eq!(written("order"), "\"order\"");
}

#[test]
fn planilhas_da_pasta() {
    let p = Place::new(&[
        (
            "Vendas 2026.csv",
            "cliente_id;valor;dia;obs\n1;1.234,50;31/12/2026;a\n2;10,00;01/02/2026;\n1;5,50;02/02/2026;b\n",
        ),
        ("clientes.csv", "id,nome\n1,Ana\n2,Zé\n"),
        ("clientes.tsv", "id\tx\n9\ty\n"),
        ("leia.txt", "nada"),
    ]);
    let s = open(&p.setup());
    let names: Vec<_> = s.known(false, &Control::default()).unwrap();
    let names: Vec<_> = names.iter().map(|k| &*k.name).collect();
    assert_eq!(names, ["vendas_2026", "clientes", "clientes_tsv"]);
    assert_eq!(
        ask(&s, "select * from vendas_2026 order by valor desc").unwrap(),
        "1|1234.5|2026-12-31|a/2|10.0|2026-02-01|/1|5.5|2026-02-02|b"
    );
    // junta dois arquivos, soma, e a ordem pedida é a que aparece
    assert_eq!(
        ask(
            &s,
            "select nome, sum(valor) t, count(obs) n from vendas_2026 v join clientes c on c.id = v.cliente_id \
             where dia >= '2026-01-01' group by nome order by t; -- fim"
        )
        .unwrap(),
        "Zé|10.0|0/Ana|1240.0|2"
    );
    // o que um comando cria vale no seguinte
    assert_eq!(
        ask(
            &s,
            "create table n as select 1 a union all select 2; update n set a = a + 1"
        )
        .unwrap(),
        "mudou 2"
    );
    assert_eq!(ask(&s, "select a, a from n order by a").unwrap(), "2|2/3|3");
    for sql in [
        "show tables",
        "describe n",
        "from n",
        "with x as (select 1) select * from x",
        "(select 1)",
    ] {
        assert!(!ask(&s, sql).unwrap().is_empty(), "{sql}");
    }
}

#[test]
fn ordem_e_corte_de_um_resultado_grande() {
    let p = Place::new(&[]);
    let s = open(&p.setup());
    let sql = "select i, 'x' || i from range(1500000) t(i) order by i desc".to_string();
    let c = Control::default();
    let Done::Rows { table, cut } = s.run(&[sql], &c).unwrap().0 else {
        panic!()
    };
    assert!(cut && table.rows == MOST);
    let table = Arc::new(*table);
    let all = query::find(&table, &Filter::default(), None, false, &c).unwrap();
    let page = query::page(&all, MOST - 1..MOST, 0..1, &c).unwrap();
    assert_eq!(page.cell(MOST - 1, 0).unwrap().text, "500000");
    // o resultado sai da memória quando ninguém mais o usa. Pelo nome: a própria pergunta também
    // vira uma tabela de passagem
    let name = table.from.rsplit('.').next().unwrap().to_string();
    let count = format!("select count(*) from duckdb_tables() where table_name = '{name}'");
    assert_eq!(ask(&s, &count).unwrap(), "1");
    drop((all, page, table));
    assert_eq!(ask(&s, &count).unwrap(), "0");
}

#[test]
fn banco_sqlite() {
    let p = Place::new(&[("precos.csv", "produto,preco\npão,2\n")]);
    let bank = p.sqlite(
        "loja.db",
        "create table clientes(id integer primary key, nome text); \
         insert into clientes values (5,'Ana'),(9,'Zé'); create table torta(n integer); \
         insert into torta values (1),('dois');",
    );
    assert!(table::is(&bank) && table::is_bank(&bank) && !table::is_sheet(&bank));
    assert_eq!(banks(&p.at("")), std::slice::from_ref(&bank));
    // como tabela, mesmo com texto numa coluna de números
    for (sheet, rows) in [(0, 2), (1, 2)] {
        let t = table::load(&bank, sheet, &Control::default()).unwrap();
        assert_eq!((t.sheets.len(), t.rows), (2, rows));
    }
    let mut setup = Setup {
        bank: Some(bank.clone()),
        copies: Some(p.at("copias")),
        ..p.setup()
    };
    let s = open(&setup);
    assert_eq!(
        ask(&s, "select nome, preco from clientes, precos order by id").unwrap(),
        "Ana|2/Zé|2"
    );
    let known = s.known(false, &Control::default()).unwrap();
    let clients = known.iter().find(|k| k.name == "clientes").unwrap();
    assert_eq!((&clients.file, clients.columns.len()), (&None, 2));
    // protegido
    for sql in [
        "update clientes set nome = 'x'",
        "drop table clientes",
        "copy clientes to 'x.csv'",
        "insert into clientes values (1, 'a')",
    ] {
        let e = ask(&s, sql).unwrap_err();
        assert!(e.contains("F9"), "{sql}: {e}");
    }
    drop(s);
    assert!(!p.at("copias").exists());
    // liberado: muda, e guarda uma cópia de como estava
    setup.writing = true;
    for _ in 0..COPIES + 2 {
        drop(open(&setup));
        std::thread::sleep(Duration::from_millis(3));
    }
    let s = open(&setup);
    assert_eq!(
        ask(&s, "update clientes set nome = 'Bia' where id = 5").unwrap(),
        "mudou 1"
    );
    // um BEGIN esquecido não guarda nada, e um erro não trava o resto
    assert!(
        ask(&s, "begin; delete from clientes")
            .unwrap_err()
            .contains("COMMIT")
    );
    assert!(ask(&s, "begin; delete from clientes; select nada").is_err());
    assert_eq!(
        ask(&s, "begin; delete from clientes where id = 9; commit").unwrap(),
        "mudou 1"
    );
    assert_eq!(ask(&s, "select nome from clientes").unwrap(), "Bia");
    drop(s);
    let mut kept: Vec<_> = fs::read_dir(p.at("copias"))
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .collect();
    kept.sort();
    assert_eq!(kept.len(), COPIES);
    fs::copy(kept.last().unwrap(), p.at("antes.db")).unwrap();
    assert_eq!(
        table::load(&p.at("antes.db"), 0, &Control::default())
            .unwrap()
            .rows,
        2
    );
}

#[test]
fn banco_duckdb_e_arquivo_de_criacao() {
    let p = Place::new(&[]);
    let path = p.at("b.duckdb");
    let conn = duckdb::Connection::open(&path).unwrap();
    conn.execute_batch(
        "create table t as select 7 as n; create view v as select n + 1 as m from t",
    )
    .unwrap();
    drop(conn);
    let s = open(&Setup {
        bank: Some(path),
        ..p.setup()
    });
    assert_eq!(ask(&s, "select n, m from t, v").unwrap(), "7|8");
    assert!(ask(&s, "delete from t").unwrap_err().contains("F9"));
    // um arquivo que monta um banco, sem banco nenhum: fica só na memória
    let s = open(&p.setup());
    let made = ask(
        &s,
        "create table a(id integer primary key, nome varchar(20)); insert into a values (1, 'x;y'), (2, null); select * from a",
    );
    assert_eq!(made.unwrap(), "1|x;y/2|");
}

#[test]
fn so_alcanca_a_pasta() {
    let (p, other) = (
        Place::new(&[("a.csv", "x\n1\n")]),
        Place::new(&[("b.csv", "x\n1\n")]),
    );
    let s = open(&p.setup());
    let read = |path: PathBuf| ask(&s, &format!("select * from read_csv('{}')", path.display()));
    assert_eq!(read(p.at("a.csv")).unwrap(), "1");
    assert!(read(other.at("b.csv")).unwrap_err().contains("desta pasta"));
    for sql in [
        "attach 'x.db'",
        "install spatial",
        "load json",
        "set enable_external_access = true",
    ] {
        assert!(ask(&s, sql).is_err(), "{sql}");
    }
}

#[test]
fn erros_em_portugues() {
    let p = Place::new(&[("a.csv", "nome,valor\nx,1\n")]);
    let s = open(&p.setup());
    for (sql, part) in [
        ("select * from b", "Não existe a tabela \"b\""),
        ("select idade from a", "Não existe a coluna \"idade\""),
        ("select nome, sum(valor) from a", "GROUP BY"),
        ("selct * from a", "perto de \"selct\""),
        ("select * from a where", "incompleto"),
        ("select nome from a x, a y", "Mais de uma tabela"),
        ("select 1; select * from b", "No comando 2 de 2"),
    ] {
        let e = ask(&s, sql).unwrap_err();
        assert!(e.contains(part), "{sql}: {e}");
    }
    let stop = Control::default();
    stop.stop();
    assert_eq!(s.run(&["select 1".into()], &stop).err().unwrap(), STOPPED);
    assert_eq!(ask(&s, "select 1").unwrap(), "1");
}

/// Todo exemplo oferecido tem que rodar, com nomes fáceis e difíceis.
#[test]
fn os_exemplos_rodam() {
    let p = Place::new(&[
        (
            "vendas.csv",
            "id,cliente_id,Valor Total,dia,order\n1,1,10,2026-01-05,a\n2,1,20,2026-02-05,b\n",
        ),
        ("clientes.csv", "id,nome\n1,Ana\n"),
        ("vazio.csv", "a\n"),
    ]);
    let s = open(&p.setup());
    let c = Control::default();
    let known = s.known(true, &c).unwrap();
    assert!(known.iter().all(|k| !k.columns.is_empty()));
    for table in &known {
        let all = examples(table, &known);
        for e in &all {
            ask(&s, &e.sql).unwrap_or_else(|err| panic!("{}: {err}", e.sql));
        }
        if table.name == "vendas" {
            assert!(all.iter().any(|e| e.title == "Juntar com clientes"));
            assert!(all.iter().any(|e| e.sql.contains("sum(\"Valor Total\")")));
        }
    }
    ask(&s, &starter("vendas")).unwrap();
    assert_eq!(
        about("select * from CLIENTES", &known).unwrap().name,
        "clientes"
    );
}

#[test]
fn exporta_sem_apagar_nada() {
    let p = Place::new(&[("a.csv", "x\n2\n1\n")]);
    let s = open(&p.setup());
    let c = Control::default();
    let Done::Rows { table, .. } = s.run(&["select * from a order by x".into()], &c).unwrap().0
    else {
        panic!()
    };
    let table = Arc::new(*table);
    let first = export(&table, &p.at("contas.sql"), &c).unwrap();
    let second = export(&table, &p.at("contas.sql"), &c).unwrap();
    assert_eq!(
        (first, &second),
        (
            p.at("contas-resultado.csv"),
            &p.at("contas-resultado-2.csv")
        )
    );
    assert_eq!(fs::read_to_string(second).unwrap(), "x\n1\n2\n");
}

#[test]
fn exemplo_soma_o_valor_e_nao_o_numero_do_pedido() {
    let table = |columns: &[&str]| Known {
        name: "vendas".into(),
        file: None,
        columns: columns
            .iter()
            .map(|c| (c.to_string(), Kind::Number))
            .collect(),
    };
    let text = |columns: &[&str]| {
        let all = examples(&table(columns), &[]);
        all.iter().map(|e| e.sql.clone()).collect::<String>()
    };
    assert!(text(&["pedido", "quantidade", "Valor"]).contains("sum(Valor)"));
    assert!(text(&["pedido", "quantidade"]).contains("sum(quantidade)"));
    assert!(!text(&["pedido", "id"]).contains("sum("));
}
