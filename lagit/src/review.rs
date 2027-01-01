//! O que o Claude mudou desde um pedido.
//!
//! O Claude Code avisa a cada pedido (e antes de mexer em arquivos), e aí
//! guardamos como tudo estava, numa lista de arquivos só nossa, em `.git/latty`.
//! O que a pessoa marcou para o commit não é tocado. Aceitar uma mudança é pôr ela
//! nessa lista; desfazer é voltar o arquivo ao que está nela.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::git::{self, Change, Line, diff_in, exec_bytes, keep_copy, run, run_in};

/// Pasta em que ficam os pedidos. Só o programa de verdade define.
pub struct Folder(pub PathBuf);
impl gpui::Global for Folder {}

/// Arquivo novo maior que isto fica de fora: copiar cada um encheria o disco.
const BIG: u64 = 5 * 1024 * 1024;
/// Mais arquivos novos que isto é sinal de pasta de programa, não de trabalho.
const MANY: usize = 5000;
const KEEP: usize = 20;
const DAYS: u64 = 7;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Começa pela hora, em milissegundos, então a ordem do nome é a do tempo.
    pub id: String,
    pub prompt: String,
    /// Por que não deu para guardar este momento.
    #[serde(default)]
    pub problem: Option<String>,
}

/// O que mostrar na tela.
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    pub request: Request,
    pub index: PathBuf,
    pub changes: Vec<Change>,
    /// Quantos pedidos atrás, e quantos há.
    pub back: usize,
    pub total: usize,
    /// Repositórios em que este pedido mudou alguma coisa.
    pub places: Vec<PathBuf>,
}

fn millis() -> u64 {
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    now.as_millis() as u64
}

fn age(id: &str) -> Duration {
    let then = id.split('-').next().and_then(|t| t.parse().ok());
    Duration::from_millis(millis().saturating_sub(then.unwrap_or(0)))
}

fn old(id: &str) -> bool {
    age(id) > Duration::from_secs(DAYS * 24 * 3600)
}

/// "agora", "há 5 min", "há 2 h", "há 3 dias"
pub fn ago(id: &str) -> String {
    let m = age(id).as_secs() / 60;
    match (m, m / 60, m / 60 / 24) {
        (0, ..) => "agora há pouco".into(),
        (m, 0, _) => format!("há {m} min"),
        (_, h, 0) => format!("há {h} h"),
        (_, _, 1) => "há 1 dia".into(),
        (_, _, d) => format!("há {d} dias"),
    }
}

fn text(e: std::io::Error) -> String {
    format!("não consegui guardar: {e}")
}

/// Grava de uma vez só: quem ler nunca vê pela metade.
fn write(file: &Path, data: &impl Serialize) -> Result<(), String> {
    let data = serde_json::to_string(data).map_err(|e| e.to_string())?;
    let new = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&new, data).map_err(text)?;
    std::fs::rename(new, file).map_err(text)
}

fn read(file: &Path) -> Option<Request> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

// ------------------------------------------------------------- guardar

/// O Claude Code chamou: `input` é o que ele conta, `state` a nossa pasta.
pub fn hook(input: &str, state: &Path) -> Result<(), String> {
    let v: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let word = |k: &str| v[k].as_str().unwrap_or_default();
    let cwd = PathBuf::from(word("cwd"));
    let safe = |c: &char| c.is_ascii_alphanumeric() || *c == '-';
    let session: String = word("session_id").chars().filter(safe).collect();
    if session.is_empty() || !cwd.is_absolute() {
        return Err("não entendi o aviso do Claude".into());
    }
    let sessions = state.join("sessoes");
    let file = sessions.join(format!("{session}.json"));
    if word("hook_event_name") == "UserPromptSubmit" {
        // recado automático de tarefa em segundo plano, e não um pedido da pessoa
        if word("prompt")
            .trim_start()
            .starts_with("<task-notification")
        {
            return Ok(());
        }
        let before = read(&file);
        let short: String = session.chars().take(8).collect();
        let prompt = word("prompt")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let request = Request {
            id: format!("{:013}-{short}", millis()),
            prompt: prompt.chars().take(200).collect(),
            problem: None,
        };
        std::fs::create_dir_all(&sessions).map_err(text)?;
        std::fs::create_dir_all(state.join("pedidos").join(&request.id)).map_err(text)?;
        write(&file, &request)?;
        clean_state(state);
        // onde ele está, e onde mexeu no pedido anterior
        let mut all: Vec<PathBuf> = repo_of(&cwd).into_iter().collect();
        all.extend(before.iter().flat_map(|r| repos(state, &r.id)));
        return capture_all(all, &request, state);
    }
    // antes de usar uma ferramenta: pode ser em outro repositório
    let Some(request) = read(&file) else {
        return Ok(());
    };
    let input = &v["tool_input"];
    let mut all: Vec<PathBuf> = repo_of(&cwd).into_iter().collect();
    for key in ["file_path", "notebook_path"] {
        all.extend(input[key].as_str().and_then(|p| repo_of(&cwd.join(p))));
    }
    all.extend(mentioned(
        input["command"].as_str().unwrap_or_default(),
        &cwd,
    ));
    capture_all(all, &request, state)
}

/// O repositório em que um caminho está, sem chamar o git: é rápido, e roda antes
/// de cada ferramenta.
fn repo_of(path: &Path) -> Option<PathBuf> {
    let found = path.ancestors().find(|p| p.join(".git").exists())?;
    // a pasta da pessoa inteira como repositório: grande demais, e cheia de coisa
    // que não é trabalho
    if found.parent().is_none() || std::env::home_dir().is_some_and(|h| h == found) {
        return None;
    }
    found.canonicalize().ok()
}

/// Repositórios citados num comando: `cd ~/lagit && ...`, `/x/y/a.rs`.
fn mentioned(command: &str, cwd: &Path) -> Vec<PathBuf> {
    const WORDS: usize = 400;
    let home = std::env::home_dir().unwrap_or_default();
    let split = |c: char| c.is_whitespace() || "\"'`;|&()<>=,:".contains(c);
    let mut found = Vec::new();
    for word in command.split(split).filter(|w| !w.is_empty()).take(WORDS) {
        let rest = ["~/", "$HOME/", "${HOME}/"]
            .iter()
            .find_map(|h| word.strip_prefix(h));
        let path = match rest {
            Some(rest) => home.join(rest),
            None => cwd.join(word),
        };
        // ".." no meio só dá para resolver com o que existe
        let real = path.ancestors().find_map(|p| p.canonicalize().ok());
        if let Some(repo) = real.and_then(|p| repo_of(&p))
            && !found.contains(&repo)
        {
            found.push(repo);
        }
    }
    found
}

fn capture_all(mut all: Vec<PathBuf>, request: &Request, state: &Path) -> Result<(), String> {
    all.sort();
    all.dedup();
    for root in all {
        let mut name = DefaultHasher::new();
        root.hash(&mut name);
        let mark = state.join("pedidos").join(&request.id);
        let mark = mark.join(format!("{:016x}", name.finish()));
        if mark.exists() {
            continue;
        }
        capture(&root, request)?;
        std::fs::write(mark, root.to_string_lossy().as_bytes()).map_err(text)?;
    }
    Ok(())
}

/// Os repositórios guardados num pedido.
fn repos(state: &Path, id: &str) -> Vec<PathBuf> {
    let list = std::fs::read_dir(state.join("pedidos").join(id));
    let files = list.into_iter().flatten().flatten();
    let mut all: Vec<PathBuf> = files
        .filter_map(|f| std::fs::read_to_string(f.path()).ok())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect();
    all.sort();
    all
}

/// Nossa pasta dentro do `.git`.
fn store(root: &Path) -> Result<PathBuf, String> {
    let dir = run(root, &["rev-parse", "--absolute-git-dir"])?;
    Ok(PathBuf::from(dir.trim_end_matches('\n')).join("latty"))
}

/// Guarda como o repositório está agora.
pub(crate) fn capture(root: &Path, request: &Request) -> Result<(), String> {
    let store = store(root)?;
    std::fs::create_dir_all(&store).map_err(text)?;
    let file = |end: &str| store.join(format!("{}.{end}", request.id));
    let done = file("json");
    // o Claude usa várias ferramentas ao mesmo tempo: só a primeira guarda, e as
    // outras esperam, para não mexerem em nada antes
    let lock = file("trava");
    let first = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock);
    if first.is_err() {
        for _ in 0..200 {
            if done.exists() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        return Err("outro aviso do Claude demorou demais".into());
    }
    let index = file("index");
    let problem = fill(root, &store, &index).err();
    let request = Request {
        problem,
        ..request.clone()
    };
    write(&done, &request)?;
    std::fs::remove_file(lock).ok();
    clean_store(&store);
    Ok(())
}

fn fill(root: &Path, store: &Path, index: &Path) -> Result<(), String> {
    // parte da lista do git, que já sabe o que não mudou: fica rápido
    let real = store.with_file_name("index");
    if real.exists() {
        std::fs::copy(real, index).map_err(text)?;
    }
    run_in(
        root,
        Some(index),
        &["-c", "core.safecrlf=false", "add", "-u"],
    )?;
    let new = new_files(root, index)?;
    if new.len() > MANY {
        return Err(format!(
            "há {} arquivos novos neste repositório, e são demais",
            new.len()
        ));
    }
    add(root, index, &new)
}

/// Arquivos que esta lista não conhece, menos os ignorados e os enormes.
fn new_files(root: &Path, index: &Path) -> Result<Vec<String>, String> {
    let args = ["ls-files", "--others", "--exclude-standard", "-z"];
    let out = run_in(root, Some(index), &args)?;
    let fits = |f: &&str| {
        // com "/" no fim, é outro repositório dentro deste
        let meta = root.join(f).symlink_metadata();
        !f.is_empty() && !f.ends_with('/') && meta.is_ok_and(|m| !m.is_dir() && m.len() <= BIG)
    };
    Ok(out.split('\0').filter(fits).map(String::from).collect())
}

/// Põe na lista como estes arquivos estão agora (ou que foram apagados).
fn add(root: &Path, index: &Path, files: &[String]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let args = [
        "-c",
        "core.safecrlf=false",
        "add",
        "-A",
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ];
    match exec_bytes(root, Some(index), &args, files.join("\0").as_bytes())? {
        (true, ..) => Ok(()),
        (_, _, e) => Err(e.trim().into()),
    }
}

fn clean_store(store: &Path) {
    let all = ids(store);
    let gone = all
        .iter()
        .enumerate()
        .filter(|(i, id)| *i >= KEEP || old(id));
    for (_, id) in gone {
        for end in ["json", "index", "trava"] {
            std::fs::remove_file(store.join(format!("{id}.{end}"))).ok();
        }
    }
}

fn clean_state(state: &Path) {
    for id in names(&state.join("pedidos")).iter().filter(|id| old(id)) {
        std::fs::remove_dir_all(state.join("pedidos").join(id)).ok();
    }
    let sessions = state.join("sessoes");
    for name in names(&sessions) {
        let file = sessions.join(name);
        if read(&file).is_some_and(|r| old(&r.id)) {
            std::fs::remove_file(file).ok();
        }
    }
}

fn names(dir: &Path) -> Vec<String> {
    let list = std::fs::read_dir(dir).into_iter().flatten().flatten();
    list.map(|f| f.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Os pedidos guardados aqui, do mais novo ao mais antigo.
fn ids(store: &Path) -> Vec<String> {
    let all = names(store);
    let mut all: Vec<String> = all
        .iter()
        .filter_map(|n| n.strip_suffix(".json").map(String::from))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

// ------------------------------------------------------------- revisar

/// O que mudou desde o pedido de `back` pedidos atrás. `None` = nenhum guardado.
pub fn load(root: &Path, state: Option<&Path>, back: usize) -> Result<Option<Review>, String> {
    let store = store(root)?;
    let all = ids(&store);
    let back = back.min(all.len().saturating_sub(1));
    let Some(id) = all.get(back) else {
        return Ok(None);
    };
    let Some(request) = read(&store.join(format!("{id}.json"))) else {
        return Ok(None);
    };
    let index = store.join(format!("{id}.index"));
    let changes = match request.problem {
        Some(_) => Vec::new(),
        None => changes(root, &index)?,
    };
    Ok(Some(Review {
        places: state.map_or(Vec::new(), |s| changed(s, id)),
        total: all.len(),
        request,
        index,
        changes,
        back,
    }))
}

fn changes(root: &Path, index: &Path) -> Result<Vec<Change>, String> {
    let args = [
        "diff",
        "--name-status",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--ignore-submodules=all",
    ];
    let out = run_in(root, Some(index), &args)?;
    let change = |path: &str, letter| Change {
        path: path.into(),
        from: None,
        staged: '.',
        unstaged: letter,
        conflict: false,
    };
    let mut fields = out.split('\0');
    let mut all = Vec::new();
    while let (Some(letter), Some(path)) =
        (fields.next().and_then(|l| l.chars().next()), fields.next())
    {
        all.push(change(path, letter));
    }
    all.extend(new_files(root, index)?.iter().map(|f| change(f, '?')));
    all.sort_by_key(|c| c.path.to_lowercase());
    all.dedup_by(|a, b| a.path == b.path);
    Ok(all)
}

/// Os repositórios em que este pedido mudou alguma coisa.
fn changed(state: &Path, id: &str) -> Vec<PathBuf> {
    let any = |root: &PathBuf| {
        let index = store(root).map(|s| s.join(format!("{id}.index")));
        index
            .and_then(|i| changes(root, &i))
            .is_ok_and(|c| !c.is_empty())
    };
    repos(state, id).into_iter().filter(any).collect()
}

/// Onde abrir: o repositório de `here`, se o último pedido mexeu nele; senão, o
/// primeiro em que ele mexeu.
pub fn latest(state: &Path, here: &Path) -> Option<PathBuf> {
    let id = names(&state.join("pedidos")).into_iter().max()?;
    let here = repo_of(here);
    let all = changed(state, &id);
    let same = all.iter().find(|r| Some(*r) == here.as_ref());
    same.or(all.first()).cloned()
}

fn fresh(root: &Path, index: &Path, c: &Change, seen: &[Line]) -> Result<(), String> {
    if diff_in(root, Some(index), c) == seen {
        return Ok(());
    }
    Err("O arquivo mudou enquanto isso. Confira e tente de novo.".into())
}

/// Aceita as mudanças do arquivo: ele sai da revisão. Nada muda no arquivo.
pub fn accept(root: &Path, index: &Path, c: &Change, seen: &[Line]) -> Result<(), String> {
    fresh(root, index, c, seen)?;
    add(root, index, std::slice::from_ref(&c.path))
}

pub fn accept_all(root: &Path, r: &Review) -> Result<(), String> {
    if changes(root, &r.index)? != r.changes {
        return Err("Apareceram outras mudanças agora. Confira e tente de novo.".into());
    }
    let files: Vec<String> = r.changes.iter().map(|c| c.path.clone()).collect();
    add(root, &r.index, &files)
}

/// Volta o arquivo ao que era no pedido. A versão de agora vai para a Lixeira.
pub fn undo(
    root: &Path,
    index: &Path,
    c: &Change,
    seen: &[Line],
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    fresh(root, index, c, seen)?;
    let path = root.join(&c.path);
    if c.unstaged == '?' {
        return trash(&path);
    }
    keep_copy(&path, trash)?;
    run_in(root, Some(index), &["checkout", "-q", "--", &c.path]).map(drop)
}

/// O que mudou num arquivo desde o pedido.
pub fn detail(root: &Path, index: &Path, c: &Change) -> Vec<Line> {
    git::diff_in(root, Some(index), c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        git::{status, tests::repo},
        hunks,
    };
    use serde_json::json;

    fn ask(state: &Path, cwd: &Path, prompt: &str) {
        let v = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "abc-1",
                        "cwd": cwd, "prompt": prompt });
        hook(&v.to_string(), state).unwrap();
        // dois pedidos no mesmo milissegundo teriam o mesmo nome
        std::thread::sleep(Duration::from_millis(3));
    }

    fn tool(state: &Path, cwd: &Path, input: Value) {
        let v = json!({ "hook_event_name": "PreToolUse", "session_id": "abc-1",
                        "cwd": cwd, "tool_input": input });
        hook(&v.to_string(), state).unwrap();
    }

    fn start(root: &Path) -> String {
        let text: String = (1..=30).map(|n| format!("{n}\n")).collect();
        std::fs::write(root.join("é.txt"), &text).unwrap();
        std::fs::write(root.join("some.txt"), "s\n").unwrap();
        std::fs::write(root.join(".gitignore"), "fora/\n").unwrap();
        run(root, &["add", "."]).unwrap();
        run(root, &["commit", "-qm", "base"]).unwrap();
        text
    }

    #[test]
    fn so_o_que_mudou_desde_o_pedido() {
        let (dir, state) = (repo(), tempfile::tempdir().unwrap());
        let (root, state) = (&dir.path().canonicalize().unwrap(), state.path());
        let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        let base = start(root);
        assert_eq!(load(root, None, 0).unwrap(), None);

        // mudanças da pessoa, uma delas já marcada para o commit
        let mine = base.replace("2\n3\n", "2\nMEU\n");
        write("é.txt", &mine);
        run(root, &["add", "é.txt"]).unwrap();
        write("meu.txt", "meu\n");
        let marked = run(root, &["ls-files", "-s"]).unwrap();
        ask(state, root, "muda  o\narquivo");

        // o Claude muda dois trechos, cria, apaga e mexe num arquivo ignorado
        let his = mine
            .replace("10\n", "DEZ\n")
            .replace("25\n", "VINTE E CINCO\n");
        write("é.txt", &his);
        write("novo.txt", "n\n");
        std::fs::remove_file(root.join("some.txt")).unwrap();
        std::fs::create_dir(root.join("fora")).unwrap();
        write("fora/x", "x");
        std::fs::write(root.join("enorme.bin"), vec![0; BIG as usize + 1]).unwrap();

        let get = || load(root, Some(state), 0).unwrap().unwrap();
        let r = get();
        assert_eq!(r.request.prompt, "muda o arquivo");
        assert_eq!(r.places, std::slice::from_ref(root));
        let list: Vec<_> = r
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.unstaged))
            .collect();
        assert_eq!(list, [("novo.txt", '?'), ("some.txt", 'D'), ("é.txt", 'M')]);
        let i = Some(r.index.as_path());
        let seen = |c: &Change| detail(root, &r.index, c);
        let (new, gone, file) = (&r.changes[0], &r.changes[1], &r.changes[2]);
        assert!(!seen(file).iter().any(|l| l.text.contains("+MEU")));

        // aceita um trecho: sai da lista, e o arquivo não muda
        hunks::toggle(root, i, file, 0, &seen(file)).unwrap();
        assert_eq!(read("é.txt"), his);
        assert_eq!(git::blocks(&seen(file)).len(), 1);
        // desfaz o outro: volta só ele
        hunks::discard(root, i, file, 0, &seen(file), |_| Ok(())).unwrap();
        assert_eq!(read("é.txt"), mine.replace("10\n", "DEZ\n"));
        // desfaz o que apagou e o que criou
        undo(root, &r.index, gone, &seen(gone), |_| {
            panic!("não há o que guardar")
        })
        .unwrap();
        assert_eq!(read("some.txt"), "s\n");
        let bin = |p: &Path| std::fs::remove_file(p).map_err(|e| e.to_string());
        undo(root, &r.index, new, &seen(new), bin).unwrap();
        assert!(get().changes.is_empty() && !root.join("novo.txt").exists());
        // o que a pessoa marcou está igual
        assert_eq!(run(root, &["ls-files", "-s"]).unwrap(), marked);

        // desfazer um arquivo inteiro volta ao pedido, e não ao último commit
        ask(state, root, "outro");
        let before = read("é.txt");
        write("é.txt", "tudo diferente\n");
        let r = get();
        let c = &r.changes[0];
        let seen = detail(root, &r.index, c);
        write("é.txt", "mais diferente\n");
        assert!(undo(root, &r.index, c, &seen, |_| Ok(())).is_err());
        assert!(accept(root, &r.index, c, &seen).is_err());
        let seen = detail(root, &r.index, c);
        assert!(undo(root, &r.index, c, &seen, |_| Err("cheia".into())).is_err());
        assert_eq!(read("é.txt"), "mais diferente\n");
        undo(root, &r.index, c, &seen, |_| Ok(())).unwrap();
        assert_eq!(read("é.txt"), before);

        // desde o pedido anterior, com tudo aceito de uma vez
        write("novo.txt", "n\n");
        let r = load(root, None, 9).unwrap().unwrap();
        assert_eq!((r.back, r.total), (1, 2));
        write("outro.txt", "o\n");
        assert!(accept_all(root, &r).is_err(), "apareceu outro arquivo");
        accept_all(root, &load(root, None, 1).unwrap().unwrap()).unwrap();
        assert!(load(root, None, 1).unwrap().unwrap().changes.is_empty());
        assert_eq!(get().changes.len(), 2);
        assert!(
            status(root)
                .unwrap()
                .changes
                .iter()
                .any(|c| c.path == "novo.txt")
        );
    }

    #[test]
    fn outros_repositorios() {
        let (a, b, c) = (repo(), repo(), repo());
        let home = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let state = state.path();
        let [a, b, c] = [&a, &b, &c].map(|d| {
            start(d.path());
            d.path().canonicalize().unwrap()
        });
        // o Claude foi aberto numa pasta que não é repositório
        ask(state, home.path(), "mexe em tudo");
        assert_eq!(latest(state, home.path()), None);
        tool(
            state,
            home.path(),
            json!({ "file_path": a.join("nova/pasta/x.txt") }),
        );
        tool(
            state,
            home.path(),
            json!({ "command": format!("cd {} && ls", b.display()) }),
        );
        std::fs::write(a.join("x.txt"), "1").unwrap();
        std::fs::write(b.join("x.txt"), "1").unwrap();
        // já guardado: não guarda de novo por cima
        tool(state, &b, json!({ "file_path": a.join("x.txt") }));
        let mut want = vec![a.clone(), b.clone()];
        want.sort();
        assert_eq!(load(&a, Some(state), 0).unwrap().unwrap().places, want);
        assert_eq!(load(&c, Some(state), 0).unwrap(), None);
        assert_eq!(latest(state, &b.join("sub")), Some(b.clone()));
        assert_eq!(latest(state, &c), want.first().cloned());

        // no pedido seguinte, os de antes já são guardados no começo
        ask(state, home.path(), "de novo");
        assert_eq!(latest(state, &a), None);
        std::fs::write(a.join("y.txt"), "1").unwrap();
        let r = load(&a, Some(state), 0).unwrap().unwrap();
        assert_eq!((r.changes.len(), r.places), (1, vec![a]));
    }

    #[test]
    fn avisos_ao_mesmo_tempo_e_limpeza() {
        let dir = repo();
        let root = dir.path();
        start(root);
        let request = |id: String| Request {
            id,
            prompt: String::new(),
            problem: None,
        };
        let one = request(format!("{:013}-a", millis()));
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| {
                    capture(root, &one).unwrap();
                    std::fs::write(root.join("some.txt"), "mudou\n").unwrap();
                });
            }
        });
        assert_eq!(load(root, None, 0).unwrap().unwrap().changes.len(), 1);
        // os de mais de uma semana somem
        capture(root, &request("0000000000001-b".into())).unwrap();
        assert_eq!(load(root, None, 0).unwrap().unwrap().total, 1);
        assert!(hook("{}", root).is_err() && hook("x", root).is_err());
    }
}
