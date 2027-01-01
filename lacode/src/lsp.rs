//! A conversa com os programas que entendem as linguagens (rust-analyzer, ty,
//! clangd), pelo protocolo LSP. Um programa por linguagem e projeto, ligado ao
//! abrir o primeiro arquivo e desligado um tempo depois de fechar o último.
//!
//! Escrever e ler acontecem em threads próprias: a tela nunca espera.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    future::Future,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime},
};

use futures::{
    FutureExt, StreamExt,
    channel::{mpsc as events, oneshot},
    future::{LocalBoxFuture, Shared},
};
use gpui::{App, AsyncApp, Global, WeakEntity};
use gpui_component::input::Rope;
use lsp_types::{Diagnostic, TextEdit, WorkspaceEdit};
use serde_json::{Value, json};

use crate::{
    editor::FileEditor,
    edits, files,
    servers::{self, Kind},
};

type Job = Box<dyn FnOnce() -> Value + Send>;
type Answer = Result<Value, String>;
type Seen = HashMap<PathBuf, SystemTime>;

pub const NO_RUFF: &str = "Salvei sem formatar. Para formatar Python, instale: brew install ruff";

/// Quanto o programa fica ligado sem nenhum arquivo aberto.
const IDLE: Duration = Duration::from_secs(120);

struct Wire {
    jobs: mpsc::Sender<Job>,
    pending: Mutex<HashMap<i64, oneshot::Sender<Answer>>>,
    next: AtomicI64,
}

impl Wire {
    fn send(&self, job: impl FnOnce() -> Value + Send + 'static) {
        self.jobs.send(Box::new(job)).ok();
    }

    fn notify(&self, method: &'static str, params: impl FnOnce() -> Value + Send + 'static) {
        self.send(move || json!({ "jsonrpc": "2.0", "method": method, "params": params() }));
    }
}

/// Se quem pediu desistir (digitou de novo, por exemplo), avisa o programa.
struct Waiting {
    wire: Arc<Wire>,
    id: i64,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let id = self.id;
        if self.wire.pending.lock().unwrap().remove(&id).is_some() {
            self.wire
                .notify("$/cancelRequest", move || json!({ "id": id }));
        }
    }
}

fn request(
    wire: &Arc<Wire>,
    method: &'static str,
    params: Value,
) -> impl Future<Output = Answer> + 'static {
    let id = wire.next.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    wire.pending.lock().unwrap().insert(id, tx);
    wire.send(move || json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
    let waiting = Waiting {
        wire: wire.clone(),
        id,
    };
    async move {
        let _waiting = waiting;
        rx.await.unwrap_or_else(|_| Err("o programa parou".into()))
    }
}

fn write_message(out: &mut impl Write, message: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(message)?;
    write!(out, "Content-Length: {}\r\n\r\n", body.len())?;
    out.write_all(&body)?;
    out.flush()
}

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    let mut size = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            size = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; size?];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

/// Os arquivos do projeto que interessam a este programa.
fn look(kind: Kind, root: &Path) -> Seen {
    let home = std::env::home_dir();
    let (files, _) = files::list(root, home.as_deref(), &AtomicBool::new(false));
    let paths = files.into_iter().map(|f| root.join(f));
    paths
        .filter(|p| kind.reads(p))
        .filter_map(|p| Some((p.clone(), changed_at(&p)?)))
        .collect()
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// Um programa ligado.
pub struct Client {
    pub kind: Kind,
    pub root: PathBuf,
    /// O PATH da pessoa, para achar também o formatador.
    path: String,
    wire: Arc<Wire>,
    child: RefCell<Option<Child>>,
    pub utf16: bool,
    pub completion_triggers: Vec<String>,
    pub signature_triggers: Vec<String>,
    commands: Vec<String>,
    docs: RefCell<HashMap<PathBuf, Weak<Doc>>>,
    /// O que ele está fazendo agora ("indexando 40%").
    working: RefCell<Vec<(String, String)>>,
    /// Os arquivos do projeto e quando mudaram, da última vez que olhamos.
    seen: RefCell<Seen>,
    dead: Cell<bool>,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.wire
            .send(|| json!({ "jsonrpc": "2.0", "id": -1, "method": "shutdown" }));
        self.wire.notify("exit", || Value::Null);
        // se não sair sozinho, é desligado
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                child.kill().ok();
                child.wait().ok();
            });
        }
    }
}

/// Um arquivo aberto, do ponto de vista do programa.
pub struct Doc {
    pub client: Rc<Client>,
    pub path: PathBuf,
    uri: lsp_types::Uri,
    version: Cell<i32>,
    sent: RefCell<Rope>,
    /// Os problemas como vieram, para pedir consertos.
    pub raw: RefCell<Vec<Diagnostic>>,
    editor: WeakEntity<FileEditor>,
}

impl Drop for Doc {
    fn drop(&mut self) {
        let uri = self.uri.clone();
        self.client.wire.notify(
            "textDocument/didClose",
            move || json!({ "textDocument": { "uri": uri } }),
        );
        let mut docs = self.client.docs.borrow_mut();
        // o arquivo pode já ter sido aberto de novo por outro editor
        if docs.get(&self.path).is_some_and(|d| d.strong_count() == 0) {
            docs.remove(&self.path);
        }
    }
}

impl Doc {
    /// Conta ao programa como o texto está agora.
    pub fn sync(&self, text: &Rope) {
        if *self.sent.borrow() == *text {
            return;
        }
        *self.sent.borrow_mut() = text.clone();
        self.version.set(self.version.get() + 1);
        let (uri, version, text) = (self.uri.clone(), self.version.get(), text.clone());
        self.client.wire.notify("textDocument/didChange", move || {
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [{ "text": text.to_string() }],
            })
        });
    }

    pub fn saved(&self) {
        let uri = self.uri.clone();
        self.client.wire.notify(
            "textDocument/didSave",
            move || json!({ "textDocument": { "uri": uri } }),
        );
    }

    /// Pergunta algo sobre este arquivo; `more` são os outros campos do pedido.
    /// O resultado é traduzido fora da tela, porque pode ser enorme.
    pub fn ask<T: serde::de::DeserializeOwned + Send + 'static>(
        &self,
        method: &'static str,
        text: &Rope,
        more: Value,
        cx: &App,
    ) -> gpui::Task<Result<T, String>> {
        self.sync(text);
        let mut params = more;
        params["textDocument"] = json!({ "uri": self.uri });
        let answer = request(&self.client.wire, method, params);
        cx.background_executor().spawn(async move {
            serde_json::from_value(answer.await?).map_err(|e| format!("resposta estranha: {e}"))
        })
    }

    pub fn at(&self, text: &Rope, offset: usize) -> Value {
        json!({ "position": edits::to_server(text, offset, self.client.utf16) })
    }

    /// Mudanças que deixam o texto formatado.
    pub fn format(
        &self,
        text: &Rope,
        tab: usize,
        cx: &App,
    ) -> gpui::Task<Result<Vec<edits::Change>, String>> {
        let old = text.to_string();
        if self.client.kind == Kind::Python {
            let (path, file) = (self.client.path.clone(), self.path.clone());
            return cx.background_executor().spawn(async move {
                let new = ruff(&path, &file, &old)?;
                Ok(edits::difference(&old, &new).into_iter().collect())
            });
        }
        let options = json!({ "options": { "tabSize": tab, "insertSpaces": true } });
        let answer =
            self.ask::<Option<Vec<TextEdit>>>("textDocument/formatting", text, options, cx);
        let utf16 = self.client.utf16;
        cx.background_executor().spawn(async move {
            let edits = answer.await?.unwrap_or_default();
            edits::in_bytes(&old, &edits, utf16).ok_or("mudanças que se atropelam".into())
        })
    }
}

fn ruff(path: &str, file: &Path, text: &str) -> Result<String, String> {
    let program = servers::find("ruff", path).ok_or(NO_RUFF)?;
    let mut child = Command::new(program)
        .args(["format", "--stdin-filename"])
        .arg(file)
        .arg("-")
        .current_dir(file.parent().unwrap_or(Path::new("/")))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().ok_or("sem entrada")?;
    let text = text.to_string();
    let feed = std::thread::spawn(move || input.write_all(text.as_bytes()));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    feed.join().ok();
    if !out.status.success() {
        return Err("há um erro no código".into());
    }
    let text = String::from_utf8(out.stdout).map_err(|e| e.to_string())?;
    // o editor só usa \n; o \r\n do arquivo volta ao salvar
    Ok(text.replace("\r\n", "\n"))
}

impl Client {
    pub fn open(
        self: &Rc<Self>,
        path: &Path,
        language: &'static str,
        text: &Rope,
        editor: WeakEntity<FileEditor>,
    ) -> Option<Rc<Doc>> {
        let doc = Rc::new(Doc {
            client: self.clone(),
            path: path.into(),
            uri: edits::to_uri(path)?,
            version: Cell::new(1),
            sent: RefCell::new(text.clone()),
            raw: RefCell::default(),
            editor,
        });
        let (uri, text) = (doc.uri.clone(), text.clone());
        self.wire.notify("textDocument/didOpen", move || {
            json!({ "textDocument": {
                "uri": uri, "languageId": language, "version": 1, "text": text.to_string(),
            }})
        });
        self.docs
            .borrow_mut()
            .insert(path.into(), Rc::downgrade(&doc));
        Some(doc)
    }

    /// Conta o que mudou no disco por fora (o Claude, o git...). Sem isto ele
    /// responderia com posições antigas, e renomear estragaria arquivos.
    pub async fn refresh(&self, cx: &mut AsyncApp) {
        let (kind, root) = (self.kind, self.root.clone());
        let look = cx
            .background_executor()
            .spawn(async move { look(kind, &root) });
        let now = look.await;
        let old = self.seen.replace(now.clone());
        // 1 = novo, 2 = mudou, 3 = apagado
        let mut changes: Vec<_> = now
            .iter()
            .filter_map(|(p, t)| match old.get(p) {
                None => Some((p, 1)),
                Some(before) if before != t => Some((p, 2)),
                _ => None,
            })
            .collect();
        changes.extend(old.keys().filter(|p| !now.contains_key(*p)).map(|p| (p, 3)));
        let changes: Vec<_> = changes
            .into_iter()
            .filter_map(|(p, kind)| Some(json!({ "uri": edits::to_uri(p)?, "type": kind })))
            .collect();
        if !changes.is_empty() {
            self.wire.notify(
                "workspace/didChangeWatchedFiles",
                move || json!({ "changes": changes }),
            );
        }
    }

    pub fn doc(&self, path: &Path) -> Option<Rc<Doc>> {
        self.docs.borrow().get(path)?.upgrade()
    }

    pub fn dead(&self) -> bool {
        self.dead.get()
    }

    pub fn status(&self) -> Option<String> {
        let working = self.working.borrow();
        let (_, text) = working.last()?;
        Some(text.clone())
    }

    /// O programa sabe fazer isto? (alguns comandos são só do VS Code)
    pub fn knows(&self, command: &str) -> bool {
        self.commands.iter().any(|c| c == command)
    }

    pub fn execute(&self, command: lsp_types::Command) -> impl Future<Output = Answer> + 'static {
        request(
            &self.wire,
            "workspace/executeCommand",
            json!({ "command": command.command, "arguments": command.arguments }),
        )
    }

    fn editors(&self) -> Vec<WeakEntity<FileEditor>> {
        let docs = self.docs.borrow();
        let docs = docs.values().filter_map(Weak::upgrade);
        docs.map(|d| d.editor.clone()).collect()
    }

    fn handle(&self, message: Value, cx: &mut AsyncApp) {
        let params = &message["params"];
        match (message["method"].as_str(), message.get("id")) {
            (Some("textDocument/publishDiagnostics"), _) => {
                let Ok(p) =
                    serde_json::from_value::<lsp_types::PublishDiagnosticsParams>(params.clone())
                else {
                    return;
                };
                let Some(doc) = edits::to_path(&p.uri).and_then(|p| self.doc(&p)) else {
                    return;
                };
                // é de antes da última letra: já vem outro
                if p.version.is_some_and(|v| v != doc.version.get()) {
                    return;
                }
                let list = p.diagnostics;
                *doc.raw.borrow_mut() = list.clone();
                let text = doc.sent.borrow().clone();
                let utf16 = self.utf16;
                doc.editor
                    .update(cx, |e, cx| e.set_problems(list, &text, utf16, cx))
                    .ok();
            }
            (Some("$/progress"), _) => {
                self.progress(params);
                for e in self.editors() {
                    e.update(cx, |_, cx| cx.emit(crate::editor::Changed)).ok();
                }
            }
            (Some(method), Some(id)) => {
                let result = match method {
                    // uma resposta vazia para cada pergunta: usa o padrão
                    "workspace/configuration" => {
                        let n = params["items"].as_array().map_or(0, Vec::len);
                        Some(json!(vec![Value::Null; n]))
                    }
                    "workspace/applyEdit" => {
                        let edit = serde_json::from_value(params["edit"].clone());
                        let done = edit
                            .map_err(|e| e.to_string())
                            .and_then(|e: WorkspaceEdit| apply_all(self, e, None, None, cx));
                        Some(json!({ "applied": done.is_ok() }))
                    }
                    "client/registerCapability"
                    | "client/unregisterCapability"
                    | "window/workDoneProgress/create"
                    | "window/showMessageRequest" => Some(Value::Null),
                    _ => None,
                };
                let id = id.clone();
                self.wire.send(move || match result {
                    Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                    None => json!({
                        "jsonrpc": "2.0", "id": id,
                        "error": { "code": -32601, "message": "não sei fazer isto" },
                    }),
                });
            }
            _ => {}
        }
    }

    fn progress(&self, params: &Value) {
        let token = params["token"].to_string();
        let value = &params["value"];
        let mut working = self.working.borrow_mut();
        let old = working.iter().position(|(t, _)| *t == token);
        if value["kind"] == "end" {
            if let Some(i) = old {
                working.remove(i);
            }
            return;
        }
        let mut text = String::from("analisando");
        if let Some(p) = value["percentage"].as_u64() {
            text.push_str(&format!(" {p}%"));
        }
        match old {
            Some(i) => working[i].1 = text,
            None => working.push((token, text)),
        }
    }
}

/// Aplica mudanças em vários arquivos, menos em `skip` (que o editor aplica).
/// Os abertos mudam na tela, sem salvar; os outros, no disco. Tudo é calculado
/// antes de escrever o primeiro, e se um falhar os já escritos voltam ao que
/// eram. Ao renomear, `old_name` precisa estar mesmo em cada lugar que vai mudar.
/// Devolve quantos arquivos mudaram.
pub fn apply_all(
    client: &Client,
    edit: WorkspaceEdit,
    skip: Option<&Path>,
    old_name: Option<&str>,
    cx: &mut AsyncApp,
) -> Result<usize, String> {
    let mut on_screen = Vec::new();
    let mut on_disk = Vec::new();
    for (path, list) in edits::by_file(edit)? {
        if skip == Some(path.as_path()) {
            continue;
        }
        let name = path.display();
        if servers::is_library(&path) {
            return Err(format!("mudaria uma biblioteca: {name}"));
        }
        let clash = || format!("as mudanças em {name} se atropelam");
        match client.doc(&path) {
            Some(doc) => {
                let text = doc.sent.borrow().to_string();
                let list = edits::in_bytes(&text, &list, client.utf16).ok_or_else(clash)?;
                on_screen.push((doc, text, list));
            }
            None => {
                let moved = || format!("{name} mudou agora há pouco; tente de novo");
                if changed_at(&path) != client.seen.borrow().get(&path).copied() {
                    return Err(moved());
                }
                let text =
                    std::fs::read_to_string(&path).map_err(|e| format!("não li {name}: {e}"))?;
                let list = edits::in_bytes(&text, &list, client.utf16).ok_or_else(clash)?;
                if let Some(old) = old_name
                    && !list.iter().all(|(r, _)| edits::is_about(&text, r, old))
                {
                    return Err(moved());
                }
                let new = edits::apply(&text, &list);
                on_disk.push((path, text, new));
            }
        }
    }
    let total = on_screen.len() + on_disk.len();
    // o texto não pode ter mudado desde a pergunta
    for (doc, text, _) in &on_screen {
        let same = doc.editor.update(cx, |e, cx| e.text(cx) == *text);
        if !matches!(same, Ok(true)) {
            return Err(format!("{} mudou no meio do caminho", doc.path.display()));
        }
    }
    write_all(&on_disk)?;
    for (doc, _, list) in on_screen {
        doc.editor.update(cx, |e, cx| e.change(list, cx)).ok();
    }
    Ok(total)
}

/// Escreve todos (caminho, texto de antes, texto novo) ou nenhum.
fn write_all(files: &[(PathBuf, String, String)]) -> Result<(), String> {
    for (i, (path, _, new)) in files.iter().enumerate() {
        if let Err(e) = std::fs::write(path, new) {
            for (path, old, _) in &files[..=i] {
                // o que falhou pode nem ter sido tocado (só leitura)
                if std::fs::read_to_string(path).ok().as_ref() != Some(old) {
                    std::fs::write(path, old).ok();
                }
            }
            return Err(format!("não salvei {}: {e}", path.display()));
        }
    }
    Ok(())
}

fn capabilities() -> Value {
    json!({
        "general": { "positionEncodings": ["utf-32", "utf-16"] },
        "window": { "workDoneProgress": true },
        "workspace": {
            "applyEdit": true,
            "didChangeWatchedFiles": { "dynamicRegistration": false },
            "configuration": true,
            "workspaceEdit": { "documentChanges": true },
        },
        "textDocument": {
            "synchronization": { "didSave": true },
            "publishDiagnostics": { "versionSupport": true },
            "completion": {
                "contextSupport": true,
                "completionItem": {
                    "snippetSupport": true,
                    "documentationFormat": ["markdown", "plaintext"],
                    "deprecatedSupport": true,
                },
            },
            "hover": { "contentFormat": ["markdown", "plaintext"] },
            "signatureHelp": {
                "signatureInformation": {
                    "documentationFormat": ["markdown", "plaintext"],
                    "parameterInformation": { "labelOffsetSupport": true },
                    "activeParameterSupport": true,
                },
            },
            "definition": { "linkSupport": true },
            "references": {},
            "documentHighlight": {},
            "formatting": {},
            "rename": { "prepareSupport": true },
            "codeAction": {
                "codeActionLiteralSupport": {
                    "codeActionKind": { "valueSet": ["", "quickfix", "refactor", "source"] },
                },
            },
        },
    })
}

/// Liga o programa e espera ele se apresentar.
async fn start(
    kind: Kind,
    root: PathBuf,
    file: PathBuf,
    cx: &mut AsyncApp,
) -> Result<Rc<Client>, String> {
    let path = cx
        .background_executor()
        .spawn(async { servers::user_path() });
    let path = path.await;
    let name = kind.program();
    let program = servers::find(name, &path).ok_or_else(|| {
        format!(
            "Para sugestões e erros nesta linguagem, instale: {}",
            kind.how_to_install()
        )
    })?;
    let mut child = Command::new(program)
        .args(kind.args())
        .current_dir(&root)
        .env("PATH", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Não consegui ligar o {name}: {e}"))?;
    let mut input = child.stdin.take().ok_or("sem entrada")?;
    let output = child.stdout.take().ok_or("sem saída")?;

    let (jobs, queue) = mpsc::channel::<Job>();
    let wire = Arc::new(Wire {
        jobs,
        pending: Mutex::default(),
        next: AtomicI64::new(1),
    });
    std::thread::spawn(move || {
        for job in queue {
            if write_message(&mut input, &job()).is_err() {
                break;
            }
        }
    });
    let (tx, mut inbox) = events::unbounded();
    let weak = Arc::downgrade(&wire);
    std::thread::spawn(move || {
        let mut output = BufReader::new(output);
        while let Some(mut message) = read_message(&mut output) {
            if message.get("method").is_some() {
                if tx.unbounded_send(message).is_err() {
                    break;
                }
                continue;
            }
            let waiting = message["id"].as_i64().and_then(|id| {
                let wire = weak.upgrade()?;
                let mut pending = wire.pending.lock().unwrap();
                pending.remove(&id)
            });
            if let Some(waiting) = waiting {
                let answer = match message.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or("erro").to_string()),
                    None => Ok(message["result"].take()),
                };
                waiting.send(answer).ok();
            }
        }
        // parou: ninguém fica esperando para sempre
        if let Some(wire) = weak.upgrade() {
            wire.pending.lock().unwrap().clear();
        }
    });

    let uri = edits::to_uri(&root).ok_or("pasta com nome inválido")?;
    let hello = request(
        &wire,
        "initialize",
        json!({
            "processId": std::process::id(),
            "clientInfo": { "name": "latty" },
            "rootUri": uri,
            "workspaceFolders": [{ "uri": uri, "name": "projeto" }],
            "capabilities": capabilities(),
            "initializationOptions": kind.options(&file, &root),
        }),
    );
    let hello = match hello.await {
        Ok(hello) => hello,
        Err(e) => {
            child.kill().ok();
            child.wait().ok();
            return Err(format!("O {name} não ligou: {e}"));
        }
    };
    wire.notify("initialized", || json!({}));
    let (at, seen) = (root.clone(), cx.background_executor());
    let seen = seen.spawn(async move { look(kind, &at) }).await;
    let has = &hello["capabilities"];
    let words = |v: &Value| -> Vec<String> {
        let list = v.as_array().into_iter().flatten();
        list.filter_map(|s| Some(s.as_str()?.to_string())).collect()
    };
    let client = Rc::new(Client {
        kind,
        root,
        path,
        wire,
        child: RefCell::new(Some(child)),
        utf16: has["positionEncoding"] != "utf-32",
        completion_triggers: words(&has["completionProvider"]["triggerCharacters"]),
        signature_triggers: [
            words(&has["signatureHelpProvider"]["triggerCharacters"]),
            words(&has["signatureHelpProvider"]["retriggerCharacters"]),
        ]
        .concat(),
        commands: words(&has["executeCommandProvider"]["commands"]),
        docs: RefCell::default(),
        working: RefCell::default(),
        seen: RefCell::new(seen),
        dead: Cell::new(false),
    });
    let weak = Rc::downgrade(&client);
    cx.spawn(async move |cx| {
        while let Some(message) = inbox.next().await {
            let Some(client) = weak.upgrade() else {
                return;
            };
            client.handle(message, cx);
        }
        if let Some(client) = weak.upgrade() {
            client.dead.set(true);
            client.working.borrow_mut().clear();
            for e in client.editors() {
                e.update(cx, |e, cx| e.server_stopped(name, cx)).ok();
            }
        }
    })
    .detach();
    Ok(client)
}

type Starting = Shared<LocalBoxFuture<'static, Result<Rc<Client>, String>>>;

#[derive(Default)]
struct Running {
    enabled: bool,
    clients: HashMap<(Kind, PathBuf), Starting>,
    /// Já avisou que falta instalar?
    warned: Vec<Kind>,
}

impl Global for Running {}

/// Só o app de verdade (e os testes que pedem) liga programas.
pub fn enable(cx: &mut App) {
    cx.default_global::<Running>().enabled = true;
}

/// O programa que cuida deste arquivo, ligando se for preciso.
pub fn client_for(path: &Path, language: &str, cx: &mut App) -> Option<Starting> {
    let kind = Kind::of(language)?;
    if !cx.default_global::<Running>().enabled || !latty_base::config::get().inteligencia {
        return None;
    }
    let running = cx.global_mut::<Running>();
    // um que parou é ligado de novo no próximo arquivo
    running
        .clients
        .retain(|_, c| !matches!(c.peek(), Some(Err(_))) && !c.peek().is_some_and(is_dead));
    if servers::is_library(path) {
        // vindo do projeto: quem já está ligado conhece as bibliotecas dele
        let mut same = running.clients.iter().filter(|((k, _), _)| *k == kind);
        return same.next().map(|(_, c)| c.clone());
    }
    let key = (kind, kind.root(path));
    if let Some(client) = running.clients.get(&key) {
        return Some(client.clone());
    }
    let (root, file) = (key.1.clone(), path.to_path_buf());
    let task = cx.spawn(async move |cx| start(kind, root, file, cx).await);
    let client: Starting = task.boxed_local().shared();
    let running = cx.global_mut::<Running>();
    running.clients.insert(key.clone(), client.clone());
    let started = client.clone();
    cx.spawn(async move |cx| {
        // mesmo se o arquivo fechar antes de ele ligar, a contagem começa
        drop(started.await);
        let mut idle = Duration::ZERO;
        loop {
            let tick = Duration::from_secs(20);
            cx.background_executor().timer(tick).await;
            let stop = cx.update(|cx| {
                let running = cx.global_mut::<Running>();
                let Some(client) = running.clients.get(&key) else {
                    return true;
                };
                let Some(Ok(c)) = client.peek() else {
                    return false;
                };
                idle = if c.docs.borrow().is_empty() {
                    idle + tick
                } else {
                    Duration::ZERO
                };
                if idle >= IDLE {
                    running.clients.remove(&key);
                }
                idle >= IDLE
            });
            if stop {
                return;
            }
        }
    })
    .detach();
    Some(client)
}

fn is_dead(client: &Result<Rc<Client>, String>) -> bool {
    client.as_ref().is_ok_and(|c| c.dead())
}

/// Avisar que falta instalar, uma vez só por linguagem.
pub fn warn_once(language: &str, cx: &mut App) -> bool {
    let warned = &mut cx.default_global::<Running>().warned;
    let Some(kind) = Kind::of(language).filter(|k| !warned.contains(k)) else {
        return false;
    };
    warned.push(kind);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escreve_todos_ou_nenhum() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, "1").unwrap();
        std::fs::write(&b, "2").unwrap();
        let mut only_read = b.metadata().unwrap().permissions();
        only_read.set_readonly(true);
        std::fs::set_permissions(&b, only_read).unwrap();
        let files = [(&a, "1"), (&b, "2")].map(|(p, t)| (p.clone(), t.into(), "novo".into()));
        assert!(write_all(&files).is_err());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "1");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "2");
        write_all(&files[..1]).unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "novo");
    }

    #[test]
    fn mensagens() {
        let mut buffer = Vec::new();
        for text in ["olá 😀", "dois"] {
            write_message(&mut buffer, &json!({ "a": text })).unwrap();
        }
        let mut input = buffer.as_slice();
        assert_eq!(read_message(&mut input).unwrap()["a"], "olá 😀");
        assert_eq!(read_message(&mut input).unwrap()["a"], "dois");
        assert_eq!(read_message(&mut input), None);
        let mut other = "Content-Type: x\r\ncontent-length: 2\r\n\r\n{}".as_bytes();
        assert_eq!(read_message(&mut other), Some(json!({})));
        assert_eq!(
            read_message(&mut "Content-Length: 9\r\n\r\n{}".as_bytes()),
            None
        );
    }
}
