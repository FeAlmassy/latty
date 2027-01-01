//! Conversa com o programa `git`. Nada de tela aqui.

use std::{
    cell::RefCell,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::conflict;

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
    /// Há uma junção pela metade; aqui está a mensagem sugerida para o commit dela.
    pub merging: Option<String>,
    /// Há um rebase pela metade, que só pode ter começado fora do lagit.
    pub rebasing: bool,
}

impl Status {
    pub fn conflicts(&self) -> usize {
        self.changes.iter().filter(|c| c.conflict).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Title,
    Hunk,
    Added,
    Removed,
    Same,
    /// Num conflito: o que está na branch atual e o que vem da outra.
    Mine,
    Other,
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

#[derive(Clone, Debug, Default, PartialEq)]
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
    /// Os commits de onde ele saiu; mais de um numa junção.
    pub parents: Vec<String>,
    /// Quando, em segundos desde 1970.
    pub when: i64,
}

/// Que commits mostrar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum History {
    /// Os da branch atual.
    Here,
    /// Os de todas as branches.
    All,
}

const MAX_COMMITS: &str = "-n500";
pub(crate) const LOG: &str = "--format=%H%x00%h%x00%an%x00%ad%x00%D%x00%P%x00%ct%x00%s";

thread_local! {
    /// Os comandos que mudaram alguma coisa, enquanto alguém estiver anotando.
    static NOTES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Roda `f` e devolve também os comandos do git que ela usou para mudar algo.
pub fn noting<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
    NOTES.with(|n| n.replace(Some(Vec::new())));
    let result = f();
    (result, NOTES.with(|n| n.take()).unwrap_or_default())
}

/// O comando como a pessoa digitaria, se ele muda alguma coisa.
fn readable(args: &[&str]) -> Option<String> {
    let mut args = args;
    while let [first, rest @ ..] = args {
        args = match *first {
            "-c" => rest.get(1..)?,
            a if a.starts_with("--") => rest,
            _ => break,
        };
    }
    let changes = match *args.first()? {
        "add" | "reset" | "commit" | "push" | "pull" | "fetch" | "merge" | "switch"
        | "checkout" | "apply" | "revert" | "cherry-pick" | "restore" | "update-index" => true,
        "branch" => args.contains(&"-d"),
        "tag" => args.len() > 1,
        "stash" => !matches!(args.get(1), Some(&"list" | &"show")),
        _ => false,
    };
    let word = |a: &&str| {
        let line = a.lines().next().unwrap_or_default();
        if line.contains(' ') || a.is_empty() {
            format!("\"{line}\"")
        } else {
            line.to_string()
        }
    };
    changes.then(|| {
        format!(
            "git {}",
            args.iter().map(word).collect::<Vec<_>>().join(" ")
        )
    })
}

/// Saída do git: se deu certo, o que escreveu e os erros.
pub(crate) type Output = Result<(bool, Vec<u8>, String), String>;

/// Roda o git com os bytes exatos, na entrada e na saída. `index` troca a lista de
/// arquivos marcados do repositório por outra: é como a revisão do Claude compara
/// com um momento antigo sem mexer no que a pessoa marcou.
pub(crate) fn exec_bytes(root: &Path, index: Option<&Path>, args: &[&str], input: &[u8]) -> Output {
    let fail = |e| format!("não consegui rodar o git: {e}");
    NOTES.with(|n| {
        if let Some(all) = n.borrow_mut().as_mut() {
            all.extend(readable(args));
        }
    });
    let mut git = Command::new("git");
    if let Some(index) = index {
        git.env("GIT_INDEX_FILE", index);
    }
    let mut child = git
        // não trava o repositório: o Claude pode estar usando o git ao mesmo tempo
        .args(["--no-optional-locks", "--literal-pathspecs"])
        // sem isto, nomes com acento viriam como \303\247
        .args(["-c", "core.quotepath=false", "-C"])
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(if input.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(fail)?;
    if let Some(mut stdin) = child.stdin.take() {
        // se o git desistir antes de ler tudo, o erro dele explica melhor
        stdin.write_all(input).ok();
    }
    let out = child.wait_with_output().map_err(fail)?;
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((out.status.success(), out.stdout, err))
}

fn exec(
    root: &Path,
    index: Option<&Path>,
    args: &[&str],
) -> Result<(bool, String, String), String> {
    let (ok, out, err) = exec_bytes(root, index, args, &[])?;
    Ok((ok, String::from_utf8_lossy(&out).into_owned(), err))
}

/// Roda e devolve a saída, ou a mensagem de erro do git.
pub fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    run_in(root, None, args)
}

pub(crate) fn run_in(root: &Path, index: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let (ok, out, err) = exec(root, index, args)?;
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
    .map(|out| {
        let mut s = parse_status(&out);
        half_done(root, &mut s);
        s
    })
}

/// Vê se há uma junção ou um rebase pela metade.
fn half_done(root: &Path, s: &mut Status) {
    let Ok(dir) = run(root, &["rev-parse", "--absolute-git-dir"]) else {
        return;
    };
    let dir = Path::new(dir.trim_end_matches('\n'));
    s.rebasing = dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists();
    if dir.join("MERGE_HEAD").exists() {
        let message = std::fs::read_to_string(dir.join("MERGE_MSG")).unwrap_or_default();
        s.merging = Some(message.lines().next().unwrap_or_default().to_string());
    }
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
    if c.conflict {
        return conflict::mark(root, c);
    }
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
    // marcar um arquivo em conflito diria ao git que ele está resolvido
    if s.conflicts() > 0 {
        return Err("Há conflitos: resolva antes, um arquivo de cada vez.".into());
    }
    if s.changes.iter().any(|c| c.unstaged != '.') {
        run(root, &["add", "-A"])?;
    } else if s.merging.is_some() {
        // desmarcar tudo faria o git esquecer a junção
        return Err("Está tudo marcado. c termina a junção.".into());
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
    if merging(root) {
        return Err("Há uma junção pela metade. Termine (c) ou desista dela (x) antes.".into());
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

/// Manda para a Lixeira uma cópia do arquivo de agora; ele mesmo não muda.
pub(crate) fn keep_copy(
    path: &Path,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed();
    let now = now.map_or(0, |t| t.as_nanos());
    let dir = std::env::temp_dir().join(format!("lagit-{}-{now}", std::process::id()));
    let copy = dir.join(path.file_name().unwrap_or_default());
    let made = std::fs::create_dir(&dir)
        .and_then(|_| std::fs::copy(path, &copy).map(drop))
        .map_err(|e| format!("não consegui guardar uma cópia: {e}"));
    let done = made.and_then(|_| trash(&copy));
    std::fs::remove_dir_all(&dir).ok();
    done
}

pub(crate) fn merging(root: &Path) -> bool {
    run(root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok()
}

/// Traz os commits de `from` (uma branch, chamada `name`) para a atual. Se houver
/// conflito, a junção fica pela metade, para resolver na tela. Devolve o que contar.
pub fn merge(root: &Path, from: &str, name: &str) -> Result<String, String> {
    let now = status(root)?;
    if now.merging.is_some() || now.rebasing {
        return Err("Já há uma junção pela metade neste repositório. Termine ela antes.".into());
    }
    // com tudo em commits, desistir no meio é sempre seguro
    if now.changes.iter().any(|c| c.unstaged != '?') {
        return Err(
            "Há mudanças sem commit. Faça o commit ou guarde (g na aba 1) antes de juntar.".into(),
        );
    }
    let message = format!("Merge branch '{name}'");
    // rerere resolveria sozinho, sem a pessoa ver
    let args = [
        "-c",
        "merge.conflictStyle=merge",
        "-c",
        "rerere.enabled=false",
        "merge",
        "--ff",
        "--no-autostash",
        "-m",
        &message,
        from,
    ];
    match run(root, &args) {
        Ok(out) if out.contains("Already up to date") => {
            Ok(format!("{} já tem tudo de {name}.", now.branch))
        }
        Ok(_) => Ok(format!("{name} agora faz parte de {}.", now.branch)),
        Err(e) if merging(root) => {
            let n = status(root)?.conflicts();
            if n > 0 {
                return Err(conflict::explain(n));
            }
            give_up(root)?;
            Err(format!("Não juntei, e está tudo como antes: {e}"))
        }
        Err(e) => Err(e),
    }
}

/// Desiste da junção: tudo volta a ser como antes dela.
pub fn give_up(root: &Path) -> Result<(), String> {
    run(root, &["merge", "--abort"])
        .map(drop)
        .map_err(|e| format!("Não consegui desfazer a junção: {e}"))
}

/// Baixa, só avançando: com commits dos dois lados, avisa em vez de misturar.
pub fn pull(root: &Path) -> Result<(), String> {
    run(root, &["pull", "--ff-only"]).map(drop).map_err(|e| {
        if e.contains("fast-forward") || e.contains("iverging") {
            "Há commits aqui e no servidor. m junta os do servidor com os seus.".into()
        } else {
            e
        }
    })
}

/// Sem as preferências da pessoa, que mudariam o formato.
const DIFF: [&str; 7] = [
    "diff",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "-U3",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];
/// Título da parte do diff que já vai no commit.
pub(crate) const STAGED: &str = "marcado para o commit";

/// O comando que mostra a parte marcada ou a não marcada de um arquivo.
pub(crate) fn diff_args(c: &Change, staged: bool) -> Vec<&str> {
    let mut args = DIFF.to_vec();
    if staged {
        args.extend(["--cached", "-M"]);
    }
    args.extend(["--", &c.path]);
    args.extend(c.from.as_deref().filter(|_| staged));
    args
}

/// O que mudou num arquivo: primeiro o que não está marcado, depois o marcado.
pub fn diff(root: &Path, c: &Change) -> Vec<Line> {
    diff_in(root, None, c)
}

/// Com `index`, o que mudou desde aquele momento.
pub(crate) fn diff_in(root: &Path, index: Option<&Path>, c: &Change) -> Vec<Line> {
    let mut out = Vec::new();
    let options = DIFF;
    if c.unstaged == '?' {
        // sai com código 1 quando há diferença, o que aqui é o normal
        let text = exec(
            root,
            None,
            &[&options[..], &["--no-index", "--", "/dev/null", &c.path]].concat(),
        );
        add_part(&mut out, "arquivo novo", text);
    } else if c.conflict {
        return conflict::view(root, c);
    } else {
        if c.unstaged != '.' {
            let text = exec(root, index, &diff_args(c, false));
            let title = match index {
                Some(_) => "mudou desde o pedido",
                None => "não marcado",
            };
            add_part(&mut out, title, text);
        }
        if c.staged != '.' {
            add_part(&mut out, STAGED, exec(root, None, &diff_args(c, true)));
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
            lines.push(same("… cortado, é grande demais"));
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
    create_branch_at(root, name, "HEAD")
}

/// Igual, mas a partir de outro commit.
pub fn create_branch_at(root: &Path, name: &str, from: &str) -> Result<(), String> {
    run(root, &["check-ref-format", "--branch", name])
        .map_err(|_| format!("\"{name}\" não serve como nome de branch."))?;
    let mut args = vec!["switch", "-c", name];
    // num repositório sem commits, HEAD ainda não existe
    if from != "HEAD" {
        args.extend(["--no-track", from]);
    }
    run(root, &args).map(drop).map_err(|e| {
        if e.contains("would be overwritten") {
            "Não criei: há mudanças que se perderiam. Faça o commit delas antes.".into()
        } else if e.contains("already exists") {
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
pub fn history(root: &Path, which: History) -> Result<Vec<Commit>, String> {
    let mut args = vec![
        "log",
        MAX_COMMITS,
        "--no-show-signature",
        "--topo-order",
        "--date=format:%d/%m/%y %H:%M",
        LOG,
    ];
    if which == History::All {
        args.extend(["HEAD", "--branches", "--remotes"]);
    }
    let out = run(root, &args);
    let out = match out {
        Err(e) if e.contains("does not have any commits") || e.contains("revision 'HEAD'") => {
            return Ok(Vec::new());
        }
        out => out?,
    };
    // sem ligação com o servidor isto falha, e aí ninguém é marcado
    let local = run(root, &["rev-list", MAX_COMMITS, "@{upstream}..HEAD"]).unwrap_or_default();
    let local: std::collections::HashSet<&str> = local.lines().collect();
    let mut all = parse_log(&out);
    for c in &mut all {
        c.local = local.contains(c.hash.as_str());
    }
    Ok(all)
}

pub(crate) fn parse_log(out: &str) -> Vec<Commit> {
    let one = |line: &str| {
        let f: Vec<&str> = line.splitn(8, '\0').collect();
        let [hash, short, author, date, refs, parents, when, subject] = f[..] else {
            return None;
        };
        Some(Commit {
            local: false,
            hash: hash.into(),
            short: short.into(),
            author: author.into(),
            date: date.into(),
            refs: refs.replace("HEAD -> ", ""),
            subject: subject.into(),
            parents: parents.split_whitespace().map(String::from).collect(),
            when: when.parse().unwrap_or(0),
        })
    };
    out.lines().filter_map(one).collect()
}

pub(crate) fn same(text: impl Into<String>) -> Line {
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
pub(crate) fn parse_files(text: &str) -> Vec<Line> {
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
    line_of(diff, *blocks(diff).first()?)
}

/// Onde começa cada trecho (ou conflito) no detalhe de um arquivo.
pub fn blocks(diff: &[Line]) -> Vec<usize> {
    let hunks = diff.iter().enumerate();
    hunks
        .filter(|(_, l)| l.kind == Kind::Hunk)
        .map(|(i, _)| i)
        .collect()
}

/// O número de cada linha no arquivo: o de agora ou, nas apagadas, o de antes.
pub fn numbers(diff: &[Line]) -> Vec<Option<u32>> {
    let mut at: Option<(u32, u32)> = None;
    let start = |text: &str, sign| {
        let number = text.split(' ').find_map(|w| w.strip_prefix(sign))?;
        number.split(',').next()?.parse::<u32>().ok()
    };
    let one = |l: &Line| {
        let (old, new) = match l.kind {
            Kind::Title => {
                at = None;
                return None;
            }
            Kind::Hunk => {
                at = start(&l.text, '-').zip(start(&l.text, '+'));
                return None;
            }
            _ => at.as_mut()?,
        };
        let number = match l.kind {
            Kind::Removed => old,
            Kind::Added => new,
            // "\\ No newline at end of file"
            _ if l.text.starts_with('\\') => return None,
            _ => {
                *old += 1;
                new
            }
        };
        *number += 1;
        Some(*number - 1)
    };
    diff.iter().map(one).collect()
}

/// Linha do arquivo em que muda o trecho que começa em `at`.
pub fn line_of(diff: &[Line], at: usize) -> Option<u32> {
    let text = &diff[at].text;
    if let Some((_, line)) = text.split_once(conflict::LINE) {
        return line.parse().ok();
    }
    let start = text.split_once('+')?.1.split([',', ' ']).next()?;
    let start: u32 = start.parse().ok()?;
    let before = diff[at + 1..]
        .iter()
        .take_while(|l| l.kind == Kind::Same)
        .count();
    Some((start + before as u32).max(1))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Repositório de mentira, isolado das configurações do usuário.
    pub(crate) fn repo() -> tempfile::TempDir {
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

    pub(crate) fn find(s: &Status, path: &str) -> Change {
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
        let n: Vec<_> = numbers(&d).into_iter().flatten().collect();
        assert_eq!(n, [1, 2, 3, 4, 1, 2, 2, 3]);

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
        assert!(
            history(root, History::Here).unwrap().is_empty() && branches(root).unwrap().is_empty()
        );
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
        let log = history(root, History::Here).unwrap();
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
        assert_eq!(history(b.path(), History::Here).unwrap()[0].subject, "2");

        // commits dos dois lados: avisa e não mistura nada
        commit(b.path(), "meu");
        commit(a.path(), "3");
        push(a.path(), &status(a.path()).unwrap()).unwrap();
        assert!(pull(b.path()).unwrap_err().contains("m junta"));
        assert_eq!(history(b.path(), History::Here).unwrap()[0].subject, "meu");
        // e aí dá para juntar os do servidor
        merge(b.path(), "@{upstream}", "origin/main").unwrap();
        let s = status(b.path()).unwrap();
        assert_eq!((s.ahead, s.behind), (2, 0));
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
            merge(root, &get("ideia").full, "ideia")
                .unwrap_err()
                .contains("sem commit")
        );
        git(&["checkout", "-q", "a.txt"]);

        assert!(
            merge(root, &get("ideia").full, "ideia")
                .unwrap()
                .contains("faz parte de main")
        );
        assert!(root.join("b.txt").exists() && root.join("c.txt").exists());
        assert_eq!(
            history(root, History::Here).unwrap()[0].subject,
            "Merge branch 'ideia'"
        );
        assert!(
            merge(root, &get("ideia").full, "ideia")
                .unwrap()
                .contains("já tem tudo")
        );

        // conflito: fica pela metade, e desistir volta exatamente ao que era,
        // inclusive o arquivo solto
        switch(root, &get("ideia")).unwrap();
        commit("a.txt", "da ideia\n");
        switch(root, &get("main")).unwrap();
        commit("a.txt", "da main\n");
        std::fs::write(root.join("solto.txt"), "s\n").unwrap();
        let before = git(&["rev-parse", "HEAD"]);
        let e = merge(root, &get("ideia").full, "ideia").unwrap_err();
        assert!(e.contains("1 arquivo"), "{e}");
        let s = status(root).unwrap();
        assert_eq!(s.merging.as_deref(), Some("Merge branch 'ideia'"));
        assert_eq!(s.conflicts(), 1);
        assert!(toggle_all(root, &s).is_err());
        assert!(
            merge(root, &get("ideia").full, "ideia")
                .unwrap_err()
                .contains("pela metade")
        );
        give_up(root).unwrap();
        assert_eq!(git(&["rev-parse", "HEAD"]), before);
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "da main\n"
        );
        assert_eq!(git(&["status", "--porcelain"]).trim(), "?? solto.txt");
        assert_eq!(status(root).unwrap().merging, None);
    }

    #[test]
    fn anota_so_o_que_muda() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("a"), "1").unwrap();
        let (_, notes) = noting(|| {
            toggle(root, &find(&status(root).unwrap(), "a")).unwrap();
            run(root, &["commit", "-m", "uma frase\n\ncorpo"]).unwrap();
            history(root, History::All).unwrap();
        });
        assert_eq!(notes, ["git add -A -- a", "git commit -m \"uma frase\""]);
        // depois, ninguém mais está anotando
        assert!(noting(|| ()).1.is_empty());
    }
}
