//! Mudanças guardadas para depois (o "stash" do git).

use std::path::Path;

use crate::{
    conflict,
    git::{Kind, Line, parse_files, run, same, status},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub hash: String,
    /// O nome que a pessoa deu, ou o que o git inventou.
    pub name: String,
    pub branch: String,
    pub date: String,
}

pub fn list(root: &Path) -> Result<Vec<Saved>, String> {
    let format = ["--date=format:%d/%m/%y %H:%M", "--format=%H%x00%cd%x00%gs"];
    let out = run(root, &["stash", "list", format[0], format[1]])?;
    let one = |line: &str| {
        let mut f = line.splitn(3, '\0');
        let (hash, date, text) = (f.next()?, f.next()?, f.next()?);
        // "On main: nome" ou "WIP on main: 1a2b3c assunto"
        let (head, name) = text.split_once(": ").unwrap_or(("", text));
        let (_, branch) = head.rsplit_once("n ").unwrap_or_default();
        Some(Saved {
            hash: hash.into(),
            name: name.into(),
            branch: branch.into(),
            date: date.into(),
        })
    };
    Ok(out.lines().filter_map(one).collect())
}

/// Guarda tudo, inclusive arquivos novos. Os arquivos voltam ao último commit.
pub fn save(root: &Path, name: &str) -> Result<(), String> {
    let s = status(root)?;
    if s.merging.is_some() || s.rebasing || s.conflicts() > 0 {
        return Err("Há uma junção pela metade. Termine ela antes de guardar.".into());
    }
    if s.changes.is_empty() {
        return Err("Não há mudanças para guardar.".into());
    }
    if run(root, &["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
        return Err("Faça o primeiro commit deste repositório antes de guardar.".into());
    }
    // por dentro, o git usa ":/" para tirar os arquivos novos da pasta; com os
    // caminhos ao pé da letra, que usamos no resto, eles ficariam lá
    let mut args = vec![
        "--no-literal-pathspecs",
        "stash",
        "push",
        "-q",
        "--include-untracked",
    ];
    if !name.is_empty() {
        args.extend(["-m", name]);
    }
    run(root, &args).map(drop)
}

/// Traz de volta. Só sai da lista se voltou tudo, sem conflito.
pub fn restore(root: &Path, saved: &Saved) -> Result<String, String> {
    let s = status(root)?;
    if s.merging.is_some() || s.rebasing || s.conflicts() > 0 {
        return Err("Há uma junção pela metade. Termine ela antes.".into());
    }
    // os arquivos novos ficam num terceiro pai, quando há algum. O git só os
    // confere no fim, com o resto já mudado; por isso olhamos antes
    let extra = format!("{}^3", saved.hash);
    let new = run(root, &["ls-tree", "-r", "-z", "--name-only", &extra]).unwrap_or_default();
    let taken: Vec<&str> = new
        .split('\0')
        .filter(|f| !f.is_empty() && root.join(f).symlink_metadata().is_ok())
        .collect();
    if !taken.is_empty() {
        let names = taken.join(", ");
        return Err(format!(
            "Não trouxe: já existe {names}. Mude o nome dele antes."
        ));
    }
    let args = [
        "-c",
        "merge.conflictStyle=merge",
        "stash",
        "apply",
        "-q",
        &saved.hash,
    ];
    if let Err(e) = run(root, &args) {
        let n = status(root)?.conflicts();
        if n == 0 {
            // o git recusou, mas já pôs os arquivos novos aqui. Antes não existiam, e
            // continuam guardados: pode tirar
            for file in new.split('\0').filter(|f| !f.is_empty()) {
                std::fs::remove_file(root.join(file)).ok();
            }
        }
        return Err(if n > 0 {
            let text = conflict::explain(n).replace("; x desiste da junção", "");
            format!("{text} A cópia continua em Guardadas.")
        } else if e.contains("would be overwritten") {
            "Não trouxe: você mudou os mesmos arquivos. Faça o commit (ou guarde) antes.".into()
        } else {
            e
        });
    }
    remove(root, saved)?;
    Ok("As mudanças voltaram.".into())
}

/// Tira da lista. Confere a posição na hora, porque ela muda se outro programa
/// guardar alguma coisa.
pub fn remove(root: &Path, saved: &Saved) -> Result<(), String> {
    let at = list(root)?.iter().position(|s| s.hash == saved.hash);
    let at = at.ok_or("Isto já não está mais guardado.")?;
    run(root, &["stash", "drop", "-q", &format!("stash@{{{at}}}")]).map(drop)
}

/// O que há dentro.
pub fn show(root: &Path, saved: &Saved) -> Vec<Line> {
    let mut out = vec![
        Line {
            kind: Kind::Title,
            text: format!("{}  {}", saved.branch, saved.date),
        },
        same(saved.name.clone()),
        same(""),
    ];
    let args = [
        "stash",
        "show",
        "-p",
        "--include-untracked",
        "--no-color",
        "--no-ext-diff",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        &saved.hash,
    ];
    match run(root, &args) {
        Ok(text) => out.extend(parse_files(&text)),
        Err(e) => out.push(same(e)),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{diff, tests::find, tests::repo};

    #[test]
    fn guardar_e_trazer_de_volta() {
        let dir = repo();
        let root = dir.path();
        let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
        let read = |f: &str| std::fs::read_to_string(root.join(f)).ok();
        write("a.txt", "1\n");
        assert!(save(root, "").unwrap_err().contains("primeiro commit"));
        run(root, &["add", "."]).unwrap();
        run(root, &["commit", "-qm", "base"]).unwrap();
        assert!(list(root).unwrap().is_empty() && save(root, "").is_err());

        write("a.txt", "2\n");
        write("novo é.txt", "n\n");
        save(root, "ideia: meia pronta").unwrap();
        assert_eq!(
            (read("a.txt").as_deref(), read("novo é.txt")),
            (Some("1\n"), None)
        );
        write("a.txt", "3\n");
        save(root, "").unwrap();
        let all = list(root).unwrap();
        let first = all[1].clone();
        assert_eq!(
            (first.name.as_str(), first.branch.as_str()),
            ("ideia: meia pronta", "main")
        );
        assert_eq!(all[0].branch, "main");
        let lines = show(root, &first);
        for text in ["+2", "+n", "novo é.txt"] {
            assert!(lines.iter().any(|l| l.text == text), "{text}: {lines:?}");
        }

        // um arquivo novo no caminho: recusa antes de mexer em qualquer coisa
        write("novo é.txt", "outro\n");
        assert!(restore(root, &first).unwrap_err().contains("já existe"));
        assert_eq!(read("a.txt").unwrap(), "1\n");
        std::fs::remove_file(root.join("novo é.txt")).unwrap();
        // mudança por cima: recusa também
        write("a.txt", "meu\n");
        assert!(restore(root, &first).is_err());
        assert_eq!(read("a.txt").unwrap(), "meu\n");
        assert!(read("novo é.txt").is_none());

        // traz a que está embaixo; a outra continua guardada
        write("a.txt", "1\n");
        restore(root, &first).unwrap();
        assert_eq!(
            read("a.txt").unwrap() + &read("novo é.txt").unwrap(),
            "2\nn\n"
        );
        assert_eq!(list(root).unwrap(), all[..1]);

        // conflito com um commit mais novo: resolve na tela, e a cópia fica
        run(root, &["commit", "-qam", "dois"]).unwrap();
        let e = restore(root, &all[0]).unwrap_err();
        assert!(e.contains("continua em Guardadas"), "{e}");
        let c = find(&status(root).unwrap(), "a.txt");
        let seen = diff(root, &c);
        assert!(
            seen.iter().any(|l| l.text.contains("guardado (o)")),
            "{seen:?}"
        );
        conflict::resolve(root, &c, 0, conflict::Choice::Other, &seen).unwrap();
        assert_eq!(read("a.txt").unwrap(), "3\n");
        remove(root, &all[0]).unwrap();
        assert!(list(root).unwrap().is_empty() && remove(root, &all[0]).is_err());
    }
}
