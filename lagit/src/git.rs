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

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    /// Nome completo, sem ambiguidade: "refs/heads/main".
    pub full: String,
    pub name: String,
    /// Só existe no servidor.
    pub remote: bool,
    pub current: bool,
    /// Distância do servidor: "↑1 ↓2".
    pub track: String,
    pub date: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub author: String,
    pub date: String,
    /// Branches e tags que apontam para ele.
    pub refs: String,
    pub subject: String,
    /// Ainda não foi enviado.
    pub local: bool,
}

const MAX_COMMITS: &str = "-n500";

fn exec(root: &Path, args: &[&str]) -> Result<(bool, String, String), String> {
    let out = Command::new("git")
        // não trava o repositório: o Claude pode estar usando o git ao mesmo tempo
        .args(["--no-optional-locks", "--literal-pathspecs"])
        // sem isto, nomes com acento viriam como \303\247
        .args(["-c", "core.quotepath=false", "-C"])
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

/// Volta um arquivo ao último commit. A versão atual vai antes para a Lixeira
/// (`trash`); se isso falhar, nada muda.
pub fn discard(
    root: &Path,
    c: &Change,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if c.conflict {
        return Err("Este arquivo está em conflito; não dá para descartar por aqui.".into());
    }
    let path = root.join(&c.path);
    if let Ok(meta) = path.symlink_metadata() {
        if meta.is_dir() {
            return Err("Isto é outro repositório dentro deste; não mexo nele.".into());
        }
        trash(&path)?;
    }
    if c.unstaged == '?' {
        return Ok(());
    }
    // tira da lista do commit; depois traz de volta o que existia nele
    let mut paths = vec![c.path.as_str()];
    paths.extend(c.from.as_deref());
    run(root, &[&["reset", "-q", "--"], &paths[..]].concat())?;
    let old = c.from.as_deref().unwrap_or(&c.path);
    // arquivo novo (A) não existe no commit: não há o que trazer
    if c.staged != 'A' {
        run(root, &["checkout", "-q", "HEAD", "--", old])?;
    }
    Ok(())
}

fn merging(root: &Path) -> bool {
    run(root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok()
}

/// Traz os commits de `b` para a branch atual. Se houver conflito, desfaz tudo
/// e diz em quais arquivos. Devolve o que contar para a pessoa.
pub fn merge(root: &Path, b: &Branch) -> Result<String, String> {
    if merging(root) {
        return Err("Já há uma junção pela metade neste repositório. Termine ela antes.".into());
    }
    // com tudo em commits, desfazer é sempre seguro
    let now = status(root)?;
    if now.changes.iter().any(|c| c.unstaged != '?') {
        return Err("Há mudanças sem commit. Faça o commit (ou descarte) antes de juntar.".into());
    }
    let message = format!("Merge branch '{}'", b.name);
    match run(root, &["merge", "--ff", "-m", &message, &b.full]) {
        Ok(out) if out.contains("Already up to date") => {
            Ok(format!("{} já tem tudo de {}.", now.branch, b.name))
        }
        Ok(_) => Ok(format!("{} agora faz parte de {}.", b.name, now.branch)),
        Err(e) if merging(root) => {
            let files: Vec<String> = status(root)?
                .changes
                .into_iter()
                .filter(|c| c.conflict)
                .map(|c| c.path)
                .collect();
            run(root, &["merge", "--abort"])
                .map_err(|a| format!("A junção parou no meio e não consegui desfazer: {a}"))?;
            Err(if files.is_empty() {
                format!("Não juntei, e está tudo como antes: {e}")
            } else {
                format!(
                    "Não juntei, e está tudo como antes. As duas branches mudaram os mesmos trechos de: {}",
                    files.join(", ")
                )
            })
        }
        Err(e) => Err(e),
    }
}

/// Baixa, só avançando: com commits dos dois lados, avisa em vez de misturar.
pub fn pull(root: &Path) -> Result<(), String> {
    run(root, &["pull", "--ff-only"]).map(drop)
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

/// A atual primeiro, depois as mexidas há menos tempo. As do servidor só
/// aparecem quando não há uma igual aqui.
pub fn branches(root: &Path) -> Result<Vec<Branch>, String> {
    let format = "--format=%(HEAD)%00%(refname)%00%(symref)%00%(upstream:track,nobracket)%00%(committerdate:format:%d/%m/%y)";
    let out = run(
        root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            format,
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    let mut all: Vec<Branch> = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split('\0').collect();
        let [head, full, symref, track, date] = f[..] else {
            continue;
        };
        let local = full.strip_prefix("refs/heads/");
        let Some(name) = local.or(full.strip_prefix("refs/remotes/")) else {
            continue;
        };
        // "origin/HEAD" é só um apelido
        if !symref.is_empty() {
            continue;
        }
        let track = track
            .replace("ahead ", "\u{2191}")
            .replace("behind ", "\u{2193}")
            .replace(',', "")
            .replace("gone", "apagada no servidor");
        all.push(Branch {
            full: full.into(),
            name: name.into(),
            remote: local.is_none(),
            current: head == "*",
            track,
            date: date.into(),
        });
    }
    let here: Vec<String> = all
        .iter()
        .filter(|b| !b.remote)
        .map(|b| b.name.clone())
        .collect();
    all.retain(|b| {
        let short = b.name.split_once('/').map_or("", |(_, n)| n);
        !b.remote || !here.iter().any(|h| h == short)
    });
    all.sort_by_key(|b| (!b.current, b.remote));
    Ok(all)
}

pub fn switch(root: &Path, b: &Branch) -> Result<(), String> {
    let done = if b.remote {
        run(root, &["switch", "--track", &b.name])
    } else {
        run(root, &["switch", &b.name])
    };
    done.map(drop).map_err(|e| {
        if e.contains("would be overwritten") {
            "Não troquei: há mudanças que se perderiam. Faça o commit delas antes.".into()
        } else {
            e
        }
    })
}

/// Cria uma branch a partir de onde estamos e vai para ela.
pub fn create_branch(root: &Path, name: &str) -> Result<(), String> {
    run(root, &["check-ref-format", "--branch", name])
        .map_err(|_| format!("\"{name}\" não serve como nome de branch."))?;
    run(root, &["switch", "-c", name]).map(drop).map_err(|e| {
        if e.contains("already exists") {
            format!("Já existe uma branch \"{name}\".")
        } else {
            e
        }
    })
}

/// Só apaga se nada for perdido: o `-d` recusa commits que não estão em outro lugar.
pub fn delete_branch(root: &Path, b: &Branch) -> Result<(), String> {
    run(root, &["branch", "-d", &b.name])
        .map(drop)
        .map_err(|e| {
            if e.contains("not fully merged") {
                format!("Não apaguei: {} tem commits que só existem nela.", b.name)
            } else {
                e
            }
        })
}

/// Os últimos commits da branch atual.
pub fn history(root: &Path) -> Result<Vec<Commit>, String> {
    let out = run(
        root,
        &[
            "log",
            MAX_COMMITS,
            "--no-show-signature",
            "--date=format:%d/%m/%y %H:%M",
            "--format=%H%x00%h%x00%an%x00%ad%x00%D%x00%s",
        ],
    );
    let out = match out {
        Err(e) if e.contains("does not have any commits") => return Ok(Vec::new()),
        out => out?,
    };
    // sem ligação com o servidor isto falha, e aí ninguém é marcado
    let local = run(root, &["rev-list", MAX_COMMITS, "@{upstream}..HEAD"]).unwrap_or_default();
    let local: std::collections::HashSet<&str> = local.lines().collect();
    Ok(out
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.splitn(6, '\0').collect();
            let [hash, short, author, date, refs, subject] = f[..] else {
                return None;
            };
            Some(Commit {
                local: local.contains(hash),
                hash: hash.into(),
                short: short.into(),
                author: author.into(),
                date: date.into(),
                refs: refs.replace("HEAD -> ", ""),
                subject: subject.into(),
            })
        })
        .collect())
}

fn same(text: impl Into<String>) -> Line {
    Line {
        kind: Kind::Same,
        text: text.into(),
    }
}

/// Mensagem e mudanças de um commit.
pub fn show(root: &Path, c: &Commit) -> Vec<Line> {
    let mut lines = vec![Line {
        kind: Kind::Title,
        text: format!("{}  {}  {}", c.short, c.author, c.date),
    }];
    match run(
        root,
        &["show", "-s", "--no-show-signature", "--format=%B", &c.hash],
    ) {
        Ok(text) => lines.extend(text.trim_end().lines().map(same)),
        Err(e) => return vec![same(e)],
    }
    lines.push(same(""));
    // num merge, compara só com a branch que recebeu
    let args = [
        "show",
        "--no-color",
        "--no-ext-diff",
        "--no-show-signature",
        "-M",
        "--diff-merges=first-parent",
        "--format=",
        &c.hash,
    ];
    match run(root, &args) {
        Ok(text) => lines.extend(parse_files(&text)),
        Err(e) => lines.push(same(e)),
    }
    lines
}

/// Diff de vários arquivos, com o nome de cada um como título.
fn parse_files(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    // dentro das mudanças toda linha começa com espaço, + ou -, então isto
    // só casa com o cabeçalho de verdade
    for part in format!("\n{text}").split("\ndiff --git ").skip(1) {
        if out.len() > MAX_LINES {
            out.push(same("… cortado, é grande demais"));
            break;
        }
        let head = part.lines().next().unwrap_or_default();
        let name = head.rsplit_once(" b/").map_or(head, |(_, n)| n);
        out.push(Line {
            kind: Kind::Title,
            text: name.trim_end_matches('"').into(),
        });
        out.extend(parse_diff(part));
    }
    out
}

/// Os commits mais recentes de uma branch.
pub fn branch_log(root: &Path, b: &Branch) -> Vec<Line> {
    let mut lines = vec![Line {
        kind: Kind::Title,
        text: format!("últimos commits de {}", b.name),
    }];
    let args = [
        "log",
        "-n100",
        "--no-show-signature",
        "--date=format:%d/%m/%y",
        "--format=%h  %ad  %s",
        &b.full,
        "--",
    ];
    match run(root, &args) {
        Ok(text) => lines.extend(text.lines().map(same)),
        Err(e) => lines.push(same(e)),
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
mod tests {
    use super::*;

    /// Repositório de mentira, isolado das configurações do usuário.
    fn repo() -> tempfile::TempDir {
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

    #[test]
    fn branches_e_historico() {
        let (dir, remote) = (repo(), tempfile::tempdir().unwrap());
        let root = dir.path();
        assert!(history(root).unwrap().is_empty() && branches(root).unwrap().is_empty());
        run(remote.path(), &["init", "-q", "--bare"]).unwrap();
        run(
            root,
            &["remote", "add", "origin", remote.path().to_str().unwrap()],
        )
        .unwrap();
        std::fs::write(root.join("ação.txt"), "um\n").unwrap();
        run(root, &["add", "."]).unwrap();
        run(root, &["commit", "-qm", "primeiro"]).unwrap();
        push(root, &status(root).unwrap()).unwrap();

        create_branch(root, "ideia").unwrap();
        assert!(
            create_branch(root, "ideia")
                .unwrap_err()
                .contains("Já existe")
        );
        assert!(create_branch(root, "-x").is_err() && create_branch(root, "a..b").is_err());
        std::fs::write(root.join("ação.txt"), "dois\n").unwrap();
        run(root, &["commit", "-qam", "segundo\n\ncom corpo"]).unwrap();
        run(root, &["push", "-q", "-u", "origin", "ideia"]).unwrap();
        run(root, &["commit", "-q", "--allow-empty", "-m", "terceiro"]).unwrap();

        // só o último ainda não foi enviado
        let log = history(root).unwrap();
        let seen: Vec<_> = log.iter().map(|c| (c.subject.as_str(), c.local)).collect();
        assert_eq!(
            seen,
            [("terceiro", true), ("segundo", false), ("primeiro", false)]
        );
        assert!(log[0].refs.contains("ideia"));
        let lines = show(root, &log[1]);
        let has = |k, t: &str| lines.iter().any(|l| l.kind == k && l.text == t);
        assert!(
            has(Kind::Same, "com corpo") && has(Kind::Title, "ação.txt"),
            "{lines:?}"
        );
        assert!(
            has(Kind::Removed, "-um") && has(Kind::Added, "+dois"),
            "{lines:?}"
        );
        assert!(!lines.iter().any(|l| l.text.starts_with("+++")));

        let all = branches(root).unwrap();
        let names: Vec<_> = all
            .iter()
            .map(|b| (b.name.as_str(), b.current, b.remote))
            .collect();
        assert_eq!(names, [("ideia", true, false), ("main", false, false)]);
        assert_eq!(all[0].track, "\u{2191}1");

        // trocar não pode atropelar uma mudança sem commit
        std::fs::write(root.join("ação.txt"), "não perder\n").unwrap();
        assert!(switch(root, &all[1]).unwrap_err().contains("commit"));
        assert_eq!(
            std::fs::read_to_string(root.join("ação.txt")).unwrap(),
            "não perder\n"
        );
        run(root, &["commit", "-qam", "quarto"]).unwrap();
        switch(root, &all[1]).unwrap();
        assert_eq!(status(root).unwrap().branch, "main");

        // apagar se recusa a perder commits
        assert!(
            delete_branch(root, &all[0])
                .unwrap_err()
                .contains("só existem nela")
        );
        run(root, &["branch", "-qD", "ideia"]).unwrap();
        let all = branches(root).unwrap();
        assert_eq!(
            (all[1].name.as_str(), all[1].remote),
            ("origin/ideia", true)
        );
        switch(root, &all[1]).unwrap();
        assert_eq!(
            status(root).unwrap().upstream.as_deref(),
            Some("origin/ideia")
        );
        assert!(
            branch_log(root, &branches(root).unwrap()[0])[1]
                .text
                .ends_with("segundo")
        );
    }

    #[test]
    fn baixar_so_avanca() {
        let (a, remote, b) = (repo(), tempfile::tempdir().unwrap(), repo());
        run(remote.path(), &["init", "-q", "--bare", "-b", "main"]).unwrap();
        let url = remote.path().to_str().unwrap();
        for r in [a.path(), b.path()] {
            run(r, &["remote", "add", "origin", url]).unwrap();
        }
        let commit = |r: &Path, m| run(r, &["commit", "-q", "--allow-empty", "-m", m]).unwrap();
        commit(a.path(), "1");
        push(a.path(), &status(a.path()).unwrap()).unwrap();
        run(b.path(), &["fetch", "-q"]).unwrap();
        run(b.path(), &["reset", "-q", "--hard", "origin/main"]).unwrap();
        run(b.path(), &["branch", "-q", "-u", "origin/main"]).unwrap();
        commit(a.path(), "2");
        push(a.path(), &status(a.path()).unwrap()).unwrap();
        pull(b.path()).unwrap();
        assert_eq!(history(b.path()).unwrap()[0].subject, "2");

        // commits dos dois lados: avisa e não mistura nada
        commit(b.path(), "meu");
        commit(a.path(), "3");
        push(a.path(), &status(a.path()).unwrap()).unwrap();
        assert!(pull(b.path()).is_err());
        assert_eq!(history(b.path()).unwrap()[0].subject, "meu");
    }

    #[test]
    fn descartar_guarda_a_versao_atual() {
        let (dir, bin) = (repo(), tempfile::tempdir().unwrap());
        let root = dir.path();
        // lixeira de mentira
        let trash = |p: &Path| {
            let to = bin.path().join(p.file_name().unwrap());
            std::fs::rename(p, to).map_err(|e| e.to_string())
        };
        let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
        let read = |f: &str| std::fs::read_to_string(root.join(f)).ok();
        let git = |args: &[&str]| run(root, args).unwrap();
        for f in ["mudou é.txt", "sumiu.txt", "velho.txt", "fica.txt"] {
            write(f, &format!("original de {f}\n"));
        }
        git(&["add", "."]);
        git(&["commit", "-qm", "base"]);

        // parte marcada e parte não, apagado, renomeado, novo marcado e novo
        write("mudou é.txt", "a\n");
        git(&["add", "."]);
        write("mudou é.txt", "b\n");
        std::fs::remove_file(root.join("sumiu.txt")).unwrap();
        git(&["mv", "velho.txt", "outro.txt"]);
        write("marcado.txt", "m\n");
        git(&["add", "marcado.txt"]);
        write("novo.txt", "n\n");
        write("fica.txt", "não mexer\n");

        // se a Lixeira falhar, o arquivo continua como está
        let c = find(&status(root).unwrap(), "mudou é.txt");
        assert!(discard(root, &c, |_| Err("cheia".into())).is_err());
        assert_eq!(read("mudou é.txt").unwrap(), "b\n");

        for f in [
            "mudou é.txt",
            "sumiu.txt",
            "outro.txt",
            "marcado.txt",
            "novo.txt",
        ] {
            discard(root, &find(&status(root).unwrap(), f), trash).unwrap();
        }
        let left = status(root).unwrap().changes;
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(read("fica.txt").unwrap(), "não mexer\n");
        for f in ["mudou é.txt", "sumiu.txt", "velho.txt"] {
            assert_eq!(read(f).unwrap(), format!("original de {f}\n"));
        }
        for (f, t) in [
            ("mudou é.txt", "b\n"),
            ("marcado.txt", "m\n"),
            ("novo.txt", "n\n"),
        ] {
            assert_eq!(std::fs::read_to_string(bin.path().join(f)).unwrap(), t);
        }
        assert!(read("outro.txt").is_none() && read("novo.txt").is_none());
    }

    #[test]
    fn juntar_branches() {
        let dir = repo();
        let root = dir.path();
        let git = |args: &[&str]| run(root, args).unwrap();
        let commit = |f: &str, t: &str| {
            std::fs::write(root.join(f), t).unwrap();
            git(&["add", f]);
            git(&["commit", "-qm", f]);
        };
        let get = |n: &str| {
            branches(root)
                .unwrap()
                .into_iter()
                .find(|b| b.name == n)
                .unwrap()
        };
        commit("a.txt", "1\n");
        create_branch(root, "ideia").unwrap();
        commit("b.txt", "b\n");
        switch(root, &get("main")).unwrap();
        commit("c.txt", "c\n");

        // com mudança sem commit, não começa
        std::fs::write(root.join("a.txt"), "x\n").unwrap();
        assert!(
            merge(root, &get("ideia"))
                .unwrap_err()
                .contains("sem commit")
        );
        git(&["checkout", "-q", "a.txt"]);

        assert!(
            merge(root, &get("ideia"))
                .unwrap()
                .contains("faz parte de main")
        );
        assert!(root.join("b.txt").exists() && root.join("c.txt").exists());
        assert_eq!(history(root).unwrap()[0].subject, "Merge branch 'ideia'");
        assert!(merge(root, &get("ideia")).unwrap().contains("já tem tudo"));

        // conflito: volta exatamente ao que era, inclusive o arquivo solto
        switch(root, &get("ideia")).unwrap();
        commit("a.txt", "da ideia\n");
        switch(root, &get("main")).unwrap();
        commit("a.txt", "da main\n");
        std::fs::write(root.join("solto.txt"), "s\n").unwrap();
        let before = git(&["rev-parse", "HEAD"]);
        let e = merge(root, &get("ideia")).unwrap_err();
        assert!(e.contains("como antes") && e.contains("a.txt"), "{e}");
        assert_eq!(git(&["rev-parse", "HEAD"]), before);
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "da main\n"
        );
        assert_eq!(git(&["status", "--porcelain"]).trim(), "?? solto.txt");

        // uma junção começada por fora não é desfeita por nós
        run(root, &["merge", "ideia"]).unwrap_err();
        assert!(
            merge(root, &get("ideia"))
                .unwrap_err()
                .contains("pela metade")
        );
        assert!(merging(root));
    }
}
