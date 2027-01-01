//! Tile de editor: um arquivo, usando o editor de código do gpui-component.

use std::{
    io,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton,
    MouseDownEvent, Task, Window, anchored, div, prelude::*, px,
};
use gpui_component::{
    RopeExt,
    input::{
        Editor, EditorState, GutterDecoration, GutterDecorationCollection, InputEvent, Position,
        Rope, TabSize,
    },
};
use latty_base::{config, links, theme};
use lsp_types::DiagnosticSeverity as Severity;

use crate::{
    assist::{self, Assist},
    before::Before,
    changes::{self, Base},
    edits, hop, lsp,
    reading::{self, Reading, Target},
    servers,
};

/// Avisa que o título mudou (salvou, editou ou o arquivo mudou no disco).
pub struct Changed;

/// Ir para um lugar, talvez em outro arquivo. Contam a partir de 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    pub path: PathBuf,
    pub line: u32,
    pub column: u32,
}

/// Onde um nome é usado: o lugar e a linha.
pub struct Found(pub Vec<(Jump, String)>);

/// Um link do modo leitura para outro arquivo.
pub struct Follow(pub PathBuf);

/// Algo para contar à pessoa.
pub struct Say(pub String);

/// Um erro ou aviso no código.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: u32,
    pub column: u32,
    pub error: bool,
    pub message: String,
}

const NO_BASE: &str = "Sem marcas aqui: o arquivo não está em nenhum commit, ou é grande demais.";

/// Acima disto, só edita: analisar deixaria tudo lento.
const MAX_ANALYSIS: usize = 2 * 1024 * 1024;

const MAX_SIZE: u64 = 20 * 1024 * 1024;

pub struct FileEditor {
    path: PathBuf,
    state: Entity<EditorState>,
    /// Texto que está no disco, até onde sabemos (com quebras de linha \n).
    saved: String,
    crlf: bool,
    dirty: bool,
    /// O botão do mouse desceu aqui e ainda não subiu.
    selecting: bool,
    /// O arquivo mudou no disco enquanto havia edição não salva.
    conflict: bool,
    mtime: Option<SystemTime>,
    tab: usize,
    /// Quem entende a linguagem, se houver.
    doc: Option<Rc<lsp::Doc>>,
    problems: Vec<Problem>,
    connecting: Task<()>,
    syncing: Task<()>,
    /// Como o arquivo está no último commit, e as marcas do que mudou desde então.
    base: Base,
    changes: GutterDecorationCollection,
    /// A mudança aberta para ver como era antes.
    before: Option<Before>,
    /// No modo leitura: o texto formatado, no lugar do editor.
    reading: Option<Reading>,
    /// Tema com que as marcas foram pintadas.
    changes_theme: &'static str,
    basing: Task<()>,
    comparing: Task<()>,
    /// Pulando para um ponto da tela: o que já foi digitado.
    hop: Option<String>,
    /// A pessoa está escrevendo. Só informa: nenhuma tecla muda por causa disto.
    writing: bool,
}

impl EventEmitter<Changed> for FileEditor {}
impl EventEmitter<Jump> for FileEditor {}
impl EventEmitter<Found> for FileEditor {}
impl EventEmitter<Say> for FileEditor {}
impl EventEmitter<Follow> for FileEditor {}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Lê um arquivo de texto. Devolve o texto com \n e se o original usava \r\n.
/// Recusa o que não conseguiríamos salvar de volta igual.
fn read(path: &Path) -> io::Result<(String, bool)> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(invalid("não é um arquivo comum"));
    }
    if meta.len() > MAX_SIZE {
        return Err(invalid("arquivo grande demais (mais de 20 MB)"));
    }
    let text = String::from_utf8(std::fs::read(path)?)
        .ok()
        .filter(|t| !t.contains('\0'))
        .ok_or_else(|| invalid("não é um arquivo de texto UTF-8"))?;
    let crlf = text.contains("\r\n");
    let unix = text.replace("\r\n", "\n");
    if unix.contains('\r') || (crlf && unix.replace('\n', "\r\n") != text) {
        return Err(invalid("mistura tipos de quebra de linha"));
    }
    Ok((unix, crlf))
}

/// O link mais perto de um ponto da tela, num editor.
fn link_near(
    state: &EditorState,
    p: gpui::Point<gpui::Pixels>,
    window: &Window,
) -> Option<links::Spot> {
    let (at, _) = state.index_for_mouse_position(p);
    let text = state.text();
    let row = text.offset_to_position(at).line as usize;
    let start = text.line_start_offset(row);
    let (range, url) = links::near(&text.slice_line(row).to_string(), at - start)?;
    let letter = gpui::size(
        links::letter_width(theme::font_size(), window),
        state.line_height()?,
    );
    Some(links::Spot::new(url, letter, |i| {
        let at = start + range.start + i;
        Some(state.range_to_bounds(&(at..at))?.origin)
    }))
}

/// Camada que abre os links de um editor. Vem logo depois dele, no mesmo lugar.
pub(crate) fn link_layer(state: &Entity<EditorState>) -> impl IntoElement + use<> {
    let state = state.clone();
    links::layer(move |p, window, cx| link_near(state.read(cx), p, window))
}

pub(crate) fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn language(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ext {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "json" | "jsonc" => "json",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "lua" => "lua",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "hpp" | "cxx" => "cpp",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "sh" | "bash" | "zsh" => "bash",
        _ if name.starts_with(".zsh") || name.starts_with(".bash") || name == ".profile" => "bash",
        _ if name == "cargo.lock" => "toml",
        _ => "text",
    }
}

/// Como um arquivo novo começa. Só o `main.rs` não é vazio.
pub(crate) fn starter(path: &Path) -> &'static str {
    match path.file_name().and_then(|n| n.to_str()) {
        Some("main.rs") => "fn main() {\n    \n}\n",
        _ => "",
    }
}

/// Recuo que o arquivo já usa; sem pistas, 2 espaços.
fn indentation(text: &str) -> TabSize {
    let lines = || text.lines().take(1000).filter(|l| !l.trim().is_empty());
    let hard_tabs = lines().any(|l| l.starts_with('\t'));
    let spaces = |l: &str| l.len() - l.trim_start_matches(' ').len();
    // 1 espaço costuma ser só o alinhamento de um comentário
    let size = lines().map(spaces).filter(|n| *n > 1).min();
    TabSize {
        tab_size: if hard_tabs {
            4
        } else {
            size.unwrap_or(2).min(8)
        },
        hard_tabs,
    }
}

impl FileEditor {
    pub fn open(path: PathBuf, window: &mut Window, cx: &mut App) -> io::Result<Entity<Self>> {
        // caminho que ainda não existe: começa vazio e nasce ao salvar
        let (saved, crlf) = match read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (String::new(), false),
            r => r?,
        };
        // novo, ou criado vazio (com o `touch`): já vem começado, mas só grava se salvar
        let text = match saved.as_str() {
            "" => starter(&path).to_string(),
            _ => saved.clone(),
        };
        let begun = !text.is_empty() && text == starter(&path);
        let tab = indentation(&text);
        let library = servers::is_library(&path);
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language(&path))
                .line_number(true)
                .searchable(true)
                .soft_wrap(false)
                .tab_size(tab)
                .cursor_surrounding_lines(Some(6))
                .default_value(text.clone())
        });
        if library {
            state.update(cx, |s, cx| s.set_readonly(true, cx));
        }
        if begun {
            // dentro do `main`, pronto para escrever
            state.update(cx, |s, cx| {
                s.set_cursor_position(Position::new(1, 4), window, cx)
            });
        }
        // criada já, mesmo sem marcas: o espaço delas fica guardado e o texto não pula depois
        let changes = state.update(cx, |s, cx| {
            s.set_gutter_decorations_width(px(4.0), cx);
            s.create_gutter_decorations_collection(Vec::new(), cx)
        });
        Ok(cx.new(|cx| {
            cx.subscribe(&state, |this: &mut Self, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    this.hop = None;
                    this.update_dirty(cx);
                    this.sync_soon(cx);
                    this.close_before(cx);
                    this.compare_soon(cx);
                    this.refresh_reading(cx);
                }
            })
            .detach();
            // o Claude Code edita arquivos por fora: fica de olho no disco
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(700))
                        .await;
                    if this
                        .update_in(cx, |this, window, cx| {
                            this.check_disk(window, cx);
                            if this.base.stale() {
                                this.read_base(cx);
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            let mut this = Self {
                mtime: mtime(&path),
                path,
                state,
                dirty: text != saved,
                saved,
                crlf,
                selecting: false,
                conflict: false,
                tab: tab.tab_size,
                doc: None,
                problems: Vec::new(),
                connecting: Task::ready(()),
                syncing: Task::ready(()),
                base: Base::default(),
                changes,
                before: None,
                reading: None,
                changes_theme: theme::palette().id,
                basing: Task::ready(()),
                comparing: Task::ready(()),
                hop: None,
                writing: false,
            };
            this.connect(cx);
            this.read_base(cx);
            this
        }))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn writing(&self) -> bool {
        self.writing
    }

    /// Marca se a pessoa está escrevendo. Devolve se mudou.
    pub fn set_writing(&mut self, on: bool) -> bool {
        // código de biblioteca é só para leitura
        let on = on && !servers::is_library(&self.path);
        std::mem::replace(&mut self.writing, on) != on
    }

    pub fn conflict(&self) -> bool {
        self.conflict
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    /// O arquivo foi renomeado pelo explorador.
    pub fn set_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.mtime = mtime(&path);
        self.path = path;
        self.connect(cx);
        self.read_base(cx);
        cx.emit(Changed);
    }

    /// Procura quem entende esta linguagem e liga o editor a ele.
    pub fn connect(&mut self, cx: &mut Context<Self>) {
        self.disconnect(cx);
        let language = language(&self.path);
        if self.state.read(cx).text().len() > MAX_ANALYSIS {
            return;
        }
        let Some(client) = lsp::client_for(&self.path, language, cx) else {
            return;
        };
        self.connecting = cx.spawn(async move |this, cx| {
            let client = client.await;
            this.update(cx, |this, cx| match client {
                Ok(client) => {
                    let text = this.state.read(cx).text().clone();
                    let weak = cx.weak_entity();
                    let Some(doc) = client.open(&this.path, language, &text, weak.clone()) else {
                        return;
                    };
                    this.doc = Some(doc.clone());
                    this.plug(doc, cx);
                    cx.emit(Changed);
                }
                Err(e) => {
                    if lsp::warn_once(language, cx) {
                        cx.emit(Say(e));
                    }
                }
            })
            .ok();
        });
    }

    fn plug(&mut self, doc: Rc<lsp::Doc>, cx: &mut Context<Self>) {
        let editor = cx.weak_entity();
        let assist = Rc::new(Assist::new(doc, editor.clone()));
        self.state.update(cx, |s, _| {
            let l = s.lsp_mut();
            l.completion_provider = Some(assist.clone());
            l.hover_provider = Some(assist.clone());
            l.signature_help_provider = Some(assist.clone());
            l.document_highlight_provider = Some(assist.clone());
            l.definition_provider = Some(assist.clone());
            l.rename_provider = Some(assist.clone());
            l.code_action_providers = vec![assist];
            l.completion_menu.max_width = px(560.0);
            l.set_completion_highlighter(Assist::painter());
            // sempre pela janela: ela sabe abrir outros arquivos e voltar
            l.show_document = Some(Rc::new(move |to, _, cx| {
                let Some(path) = edits::to_path(&to.uri) else {
                    return false;
                };
                let at = to.selection.unwrap_or_default().start;
                let jump = Jump {
                    path,
                    line: at.line,
                    column: at.character,
                };
                editor.update(cx, |_, cx| cx.emit(jump)).is_ok()
            }));
        });
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.connecting = Task::ready(());
        self.syncing = Task::ready(());
        self.doc = None;
        self.problems.clear();
        self.state.update(cx, |s, cx| {
            let l = s.lsp_mut();
            l.completion_provider = None;
            l.hover_provider = None;
            l.signature_help_provider = None;
            l.document_highlight_provider = None;
            l.definition_provider = None;
            l.rename_provider = None;
            l.code_action_providers.clear();
            l.show_document = None;
            if let Some(d) = s.diagnostics_mut() {
                d.clear();
            }
            cx.notify();
        });
    }

    pub fn server_stopped(&mut self, name: &str, cx: &mut Context<Self>) {
        self.disconnect(cx);
        cx.emit(Say(format!(
            "O {name} parou. Feche e abra o arquivo para ligar de novo."
        )));
        cx.emit(Changed);
    }

    /// Conta as mudanças quando a pessoa para de digitar um instante.
    fn sync_soon(&mut self, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }
        self.syncing = cx.spawn(async move |this, cx| {
            let pause = Duration::from_millis(200);
            cx.background_executor().timer(pause).await;
            this.update(cx, |this, cx| {
                if let Some(doc) = &this.doc {
                    doc.sync(this.state.read(cx).text());
                }
            })
            .ok();
        });
    }

    /// Lê de novo como o arquivo está no último commit.
    fn read_base(&mut self, cx: &mut Context<Self>) {
        if servers::is_library(&self.path) || self.state.read(cx).text().len() > MAX_ANALYSIS {
            return;
        }
        let path = self.path.clone();
        let read = cx.background_spawn(async move { Base::read(&path) });
        self.basing = cx.spawn(async move |this, cx| {
            let base = read.await;
            this.update(cx, |this, cx| {
                this.base = base;
                this.compare(Duration::ZERO, cx);
            })
            .ok();
        });
    }

    /// Enquanto isso, o editor mantém as marcas nas linhas certas.
    fn compare_soon(&mut self, cx: &mut Context<Self>) {
        if self.base.text.is_some() {
            self.compare(Duration::from_millis(150), cx);
        }
    }

    fn compare(&mut self, pause: Duration, cx: &mut Context<Self>) {
        // o texto ou o commit mudou: o trecho aberto pode não valer mais
        self.close_before(cx);
        self.changes_theme = theme::palette().id;
        let old = self.base.text.clone();
        let Some(old) = old.filter(|_| self.state.read(cx).text().len() <= MAX_ANALYSIS) else {
            self.comparing = Task::ready(());
            return self.changes.clear(cx);
        };
        self.comparing = cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let Ok(text) = this.read_with(cx, |this, cx| this.state.read(cx).text().clone()) else {
                return;
            };
            let marks = cx
                .background_spawn(async move { changes::compare(&old, &text.to_string()) })
                .await;
            // se a pessoa digitou no meio, esta tarefa já foi trocada por outra
            this.update(cx, |this, cx| {
                let paint = |(range, kind): (_, changes::Kind)| {
                    GutterDecoration::new(range).with_color(theme::c(kind.color()))
                };
                this.changes.set(marks.into_iter().map(paint).collect(), cx);
            })
            .ok();
        });
    }

    /// Os trechos marcados como mudados, em bytes. Vazio = linhas apagadas ali.
    pub fn changes(&self, cx: &App) -> Vec<std::ops::Range<usize>> {
        self.changes.get_ranges(cx)
    }

    pub fn set_problems(
        &mut self,
        list: Vec<lsp_types::Diagnostic>,
        text: &Rope,
        utf16: bool,
        cx: &mut Context<Self>,
    ) {
        let list: Vec<_> = list
            .into_iter()
            .map(|mut d| {
                d.range = edits::range_from_server(text, d.range, utf16);
                d
            })
            .collect();
        self.problems = list
            .iter()
            // dicas de estilo aparecem no texto, mas não contam como problema
            .filter(|d| matches!(d.severity, Some(Severity::ERROR | Severity::WARNING) | None))
            .map(|d| Problem {
                line: d.range.start.line,
                column: d.range.start.character,
                error: d.severity != Some(Severity::WARNING),
                message: d.message.clone(),
            })
            .collect();
        self.problems.sort_by_key(|p| (p.line, p.column));
        self.state.update(cx, |s, cx| {
            let now = s.text().clone();
            if let Some(set) = s.diagnostics_mut() {
                set.reset(&now);
                set.extend(list);
            }
            cx.notify();
        });
        cx.emit(Changed);
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// O problema da linha em que o cursor está; erros primeiro.
    pub fn problem_here(&self, cx: &App) -> Option<&Problem> {
        let line = self.state.read(cx).cursor_position().line;
        let here = || self.problems.iter().filter(|p| p.line == line);
        here().find(|p| p.error).or_else(|| here().next())
    }

    /// Vai para o próximo problema (ou o anterior), dando a volta no fim.
    pub fn next_problem(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.state.read(cx).cursor_position();
        let at = (at.line, at.character);
        let place = |p: &&Problem| (p.line, p.column);
        let all = &self.problems;
        let next = if back {
            let before = all.iter().rev().find(|p| place(p) < at);
            before.or(all.last())
        } else {
            all.iter().find(|p| place(p) > at).or(all.first())
        };
        match next.cloned() {
            Some(p) => self.go_to_column(p.line, p.column, window, cx),
            None => cx.emit(Say("Nenhum erro neste arquivo.".into())),
        }
    }

    /// Vai para a próxima mudança desde o último commit (ou a anterior), dando a volta no fim.
    pub fn next_change(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.base.text.is_none() {
            return cx.emit(Say(NO_BASE.into()));
        }
        let text = self.state.read(cx).text();
        let lines = changes::places(self.changes(cx))
            .into_iter()
            .map(|at| text.offset_to_position(at).line);
        let lines: Vec<_> = lines.collect();
        let here = self.state.read(cx).cursor_position().line;
        let next = if back {
            lines.iter().rev().find(|l| **l < here).or(lines.last())
        } else {
            lines.iter().find(|l| **l > here).or(lines.first())
        };
        match next {
            Some(line) => {
                self.go_to_column(*line, 0, window, cx);
                if self.before.is_some() {
                    self.show_before(window, cx);
                }
            }
            None => cx.emit(Say("Nada mudou aqui desde o último commit.".into())),
        }
    }

    /// Abre como era antes a mudança na linha do cursor. Longe de uma, vai até a próxima.
    fn show_before(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old) = &self.base.text else {
            return cx.emit(Say(NO_BASE.into()));
        };
        let s = self.state.read(cx);
        let (text, here) = (s.text().clone(), s.cursor_position().line);
        if text.len() > MAX_ANALYSIS {
            return cx.emit(Say(NO_BASE.into()));
        }
        let all = changes::hunks(old, &text.to_string());
        // primeira linha e a seguinte à última; iguais se só apagou
        let lines = |h: &changes::Hunk| {
            let first = text.offset_to_position(h.new.start).line;
            let inside = text.slice(h.new.clone()).to_string().lines().count() as u32;
            (first, first + inside)
        };
        let find = |ok: &dyn Fn(u32, u32) -> bool| {
            all.iter().find(|h| {
                let (first, end) = lines(h);
                ok(first, end)
            })
        };
        let found = find(&|first, end| first <= here && here < end.max(first + 1))
            // o risquinho vermelho fica entre duas linhas: vale na de cima também
            .or_else(|| find(&|first, end| first == end && first == here + 1))
            .or_else(|| find(&|first, _| first > here))
            .or(all.first());
        let Some(hunk) = found.cloned() else {
            return cx.emit(Say("Nada mudou aqui desde o último commit.".into()));
        };
        let (first, end) = lines(&hunk);
        if here < first || here >= end.max(first + 1) {
            self.go_to_column(first, 0, window, cx);
        }
        let before = Before::new(hunk, &text, self.tab);
        self.state.update(cx, |s, cx| {
            s.set_spacer_provider(Some(Rc::new(before.clone())), cx)
        });
        self.before = Some(before);
        cx.notify();
    }

    /// Abre ou fecha.
    pub fn toggle_before(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.close_before(cx) {
            self.show_before(window, cx);
        }
    }

    pub fn seeing_before(&self) -> bool {
        self.before.is_some()
    }

    /// `true` se estava aberto.
    pub fn close_before(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.before.take().is_some();
        if open {
            self.state
                .update(cx, |s, cx| s.set_spacer_provider(None, cx));
            cx.notify();
        }
        open
    }

    /// Volta só o trecho aberto a como era no último commit. Não salva.
    pub fn undo_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hunk) = self.before.as_ref().map(|b| b.hunk.clone()) else {
            return;
        };
        self.close_before(cx);
        let at = hunk.new.start;
        self.state.update(cx, |s, cx| {
            s.replace_ranges([(hunk.new, hunk.old)], window, cx);
            s.set_selected_range(at..at, cx);
        });
        let key = if cfg!(target_os = "macos") {
            "Cmd+Z"
        } else {
            "Ctrl+Z"
        };
        cx.emit(Say(format!("Voltou como era. {key} se arrepende.")));
    }

    /// Procura onde o nome embaixo do cursor é usado.
    pub fn find_references(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else {
            return cx.emit(Say("Isto não funciona neste tipo de arquivo.".into()));
        };
        let s = self.state.read(cx);
        let (text, offset) = (s.text().clone(), s.cursor());
        let found = assist::references(&doc, &text, offset, cx);
        cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |_, cx| match found {
                Ok(list) if !list.is_empty() => cx.emit(Found(list)),
                Ok(_) => cx.emit(Say("Não achei usos disto.".into())),
                Err(e) => cx.emit(Say(format!("Não consegui procurar: {e}"))),
            })
            .ok();
        })
        .detach();
    }

    /// O que o programa da linguagem está fazendo, ou quantos erros achou.
    pub fn health(&self) -> Option<(String, bool)> {
        let doc = self.doc.as_ref()?;
        if let Some(status) = doc.client.status() {
            return Some((status, false));
        }
        let errors = self.problems.iter().filter(|p| p.error).count();
        let warnings = self.problems.len() - errors;
        let count = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
        };
        let parts: Vec<_> = count(errors, "erro", "erros")
            .into_iter()
            .chain(count(warnings, "aviso", "avisos"))
            .collect();
        (!parts.is_empty()).then(|| (parts.join("  "), errors > 0))
    }

    /// A lista de sugestões está aberta?
    pub fn suggesting(&self, cx: &App) -> bool {
        self.state.read(cx).completion_menu_state().open
    }

    /// A lista de consertos está aberta?
    pub fn fixing(&self, cx: &App) -> bool {
        self.state.read(cx).code_action_menu_state().open
    }

    /// O campo de renomear está aberto?
    pub fn renaming(&self, cx: &App) -> bool {
        self.state.read(cx).rename_session().is_some()
    }

    pub fn connected(&self) -> bool {
        self.doc.is_some()
    }

    /// Começa a escolher para onde pular.
    pub fn start_hop(&mut self, cx: &mut Context<Self>) {
        self.hop = Some(String::new());
        cx.notify();
    }

    /// Desiste do pulo. Devolve se havia um.
    pub fn stop_hop(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.hop.take().is_some()
    }

    /// O que já foi digitado para pular, se for o caso.
    pub fn hopping(&self) -> Option<&str> {
        self.hop.as_deref()
    }

    /// Os lugares na tela que batem com o que foi digitado.
    fn marks(&self, cx: &App) -> Vec<(std::ops::Range<usize>, Option<char>)> {
        let s = self.state.read(cx);
        let (Some(typed), Some(rows)) = (&self.hop, s.visible_row_range()) else {
            return Vec::new();
        };
        let text = s.text();
        let start = text.line_start_offset(rows.start);
        let end = text.line_end_offset(rows.end.saturating_sub(1).max(rows.start));
        hop::marks(
            &text.slice(start..end).to_string(),
            start,
            typed,
            s.cursor(),
        )
    }

    /// Uma tecla durante o pulo. Devolve `false` se ela não é do pulo.
    pub fn hop_key(&mut self, key: &str, text: Option<&str>, cx: &mut Context<Self>) -> bool {
        let Some(mut typed) = self.hop.clone() else {
            return false;
        };
        cx.notify();
        let marks = self.marks(cx);
        let to = match (key, text.and_then(|t| t.chars().next())) {
            ("backspace", _) => {
                typed.pop();
                self.hop = Some(typed);
                return true;
            }
            ("enter", _) => marks.first(),
            (_, Some(c)) if !c.is_control() => {
                let label = c.to_lowercase().next();
                let to = marks.iter().find(|(_, l)| l.is_some() && *l == label);
                if to.is_none() {
                    typed.push(c);
                    self.hop = Some(typed.clone());
                    // não existe na tela: continua de onde estava
                    if self.marks(cx).is_empty() {
                        typed.pop();
                        self.hop = Some(typed);
                    }
                    return true;
                }
                to
            }
            _ => {
                self.hop = None;
                return false;
            }
        };
        if let Some((range, _)) = to {
            let at = range.start;
            self.state
                .update(cx, |s, cx| s.set_selected_range(at..at, cx));
            self.hop = None;
        }
        true
    }

    /// Muda trechos (em bytes) como uma edição só, que o desfazer desfaz.
    pub fn change(&mut self, list: Vec<edits::Change>, cx: &mut Context<Self>) {
        if list.is_empty() {
            return;
        }
        let state = self.state.clone();
        // o editor precisa da janela dele, que pode não ser a de quem chamou
        cx.defer(move |cx| {
            let Some(window) = cx.windows().into_iter().next() else {
                return;
            };
            window
                .update(cx, |_, window, cx| {
                    let focused = window.focused(cx);
                    state.update(cx, |s, cx| {
                        let at = s.cursor();
                        // o cursor fica no mesmo lugar do código
                        let mut new = at;
                        for (r, text) in &list {
                            if r.end <= at {
                                new = new + text.len() - r.len();
                            } else if r.start < at {
                                new = new.min(r.start + text.len());
                            }
                        }
                        s.replace_ranges(list, window, cx);
                        let new = new.min(s.text().len());
                        s.set_selected_range(new..new, cx);
                    });
                    if let Some(f) = focused {
                        f.focus(window, cx);
                    }
                })
                .ok();
        });
    }

    /// Arruma a formatação, se der. `None`: não há o que esperar.
    pub fn format(&self, cx: &mut Context<Self>) -> Option<Task<()>> {
        let doc = self.doc.clone()?;
        if !config::get().formatar_ao_salvar || servers::is_library(&self.path) {
            return None;
        }
        let text = self.state.read(cx).text().clone();
        let edits = doc.format(&text, self.tab, cx);
        let late = cx.background_executor().timer(Duration::from_secs(2));
        Some(cx.spawn(async move |this, cx| {
            // com erro no código não dá para formatar: salva como está
            let edits = futures::future::select(edits, late).await;
            let futures::future::Either::Left((answer, _)) = edits else {
                return;
            };
            this.update(cx, |this, cx| match answer {
                Ok(list) if *this.state.read(cx).text() == text => this.change(list, cx),
                Err(e) if e == lsp::NO_RUFF => cx.emit(Say(e)),
                _ => {}
            })
            .ok();
        }))
    }

    /// Linha e coluna a partir de 0.
    pub fn go_to_column(
        &mut self,
        line: u32,
        column: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |s, cx| {
            s.set_cursor_position(Position::new(line, column), window, cx)
        });
        self.show_reading_place(window, cx);
    }

    /// Só os arquivos Markdown têm o que formatar.
    pub fn can_read(&self, cx: &App) -> bool {
        language(&self.path) == "markdown" && self.state.read(cx).text().len() <= MAX_ANALYSIS
    }

    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Troca entre escrever e ler. O cursor fica onde estava.
    pub fn toggle_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_before(cx);
        self.hop = None;
        self.writing = false;
        if self.reading.take().is_none() {
            self.reading = Some(Reading::new(&self.text(cx), cx));
            self.show_reading_place(window, cx);
        } else {
            self.focus_handle(cx).focus(window, cx);
        }
        cx.emit(Changed);
        cx.notify();
    }

    /// No modo leitura, rola até o cursor do editor e fica com o teclado.
    fn show_reading_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reading) = &self.reading else {
            return;
        };
        let s = self.state.read(cx);
        let row = s.cursor_position().line as usize;
        let start = s.text().line_start_offset(row);
        let end = start + s.text().slice_line(row).len();
        if row > 0 {
            reading.reveal(start..end, cx);
        }
        reading.focus_handle(cx).focus(window, cx);
    }

    fn refresh_reading(&mut self, cx: &mut Context<Self>) {
        if let Some(reading) = &self.reading {
            reading.set_text(&self.text(cx), cx);
        }
    }

    /// Uma tecla no modo leitura, onde nada escreve.
    pub fn reading_key(
        &mut self,
        key: &str,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(reading) = &self.reading else {
            return;
        };
        if matches!(key, "f5" | "escape") {
            self.toggle_reading(window, cx);
        } else if !reading.scroll(key, shift, cx) {
            cx.emit(Say("Modo leitura. Para escrever, F5.".into()));
        }
    }

    fn follow(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Web => {}
            Target::Title(name) => {
                let at = reading::title(&self.text(cx), &name);
                match (at, &self.reading) {
                    (Some(at), Some(reading)) => reading.reveal(at..at + 1, cx),
                    _ => cx.emit(Say(format!("Não achei a parte \u{201c}{name}\u{201d}."))),
                }
            }
            Target::File(path) if path.is_file() => cx.emit(Follow(path)),
            Target::File(path) => cx.emit(Say(format!("Não achei {}.", path.display()))),
        }
    }

    /// Onde o cursor está, para poder voltar.
    pub fn here(&self, cx: &App) -> Jump {
        let at = self.state.read(cx).cursor_position();
        Jump {
            path: self.path.clone(),
            line: at.line,
            column: at.character,
        }
    }

    /// Vai para uma linha (a partir de 1).
    pub fn go_to(&mut self, line: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            s.set_cursor_position(Position::new(line.saturating_sub(1), 0), window, cx)
        });
        self.show_reading_place(window, cx);
    }

    /// Para a barra de baixo: "rust  12:5  30%".
    pub fn place(&self, cx: &App) -> String {
        if self.reading() {
            return language(&self.path).into();
        }
        let s = self.state.read(cx);
        let at = s.cursor_position();
        let total = s.text().lines_len().max(1);
        let percent = (at.line as usize + 1).min(total) * 100 / total;
        format!(
            "{}  {}:{}  {percent}%",
            language(&self.path),
            at.line + 1,
            at.character + 1
        )
    }

    /// Soltou o botão do mouse: copia o que ficou selecionado.
    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.selecting) || config::get().copiar_ao_selecionar != "tudo" {
            return;
        }
        let text = self.state.read(cx).selected_value();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
    }

    fn update_dirty(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        // comparar tudo só quando o tamanho bate mantém a digitação leve
        let dirty = state.text().len() != self.saved.len() || state.value() != self.saved;
        if dirty != self.dirty {
            self.dirty = dirty;
            cx.emit(Changed);
        }
    }

    pub fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = mtime(&self.path);
        if now == self.mtime {
            return;
        }
        self.mtime = now;
        let Ok((text, crlf)) = read(&self.path) else {
            return;
        };
        if text == self.saved {
            return;
        }
        if self.dirty {
            self.conflict = true;
        } else {
            self.saved = text.clone();
            self.crlf = crlf;
            let focused = window.focused(cx);
            self.state.update(cx, |s, cx| {
                let at = s.cursor_position();
                s.set_value(text, window, cx);
                s.set_cursor_position(at, window, cx);
            });
            self.compare(Duration::ZERO, cx);
            self.refresh_reading(cx);
            // esta troca não avisa ninguém: conta ao programa da linguagem
            if let Some(doc) = &self.doc {
                doc.sync(self.state.read(cx).text());
                doc.saved();
            }
            // mexer no cursor puxa o foco para cá: devolve para quem estava
            if let Some(f) = focused {
                f.focus(window, cx);
            }
        }
        cx.emit(Changed);
        cx.notify();
    }

    /// Alguém mexeu no arquivo desde a última vez que lemos?
    pub fn changed_on_disk(&self) -> bool {
        match read(&self.path) {
            Ok((text, _)) => text != self.saved,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(_) => true,
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        let text = self.state.read(cx).value().to_string();
        let bytes = if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text.clone()
        };
        std::fs::write(&self.path, bytes)?;
        self.mtime = mtime(&self.path);
        self.saved = text;
        self.dirty = false;
        self.conflict = false;
        // a pasta pode ter ganhado um git depois de aberta
        if !self.base.has_git() {
            self.read_base(cx);
        }
        if let Some(doc) = &self.doc {
            doc.sync(self.state.read(cx).text());
            doc.saved();
        }
        cx.emit(Changed);
        Ok(())
    }

    pub fn text(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }
}

impl Focusable for FileEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.reading {
            Some(reading) => reading.focus_handle(cx),
            None => self.state.focus_handle(cx),
        }
    }
}

impl Render for FileEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.changes_theme != theme::palette().id {
            self.compare(Duration::ZERO, cx);
        }
        if let Some(reading) = &self.reading {
            let folder = self.path.parent().unwrap_or(Path::new("/"));
            let view = reading.view(folder, Self::follow, cx);
            return div().size_full().child(view);
        }
        let s = self.state.read(cx);
        let p = theme::palette();
        let marks: Vec<_> = self
            .marks(cx)
            .into_iter()
            .filter_map(|(range, label)| {
                let place = s.range_to_bounds(&range)?;
                let after = gpui::point(place.right(), place.top());
                let tag = |at, color| {
                    let tag = div()
                        .h(place.size.height)
                        .flex()
                        .items_center()
                        .text_size(theme::font_size())
                        .bg(theme::c(color))
                        .text_color(theme::c(p.on_accent));
                    (anchored().position(at), tag)
                };
                let (a, d) = tag(place.origin, p.blue);
                let found = a.child(d.child(s.text().slice(range).to_string()));
                let label = label.map(|l| {
                    let (a, d) = tag(after, p.peach);
                    a.child(d.font_weight(gpui::FontWeight::BOLD).child(l.to_string()))
                });
                Some((found, label))
            })
            .collect();
        div()
            .size_full()
            .relative()
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, window, cx| {
                // clique num link não seleciona, então não há o que copiar
                let link = links::key_held(&e.modifiers)
                    && link_near(this.state.read(cx), e.position, window).is_some();
                this.selecting = e.button == MouseButton::Left && !link;
                this.close_before(cx);
            }))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.copy_selection(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.copy_selection(cx)),
            )
            .child(
                Editor::new(&self.state)
                    .appearance(false)
                    .bordered(false)
                    .p(px(0.0))
                    .h(gpui::relative(1.0)),
            )
            .child(link_layer(&self.state))
            .children(self.before.as_ref().map(|b| b.layer(&self.state)))
            .children(marks.into_iter().flat_map(|(a, b)| [Some(a), b]).flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leitura_segura() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a");
        let check = |bytes: &[u8]| {
            std::fs::write(&p, bytes).unwrap();
            read(&p).ok()
        };
        assert_eq!(check("olá\n".as_bytes()), Some(("olá\n".into(), false)));
        assert_eq!(check(b"a\r\nb\r\n"), Some(("a\nb\n".into(), true)));
        assert_eq!(check(b"a\r\nb\n"), None);
        assert_eq!(check(b"\xff\xfe"), None);
        assert_eq!(check(b"a\0b"), None);
    }

    #[test]
    fn recuo_do_arquivo() {
        let size = |t: &str| (indentation(t).tab_size, indentation(t).hard_tabs);
        assert_eq!(size(""), (2, false));
        assert_eq!(size("a\n    b\n        c"), (4, false));
        assert_eq!(size("/*\n * x\n */\na\n  b"), (2, false));
        assert_eq!(size("a\n\tb"), (4, true));
    }

    #[test]
    fn linguagem_pelo_nome() {
        assert_eq!(language(Path::new("/x/main.rs")), "rust");
        assert_eq!(language(Path::new("/x/.zshrc")), "bash");
        assert_eq!(language(Path::new("/x/LICENSE")), "text");
    }
}
