//! Conversa com o programa `git`. Nada de tela aqui.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Diffs maiores que isto são cortados, para a tela não travar.
const MAX_LINES: usize = 5000;
const MAX_CHARS: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    /// Nome antigo, quando o arquivo foi renomeado.
    pub from: Option<String>,
    /// Letra do que está marcado para o commit ('.' = nada).
    pub staged: char,
    /// Letra do que ainda não está marcado ('.' = nada, '?' = arquivo novo).
    pub unstaged: char,
    pub conflict: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub changes: Vec<Change>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Title,
    Hunk,
    Added,
    Removed,
    Same,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
}

fn exec(root: &Path, args: &[&str]) -> Result<(bool, String, String), String> {
    let out = Command::new("git")
        // não trava o repositório: o Claude pode estar usando o git ao mesmo tempo
        .args(["--no-optional-locks", "--literal-pathspecs", "-C"])
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("não consegui rodar o git: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Ok((out.status.success(), text(&out.stdout), text(&out.stderr)))
}

/// Roda e devolve a saída, ou a mensagem de erro do git.
pub fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    let (ok, out, err) = exec(root, args)?;
    if ok {
        return Ok(out);
    }
    let msg = if err.trim().is_empty() { out } else { err };
    Err(msg.trim().to_string())
}

/// Pasta principal do repositório.
pub fn top(dir: &Path) -> Result<PathBuf, String> {
    let out = run(dir, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(out.trim_end_matches('\n')))
}

pub fn status(root: &Path) -> Result<Status, String> {
    run(
        root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=all",
            "-z",
        ],
    )
    .map(|out| parse_status(&out))
}

fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    let mut fields = out.split('\0');
    while let Some(line) = fields.next() {
        if let Some(head) = line.strip_prefix("# branch.") {
            match head.split_once(' ') {
                Some(("head", name)) => s.branch = name.into(),
                Some(("upstream", name)) => s.upstream = Some(name.into()),
                Some(("ab", ab)) => {
                    let mut n = ab.split(' ').map(|x| x[1..].parse().unwrap_or(0));
                    s.ahead = n.next().unwrap_or(0);
                    s.behind = n.next().unwrap_or(0);
                }
                _ => {}
            }
            continue;
        }
        // quantos campos vêm antes do nome do arquivo
        let (kind, before) = match line.chars().next() {
            Some('1') => ('1', 8),
            Some('2') => ('2', 9),
            Some('u') => ('u', 10),
            Some('?') => ('?', 1),
            _ => continue,
        };
        let Some(path) = line.splitn(before + 1, ' ').nth(before) else {
            continue;
        };
        let mut xy = line.chars().skip(2);
        let (x, y) = (xy.next().unwrap_or('.'), xy.next().unwrap_or('.'));
        s.changes.push(Change {
            path: path.into(),
            from: (kind == '2').then(|| fields.next().unwrap_or_default().to_string()),
            staged: if kind == '?' { '.' } else { x },
            unstaged: if kind == '?' { '?' } else { y },
            conflict: kind == 'u',
        });
    }
    s.changes.sort_by_key(|c| c.path.to_lowercase());
    s
}

/// Marca ou desmarca um arquivo para o próximo commit.
pub fn toggle(root: &Path, c: &Change) -> Result<(), String> {
    if c.unstaged != '.' {
        run(root, &["add", "-A", "--", &c.path])?;
    } else {
        let mut args = vec!["reset", "-q", "--", &c.path];
        args.extend(c.from.as_deref());
        run(root, &args)?;
    }
    Ok(())
}

/// Marca tudo; se já estava tudo marcado, desmarca tudo.
pub fn toggle_all(root: &Path, s: &Status) -> Result<(), String> {
    if s.changes.iter().any(|c| c.unstaged != '.') {
        run(root, &["add", "-A"])?;
    } else {
        run(root, &["reset", "-q"])?;
    }
    Ok(())
}

pub fn push(root: &Path, s: &Status) -> Result<(), String> {
    if s.upstream.is_some() {
        run(root, &["push"])?;
    } else {
        run(root, &["push", "-u", "origin", "HEAD"])?;
    }
    Ok(())
}

/// O que mudou num arquivo: primeiro o que não está marcado, depois o marcado.
pub fn diff(root: &Path, c: &Change) -> Vec<Line> {
    let mut out = Vec::new();
    let options = ["--no-color", "--no-ext-diff"];
    if c.unstaged == '?' {
        // sai com código 1 quando há diferença, o que aqui é o normal
        let text = exec(
            root,
            &[
                "diff",
                options[0],
                options[1],
                "--no-index",
                "--",
                "/dev/null",
                &c.path,
            ],
        );
        add_part(&mut out, "arquivo novo", text);
    } else {
        if c.unstaged != '.' || c.conflict {
            let text = exec(root, &["diff", options[0], options[1], "--", &c.path]);
            add_part(&mut out, "não marcado", text);
        }
        if c.staged != '.' && !c.conflict {
            let mut args = vec![
                "diff", options[0], options[1], "--cached", "-M", "--", &c.path,
            ];
            args.extend(c.from.as_deref());
            add_part(&mut out, "marcado para o commit", exec(root, &args));
        }
    }
    out
}

fn add_part(out: &mut Vec<Line>, title: &str, text: Result<(bool, String, String), String>) {
    out.push(Line {
        kind: Kind::Title,
        text: title.into(),
    });
    match text {
        Ok((_, text, _)) => out.extend(parse_diff(&text)),
        Err(e) => out.push(Line {
            kind: Kind::Same,
            text: e,
        }),
    }
}

fn parse_diff(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut inside = false;
    for l in text.lines() {
        if lines.len() == MAX_LINES {
            lines.push(Line {
                kind: Kind::Hunk,
                text: "… cortado, é grande demais".into(),
            });
            break;
        }
        // antes do primeiro @@ só há cabeçalhos; interessa saber se é binário
        if !inside && !l.starts_with("@@") {
            if l.starts_with("Binary files") {
                lines.push(Line {
                    kind: Kind::Same,
                    text: "arquivo binário".into(),
                });
            } else if l.starts_with("rename ") {
                lines.push(Line {
                    kind: Kind::Same,
                    text: l.into(),
                });
            }
            continue;
        }
        inside = true;
        let kind = match l.chars().next() {
            Some('@') => Kind::Hunk,
            Some('+') => Kind::Added,
            Some('-') => Kind::Removed,
            _ => Kind::Same,
        };
        let text: String = l.replace('\t', "    ").chars().take(MAX_CHARS).collect();
        lines.push(Line { kind, text });
    }
    lines
}

/// Linha (a partir de 1) da primeira mudança, para abrir o editor nela.
pub fn first_line(diff: &[Line]) -> Option<u32> {
    let at = diff.iter().position(|l| l.kind == Kind::Hunk)?;
    let start: u32 = diff[at]
        .text
        .split_once('+')?
        .1
        .split([',', ' '])
        .next()?
        .parse()
        .ok()?;
    let before = diff[at + 1..]
        .iter()
        .take_while(|l| l.kind == Kind::Same)
        .count();
    Some((start + before as u32).max(1))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Repositório de mentira, isolado das configurações do usuário.
    pub fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "Teste"],
            &["config", "user.email", "teste@exemplo.com"],
            &["config", "commit.gpgsign", "false"],
            &["config", "core.hooksPath", "/dev/null"],
        ] {
            run(dir.path(), args).unwrap();
        }
        dir
    }

    fn find(s: &Status, path: &str) -> Change {
        s.changes
            .iter()
            .find(|c| c.path == path)
            .unwrap_or_else(|| panic!("{path} em {s:?}"))
            .clone()
    }

    #[test]
    fn ciclo_completo() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("com espaço é.txt"), "um\ndois\ntrês\n").unwrap();
        let s = status(root).unwrap();
        assert_eq!(s.branch, "main");
        let c = find(&s, "com espaço é.txt");
        assert_eq!((c.staged, c.unstaged), ('.', '?'));
        assert_eq!(
            diff(root, &c)
                .iter()
                .filter(|l| l.kind == Kind::Added)
                .count(),
            3
        );

        // marcar e desmarcar antes mesmo do primeiro commit
        toggle(root, &c).unwrap();
        let c = find(&status(root).unwrap(), &c.path);
        assert_eq!((c.staged, c.unstaged), ('A', '.'));
        toggle(root, &c).unwrap();
        assert_eq!(find(&status(root).unwrap(), &c.path).unstaged, '?');
        toggle_all(root, &status(root).unwrap()).unwrap();
        run(root, &["commit", "-qm", "primeiro"]).unwrap();
        assert!(status(root).unwrap().changes.is_empty());

        // parte marcada, parte não
        std::fs::write(root.join(&c.path), "um\nDOIS\ntrês\n").unwrap();
        toggle(root, &find(&status(root).unwrap(), &c.path)).unwrap();
        std::fs::write(root.join(&c.path), "um\nDOIS\ntrês\nquatro\n").unwrap();
        let c = find(&status(root).unwrap(), &c.path);
        assert_eq!((c.staged, c.unstaged), ('M', 'M'));
        let d = diff(root, &c);
        assert_eq!(d.iter().filter(|l| l.kind == Kind::Title).count(), 2);
        assert_eq!(first_line(&d), Some(4));

        // renomear aparece como uma coisa só, e desmarcar desfaz os dois lados
        run(root, &["commit", "-qam", "segundo"]).unwrap();
        run(root, &["mv", &c.path, "novo.txt"]).unwrap();
        let r = find(&status(root).unwrap(), "novo.txt");
        assert_eq!(
            (r.staged, r.from.as_deref()),
            ('R', Some("com espaço é.txt"))
        );
        toggle(root, &r).unwrap();
        assert!(
            status(root)
                .unwrap()
                .changes
                .iter()
                .all(|c| c.staged == '.')
        );
    }

    #[test]
    fn enviar_cria_a_ligacao_e_conta_commits() {
        let (dir, remote) = (repo(), tempfile::tempdir().unwrap());
        let root = dir.path();
        run(remote.path(), &["init", "-q", "--bare"]).unwrap();
        run(
            root,
            &["remote", "add", "origin", remote.path().to_str().unwrap()],
        )
        .unwrap();
        run(root, &["commit", "-q", "--allow-empty", "-m", "a"]).unwrap();
        push(root, &status(root).unwrap()).unwrap();
        run(root, &["commit", "-q", "--allow-empty", "-m", "b"]).unwrap();
        let s = status(root).unwrap();
        assert_eq!(
            (s.upstream.as_deref(), s.ahead, s.behind),
            (Some("origin/main"), 1, 0)
        );
        push(root, &s).unwrap();
        assert_eq!(status(root).unwrap().ahead, 0);
    }

    #[test]
    fn fora_de_um_repositorio() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            top(dir.path())
                .unwrap_err()
                .contains("not a git repository")
        );
    }
}
