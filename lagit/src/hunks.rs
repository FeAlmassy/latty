//! Marcar, desmarcar e descartar só um trecho de um arquivo.

use std::path::Path;

use crate::git::{Change, Kind, Line, STAGED, blocks, diff_args, diff_in, exec_bytes, keep_copy};

/// O trecho número `n` da tela: se está marcado, e o número dele na sua parte.
fn place(seen: &[Line], n: usize) -> Option<(bool, usize)> {
    let all = blocks(seen);
    let at = *all.get(n)?;
    let title = seen[..at].iter().rposition(|l| l.kind == Kind::Title)?;
    let before = all.iter().filter(|b| (title..at).contains(*b)).count();
    Some((seen[title].text == STAGED, before))
}

/// Um remendo só com o trecho `n` de um diff. Os números das linhas são refeitos,
/// porque os outros trechos não vão junto: sem isso, o git poderia acertar um
/// lugar parecido, mais para cima ou para baixo.
fn only(patch: &[u8], n: usize, reverse: bool) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = patch.split_inclusive(|b| *b == b'\n').collect();
    // dentro de um trecho toda linha começa com espaço, +, - ou \
    let starts: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].starts_with(b"@@ "))
        .collect();
    let (first, at) = (*starts.first()?, *starts.get(n)?);
    let end = starts.get(n + 1).copied().unwrap_or(lines.len());

    let head = std::str::from_utf8(lines[at].split(|b| *b == b'@').nth(2)?).ok()?;
    let mut sides = head.split_whitespace().map(|s| {
        let (start, count) = s[1..].split_once(',').unwrap_or((&s[1..], "1"));
        Some((start.parse::<usize>().ok()?, count.parse::<usize>().ok()?))
    });
    let (mut old, mut new) = (sides.next()??, sides.next()??);
    // o lado que já existe manda; com 0 linhas, o número é o da linha anterior
    let (known, other) = if reverse {
        (new, &mut old)
    } else {
        (old, &mut new)
    };
    let real = known.0 + usize::from(known.1 == 0);
    other.0 = real - usize::from(other.1 == 0);
    let head = format!("@@ -{},{} +{},{} @@\n", old.0, old.1, new.0, new.1);
    Some(
        [
            &lines[..first].concat(),
            head.as_bytes(),
            &lines[at + 1..end].concat(),
        ]
        .concat(),
    )
}

fn ready(
    root: &Path,
    index: Option<&Path>,
    c: &Change,
    n: usize,
    seen: &[Line],
) -> Result<(bool, usize), String> {
    if c.unstaged == '?' {
        return Err("É um arquivo novo: só dá para aceitar ou desfazer inteiro.".into());
    }
    if c.from.is_some() {
        return Err("Este arquivo mudou de nome: só dá para marcar ou desmarcar inteiro.".into());
    }
    if root.join(&c.path).is_dir() {
        return Err("Isto é outro repositório dentro deste; não mexo nele.".into());
    }
    if diff_in(root, index, c) != seen {
        return Err("O arquivo mudou enquanto isso. Confira e tente de novo.".into());
    }
    place(seen, n).ok_or("Não há trecho aqui.".into())
}

fn apply(
    root: &Path,
    index: Option<&Path>,
    c: &Change,
    staged: bool,
    n: usize,
    how: &[&str],
) -> Result<(), String> {
    let (_, patch, _) = exec_bytes(root, index, &diff_args(c, staged), &[])?;
    let reverse = how.contains(&"-R");
    let patch = only(&patch, n, reverse).ok_or("Não consegui separar este trecho.")?;
    let args = [&["apply", "--whitespace=nowarn"], how, &["-"]].concat();
    match exec_bytes(root, index, &args, &patch)? {
        (true, ..) => Ok(()),
        (_, _, e) => Err(format!("O git não aceitou este trecho: {}", e.trim())),
    }
}

/// Marca o trecho para o commit, ou desmarca. `seen` é o que estava na tela.
/// Com `index`, aceita o trecho na revisão do Claude.
pub fn toggle(
    root: &Path,
    index: Option<&Path>,
    c: &Change,
    n: usize,
    seen: &[Line],
) -> Result<(), String> {
    let (staged, n) = ready(root, index, c, n, seen)?;
    let how: &[&str] = if staged {
        &["--cached", "-R"]
    } else {
        &["--cached"]
    };
    apply(root, index, c, staged, n, how)
}

/// Desfaz o trecho no arquivo. Antes, uma cópia dele inteiro vai para a Lixeira.
pub fn discard(
    root: &Path,
    index: Option<&Path>,
    c: &Change,
    n: usize,
    seen: &[Line],
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let (staged, n) = ready(root, index, c, n, seen)?;
    if staged {
        return Err("Este trecho está marcado. Desmarque com espaço antes de descartar.".into());
    }
    keep_copy(&root.join(&c.path), trash)?;
    apply(root, index, c, false, n, &["-R"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{diff, run, status, tests::find, tests::repo};

    #[test]
    fn um_trecho_de_cada_vez() {
        let dir = repo();
        let root = dir.path();
        let file = root.join("é.txt");
        // blocos repetidos, para um remendo no lugar errado aparecer
        let base = "a\nb\nc\nd\ne\nf\ng\nh\n".repeat(6);
        std::fs::write(&file, &base).unwrap();
        run(root, &["add", "."]).unwrap();
        run(root, &["commit", "-qm", "base"]).unwrap();
        let mut lines: Vec<String> = base.lines().map(String::from).collect();
        lines[44] = "FIM".into();
        lines.remove(28);
        lines.insert(20, "no meio".into());
        lines.splice(4..4, (0..9).map(|n| format!("novo {n}")));
        // e sem quebra de linha no final
        let now = lines.join("\n");
        std::fs::write(&file, &now).unwrap();

        let get = || find(&status(root).unwrap(), "é.txt");
        let seen = || diff(root, &get());
        let index = || run(root, &["show", ":é.txt"]).unwrap();
        let total = blocks(&seen()).len();
        assert!(total >= 3, "{:?}", seen());

        // marca só o segundo: no commit entra exatamente ele
        toggle(root, None, &get(), 1, &seen()).unwrap();
        let mut want: Vec<&str> = base.lines().collect();
        want.insert(20, "no meio");
        if total == 3 {
            want.remove(29);
        }
        assert_eq!(index(), want.join("\n") + "\n");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), now);
        // ele foi para a parte marcada, no fim da tela; desmarca
        assert_eq!(blocks(&seen()).len(), total);
        assert_eq!(place(&seen(), total - 1), Some((true, 0)));
        assert!(discard(root, None, &get(), total - 1, &seen(), |_| Ok(())).is_err());
        toggle(root, None, &get(), total - 1, &seen()).unwrap();
        assert_eq!(index(), base);

        // tela atrasada, ou Lixeira que falha: nada muda
        let old = seen();
        std::fs::write(&file, format!("x\n{now}")).unwrap();
        assert!(toggle(root, None, &get(), 0, &old).is_err());
        std::fs::write(&file, &now).unwrap();
        assert!(discard(root, None, &get(), 0, &seen(), |_| Err("cheia".into())).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), now);

        // descarta do fim para o começo: volta ao original
        for n in (0..total).rev() {
            discard(root, None, &get(), n, &seen(), |p| {
                assert!(p.ends_with("é.txt") && p.is_file());
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), base);
        assert!(status(root).unwrap().changes.is_empty());
    }

    #[test]
    fn apagado_e_novo() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "1\n2\n").unwrap();
        run(root, &["add", "."]).unwrap();
        run(root, &["commit", "-qm", "base"]).unwrap();
        std::fs::remove_file(root.join("a.txt")).unwrap();
        std::fs::write(root.join("b.txt"), "novo\n").unwrap();
        let get = |f: &str| find(&status(root).unwrap(), f);
        let c = get("a.txt");
        discard(root, None, &c, 0, &diff(root, &c), |_| {
            panic!("não há o que guardar")
        })
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "1\n2\n"
        );
        let c = get("b.txt");
        assert!(toggle(root, None, &c, 0, &diff(root, &c)).is_err());
        // novo já marcado: desmarcar o único trecho tira ele do commit
        run(root, &["add", "b.txt"]).unwrap();
        let c = get("b.txt");
        toggle(root, None, &c, 0, &diff(root, &c)).unwrap();
        assert_eq!(get("b.txt").unstaged, '?');
    }
}
