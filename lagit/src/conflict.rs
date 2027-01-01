//! Conflitos: as duas branches mudaram o mesmo trecho, e a pessoa escolhe qual fica.

use std::{ops::Range, path::Path};

use crate::git::{Change, Kind, Line, keep_copy, run, same};

/// No título de cada conflito, o que vem antes do número da linha.
pub(crate) const LINE: &str = ", linha ";
/// Linhas mostradas antes de cada conflito, para situar.
const BEFORE: usize = 3;
const MAX_CHARS: usize = 400;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    /// O que já estava na branch atual.
    Mine,
    /// O que veio da outra.
    Other,
    Both,
}

pub(crate) fn explain(n: usize) -> String {
    let files = if n == 1 {
        "1 arquivo mudou".into()
    } else {
        format!("{n} arquivos mudaram")
    };
    format!(
        "Conflito: {files} nos dois lados. t mostra cada um, para escolher; x desiste da junção."
    )
}

/// Um conflito dentro do arquivo, em números de linha.
struct Block {
    all: Range<usize>,
    mine: Range<usize>,
    other: Range<usize>,
}

fn is_mark(line: &str, c: char) -> bool {
    let rest = line.trim_start_matches(c);
    line.len() - rest.len() == 7 && (rest.trim_end().is_empty() || rest.starts_with(' '))
}

fn parse(lines: &[&str]) -> Vec<Block> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if !is_mark(lines[i], '<') {
            i += 1;
            continue;
        }
        let next = |from: usize, c| (from..lines.len()).find(|n| is_mark(lines[*n], c));
        let ends = next(i + 1, '=').and_then(|m| Some((m, next(m + 1, '>')?)));
        let Some((middle, end)) = ends else { break };
        // no estilo diff3 vem também como era antes; não interessa aqui
        let base = next(i + 1, '|').filter(|b| *b < middle).unwrap_or(middle);
        found.push(Block {
            all: i..end + 1,
            mine: i + 1..base,
            other: middle + 1..end,
        });
        i = end + 1;
    }
    found
}

fn has_marks(text: &str) -> bool {
    text.lines().any(|l| is_mark(l, '<') || is_mark(l, '>'))
}

/// O texto do arquivo. `None` = não é texto, ou não está lá.
fn read(root: &Path, c: &Change) -> Option<String> {
    let path = root.join(&c.path);
    let plain = path.symlink_metadata().is_ok_and(|m| m.is_file());
    let text = String::from_utf8(std::fs::read(&path).ok().filter(|_| plain)?).ok()?;
    (!text.contains('\0')).then_some(text)
}

/// O que o git diz de cada lado: (esta branch tem o arquivo, a outra tem).
fn sides(c: &Change) -> (bool, bool) {
    match (c.staged, c.unstaged) {
        ('D', 'D') => (false, false),
        ('D', _) | ('U', 'A') => (false, true),
        (_, 'D') | ('A', 'U') => (true, false),
        _ => (true, true),
    }
}

/// Não há trechos para escolher: é o arquivo de um lado ou o do outro.
fn whole(c: &Change, text: &Option<String>) -> bool {
    sides(c) != (true, true) || text.is_none()
}

/// Os conflitos de um arquivo, para mostrar.
pub(crate) fn view(root: &Path, c: &Change) -> Vec<Line> {
    let line = |kind, text: String| Line { kind, text };
    let text = read(root, c);
    if whole(c, &text) {
        let say = |has| {
            if has {
                "tem o arquivo"
            } else {
                "não tem o arquivo"
            }
        };
        let (mine, other) = sides(c);
        return vec![
            line(Kind::Hunk, "conflito no arquivo inteiro".into()),
            line(Kind::Mine, format!("esta branch {} (e)", say(mine))),
            line(Kind::Other, format!("a outra {} (o)", say(other))),
        ];
    }
    let text = text.unwrap_or_default();
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let blocks = parse(&lines);
    if blocks.is_empty() {
        return vec![
            line(Kind::Title, "em conflito".into()),
            same(if has_marks(&text) {
                "As marcas do conflito estão incompletas. Enter abre o arquivo; z recomeça."
            } else {
                "Não sobrou nenhum trecho em conflito. espaço marca como resolvido."
            }),
        ];
    }
    let show = |l: &str| -> String {
        let l = l.trim_end_matches(['\n', '\r']).replace('\t', "    ");
        l.chars().take(MAX_CHARS).collect()
    };
    let mut out = Vec::new();
    let mut shown = 0;
    for (n, b) in blocks.iter().enumerate() {
        let title = format!(
            "conflito {} de {}{LINE}{}",
            n + 1,
            blocks.len(),
            b.all.start + 1
        );
        out.push(line(Kind::Hunk, title));
        let before = b.all.start.saturating_sub(BEFORE).max(shown)..b.all.start;
        out.extend(lines[before].iter().map(|l| same(show(l))));
        shown = b.all.end;
        let name = lines[b.all.end - 1].trim_start_matches('>').trim();
        let name = name.trim_start_matches("refs/heads/");
        let name = name.trim_start_matches("refs/remotes/");
        let name = match name {
            "Stashed changes" => "guardado",
            "" => "outra",
            n => n,
        };
        let sides = [
            (Kind::Mine, "esta branch (e)".to_string(), &b.mine),
            (Kind::Other, format!("{name} (o)"), &b.other),
        ];
        for (kind, head, range) in sides {
            out.push(line(kind, format!("── {head}")));
            out.extend(lines[range.clone()].iter().map(|l| line(kind, show(l))));
            if range.is_empty() {
                out.push(same("(nada: este lado apagou o trecho)"));
            }
        }
    }
    out
}

/// Resolve o conflito número `n`. `seen` é o que estava na tela: se o arquivo
/// mudou desde então, não mexe. No último, o arquivo já fica marcado.
pub fn resolve(
    root: &Path,
    c: &Change,
    n: usize,
    choice: Choice,
    seen: &[Line],
) -> Result<String, String> {
    let text = read(root, c);
    if view(root, c) != seen {
        return Err("O arquivo mudou enquanto isso. Confira e escolha de novo.".into());
    }
    if whole(c, &text) {
        return take(root, c, choice);
    }
    let text = text.unwrap_or_default();
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let blocks = parse(&lines);
    let Some(b) = blocks.get(n) else {
        return Err("Não há conflito para resolver aqui.".into());
    };
    let (mine, other) = (
        lines[b.mine.clone()].concat(),
        lines[b.other.clone()].concat(),
    );
    let middle = match choice {
        Choice::Mine => mine,
        Choice::Other => other,
        Choice::Both => mine + &other,
    };
    let new = lines[..b.all.start].concat() + &middle + &lines[b.all.end..].concat();
    std::fs::write(root.join(&c.path), &new).map_err(|e| format!("não consegui gravar: {e}"))?;
    if has_marks(&new) {
        return Ok(String::new());
    }
    run(root, &["add", "--", &c.path])?;
    Ok(format!("{} resolvido.", c.path))
}

/// Fica com o arquivo inteiro de um dos lados, ou sem ele.
fn take(root: &Path, c: &Change, choice: Choice) -> Result<String, String> {
    let (mine, other) = sides(c);
    let (has, side) = match choice {
        Choice::Mine => (mine, "--ours"),
        Choice::Other => (other, "--theirs"),
        Choice::Both => return Err("Aqui só dá para ficar com um dos lados: e ou o.".into()),
    };
    if has {
        run(root, &["checkout", "-q", side, "--", &c.path])?;
        run(root, &["add", "--", &c.path])?;
    } else {
        // o conteúdo continua no commit do outro lado
        run(root, &["rm", "-q", "-f", "--", &c.path])?;
    }
    Ok(format!("{} resolvido.", c.path))
}

/// Marca como resolvido o que foi consertado à mão, se não sobrou nenhuma marca.
pub(crate) fn mark(root: &Path, c: &Change) -> Result<(), String> {
    let text = read(root, c);
    if whole(c, &text) {
        return Err("Escolha um dos lados: t, e depois e ou o.".into());
    }
    if has_marks(&text.unwrap_or_default()) {
        return Err("Ainda há conflito neste arquivo. t mostra cada um.".into());
    }
    run(root, &["add", "--", &c.path]).map(drop)
}

/// Põe de volta todos os conflitos do arquivo, para escolher de novo. A versão de
/// agora vai para a Lixeira.
pub fn restart(
    root: &Path,
    c: &Change,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    keep_copy(&root.join(&c.path), trash)?;
    let args = ["checkout", "-q", "--conflict=merge", "--", &c.path];
    run(root, &args).map(drop).map_err(|e| {
        if e.contains("necessary versions") {
            "Este arquivo não tem trechos em conflito para recomeçar.".into()
        } else {
            e
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{self, status, tests::find, tests::repo};

    const TEN: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";

    /// Duas branches que mudaram as linhas 2 e 9, com a junção pela metade.
    fn halfway() -> tempfile::TempDir {
        let dir = repo();
        let root = dir.path();
        let commit = |files: &[(&str, Option<&str>)], m: &str| {
            for (f, t) in files {
                match t {
                    Some(t) => std::fs::write(root.join(f), t).unwrap(),
                    None => std::fs::remove_file(root.join(f)).unwrap(),
                }
            }
            run(root, &["add", "-A"]).unwrap();
            run(root, &["commit", "-qm", m]).unwrap();
        };
        let both = |x: &str| {
            TEN.replace("2\n", &format!("{x}2\n"))
                .replace("9\n", &format!("{x}9\n"))
        };
        commit(
            &[
                ("é.txt", Some(TEN)),
                ("some.txt", Some("a\n")),
                ("bin", Some("\0a")),
            ],
            "base",
        );
        run(root, &["switch", "-qc", "ideia"]).unwrap();
        commit(
            &[
                ("é.txt", Some(&both("i"))),
                ("some.txt", Some("b\n")),
                ("bin", Some("\0i")),
            ],
            "ideia",
        );
        run(root, &["switch", "-q", "main"]).unwrap();
        commit(
            &[
                ("é.txt", Some(&both("m"))),
                ("some.txt", None),
                ("bin", Some("\0m")),
            ],
            "main",
        );
        let e = git::merge(root, "refs/heads/ideia", "ideia").unwrap_err();
        assert!(e.contains("3 arquivos"), "{e}");
        dir
    }

    #[test]
    fn escolher_cada_trecho() {
        let dir = halfway();
        let root = dir.path();
        let get = |f: &str| find(&status(root).unwrap(), f);
        let read = |f: &str| std::fs::read(root.join(f)).unwrap();
        let pick = |f: &str, n, choice| {
            let c = get(f);
            resolve(root, &c, n, choice, &git::diff(root, &c))
        };

        let seen = git::diff(root, &get("é.txt"));
        let at = git::blocks(&seen);
        assert_eq!(at.len(), 2, "{seen:?}");
        assert_eq!(git::line_of(&seen, at[0]), Some(2));
        assert!(seen.iter().any(|l| l.kind == Kind::Other && l.text == "i2"));
        assert!(seen.iter().any(|l| l.text.contains("ideia (o)")));

        // com marca sobrando, não dá para marcar como resolvido
        assert!(git::toggle(root, &get("é.txt")).is_err());
        pick("é.txt", 1, Choice::Both).unwrap();
        assert!(get("é.txt").conflict);
        // a tela estava atrasada: não mexe
        assert!(resolve(root, &get("é.txt"), 0, Choice::Mine, &seen).is_err());
        pick("é.txt", 0, Choice::Other).unwrap();
        let want = TEN.replace("2\n", "i2\n").replace("9\n", "m9\ni9\n");
        assert_eq!(read("é.txt"), want.as_bytes());
        assert!(!get("é.txt").conflict);

        // arrependeu: os conflitos voltam, e a versão de agora é guardada
        let kept = std::cell::RefCell::new(Vec::new());
        restart(root, &get("é.txt"), |p| {
            kept.borrow_mut().push(std::fs::read_to_string(p).unwrap());
            Ok(())
        })
        .unwrap();
        assert_eq!(kept.into_inner(), [want]);
        assert_eq!(git::blocks(&git::diff(root, &get("é.txt"))).len(), 2);
        // se a cópia falhar, nada muda
        let before = read("é.txt");
        assert!(restart(root, &get("é.txt"), |_| Err("cheia".into())).is_err());
        assert_eq!(read("é.txt"), before);

        // consertado à mão
        std::fs::write(root.join("é.txt"), "à mão\n").unwrap();
        git::toggle(root, &get("é.txt")).unwrap();

        // arquivos sem trechos: um lado ou o outro
        assert!(pick("bin", 0, Choice::Both).is_err());
        pick("bin", 0, Choice::Other).unwrap();
        assert_eq!(read("bin"), b"\0i");
        pick("some.txt", 0, Choice::Mine).unwrap();
        assert!(!root.join("some.txt").exists());

        let s = status(root).unwrap();
        assert_eq!(s.conflicts(), 0);
        // desmarcar tudo aqui faria o git esquecer a junção
        assert!(git::toggle_all(root, &s).is_err() && git::merging(root));
        run(root, &["commit", "-qm", s.merging.as_deref().unwrap()]).unwrap();
        let parents = run(root, &["log", "-1", "--format=%p"]).unwrap();
        assert_eq!(parents.split_whitespace().count(), 2);
        assert!(status(root).unwrap().changes.is_empty());
    }

    #[test]
    fn traz_de_volta_o_que_a_atual_apagou() {
        let dir = halfway();
        let root = dir.path();
        let c = find(&status(root).unwrap(), "some.txt");
        resolve(root, &c, 0, Choice::Other, &git::diff(root, &c)).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("some.txt")).unwrap(),
            "b\n"
        );
    }

    #[test]
    fn marcas() {
        let text =
            "a\n<<<<<<< HEAD\r\nm\r\n||||||| base\nb\n=======\no\n>>>>>>> x\n<<<<<<< y\nfim\n";
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let found = parse(&lines);
        // a segunda não fecha, então não é um conflito que dê para resolver
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].mine.clone(), found[0].other.clone()),
            (2..3, 6..7)
        );
        assert!(has_marks(text) && !has_marks("Título\n=======\n<<<<<<<< oito\n"));
    }
}
