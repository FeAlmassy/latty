//! Tile de notebook: células de código e de texto, com os resultados embaixo.
//! Uma célula está escolhida; `Enter` escreve nela, e `Esc` volta à lista.

mod ipynb;
mod kernel;
mod output;

use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use futures::StreamExt;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    MouseButton, MouseDownEvent, MouseUpEvent, ScrollHandle, Subscription, Task, Window, actions,
    canvas, div, point, prelude::*, px, relative,
};
use gpui_component::{
    RopeExt,
    input::{Editor, EditorState, InputEvent, Position, TabSize},
};
use latty_base::{Tip, config, theme};
use serde_json::Value;

use crate::editor::{Changed, Say, mtime};
use ipynb::{Book, Kind};
use kernel::{Kernel, Python};
use output::Shown;

actions!(
    notebook,
    [
        Up, Down, First, Last, Edit, Leave, LineUp, LineDown, RunNext, RunHere, RunInsert, RunAll,
        Above, Below, Delete, Undo, Cut, Copy, Paste, ToCode, ToMarkdown, MoveUp, MoveDown,
        Interrupt, Restart, ClearAll, Expand, CopyOutput,
    ]
);

pub fn tips() -> Vec<Tip> {
    vec![
        Tip::run("Shift Enter", "rodar e ir para a próxima", RunNext),
        Tip::run("Ctrl Enter", "rodar e ficar", RunHere),
        Tip::run("F5", "rodar tudo", RunAll),
        Tip::run("Enter", "escrever na célula", Edit),
        Tip::run("Esc", "voltar à lista de células", Leave),
        Tip::run("a", "célula nova acima", Above),
        Tip::run("b", "célula nova abaixo", Below),
        Tip::run("d d", "apagar a célula", Delete),
        Tip::run("z", "trazer de volta a apagada", Undo),
        Tip::run("x", "recortar a célula", Cut),
        Tip::run("c", "copiar a célula", Copy),
        Tip::run("v", "colar abaixo", Paste),
        Tip::run("m", "virar texto", ToMarkdown),
        Tip::run("y", "virar código", ToCode),
        Tip::run("Option ↑", "mover para cima", MoveUp),
        Tip::run("Option ↓", "mover para baixo", MoveDown),
        Tip::run("o", "resultado inteiro ou resumido", Expand),
        Tip::run("Shift C", "copiar o resultado", CopyOutput),
        Tip::run("i i", "parar o que está rodando", Interrupt),
        Tip::run("0 0", "reiniciar o Python", Restart),
        latty_base::links::tip(),
        Tip::run("Shift L", "limpar os resultados", ClearAll),
    ]
}

pub fn bind_keys(cx: &mut App) {
    use gpui::KeyBinding;
    let list = Some("Notebook");
    let text = Some("NotebookEdit > Input");
    cx.bind_keys([
        KeyBinding::new("up", Up, list),
        KeyBinding::new("k", Up, list),
        KeyBinding::new("down", Down, list),
        KeyBinding::new("j", Down, list),
        KeyBinding::new("home", First, list),
        KeyBinding::new("end", Last, list),
        KeyBinding::new("enter", Edit, list),
        KeyBinding::new("a", Above, list),
        KeyBinding::new("b", Below, list),
        KeyBinding::new("d d", Delete, list),
        KeyBinding::new("z", Undo, list),
        KeyBinding::new("x", Cut, list),
        KeyBinding::new("c", Copy, list),
        KeyBinding::new("v", Paste, list),
        KeyBinding::new("y", ToCode, list),
        KeyBinding::new("m", ToMarkdown, list),
        KeyBinding::new("alt-up", MoveUp, list),
        KeyBinding::new("alt-down", MoveDown, list),
        KeyBinding::new("i i", Interrupt, list),
        KeyBinding::new("0 0", Restart, list),
        KeyBinding::new("shift-l", ClearAll, list),
        KeyBinding::new("o", Expand, list),
        KeyBinding::new("shift-c", CopyOutput, list),
        KeyBinding::new("escape", Leave, text),
        KeyBinding::new("up", LineUp, text),
        KeyBinding::new("down", LineDown, text),
    ]);
    // os de rodar valem nos dois lugares
    for place in [list, text] {
        cx.bind_keys([
            KeyBinding::new("shift-enter", RunNext, place),
            KeyBinding::new("ctrl-enter", RunHere, place),
            KeyBinding::new("alt-enter", RunInsert, place),
            KeyBinding::new("f5", RunAll, place),
        ]);
    }
}

struct Cell {
    /// Só nosso, enquanto está aberto.
    id: u64,
    value: Value,
    editor: Entity<EditorState>,
    shown: Vec<Shown>,
    /// Mostra o resultado inteiro, mesmo comprido.
    open: bool,
    took: Option<Duration>,
    /// Um conselho sobre o erro. Não vai para o arquivo.
    hint: Option<String>,
    _watch: Subscription,
}

enum Engine {
    Off,
    Starting,
    On(Kernel),
}

pub struct Notebook {
    path: PathBuf,
    book: Book,
    cells: Vec<Cell>,
    next_id: u64,
    at: usize,
    editing: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// A célula escolhida pode estar fora da tela.
    hidden: bool,
    /// O que está no disco, até onde sabemos.
    saved: String,
    dirty: bool,
    conflict: bool,
    mtime: Option<SystemTime>,
    deleted: Vec<(usize, Cell)>,
    clipboard: Option<Value>,
    engine: Engine,
    python: Option<Python>,
    version: String,
    running: Option<(u64, Instant)>,
    queue: VecDeque<u64>,
    /// Escuta o Python; trocar por outra para de escutar.
    listening: Task<()>,
}

impl EventEmitter<Changed> for Notebook {}
impl EventEmitter<Say> for Notebook {}

fn read(path: &Path) -> io::Result<String> {
    const MAX: u64 = 200 * 1024 * 1024;
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX {
        let text = "não é um arquivo comum, ou tem mais de 200 MB";
        return Err(io::Error::new(io::ErrorKind::InvalidData, text));
    }
    std::fs::read_to_string(path)
}

/// Folga que o editor põe acima e abaixo do texto.
const INSET: f32 = 8.0;

/// Altura de uma linha, como o editor do gpui-component faz.
fn row() -> f32 {
    config::get().tamanho_fonte * 1.5
}

impl Notebook {
    pub fn is(path: &Path) -> bool {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ipynb"))
    }

    pub fn open(path: PathBuf, window: &mut Window, cx: &mut App) -> io::Result<Entity<Self>> {
        let saved = match read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            r => r?,
        };
        let book = Book::read(&saved)?;
        Ok(cx.new(|cx| {
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    let pause = Duration::from_millis(700);
                    cx.background_executor().timer(pause).await;
                    let look = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                        this.check_disk(window, cx)
                    };
                    if this.update_in(cx, look).is_err() {
                        break;
                    }
                }
            })
            .detach();
            let mut this = Self {
                mtime: mtime(&path),
                path,
                book,
                cells: Vec::new(),
                next_id: 1,
                at: 0,
                editing: false,
                focus: cx.focus_handle(),
                scroll: ScrollHandle::new(),
                hidden: false,
                saved,
                dirty: false,
                conflict: false,
                deleted: Vec::new(),
                clipboard: None,
                engine: Engine::Off,
                python: None,
                version: String::new(),
                running: None,
                queue: VecDeque::new(),
                listening: Task::ready(()),
            };
            this.fill(window, cx);
            this
        }))
    }

    /// Monta a tela a partir do que foi lido.
    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values = std::mem::take(&mut self.book.cells);
        self.cells = values
            .into_iter()
            .map(|v| self.cell(v, window, cx))
            .collect();
        if self.cells.is_empty() {
            let new = self.book.cell(Kind::Code);
            let new = self.cell(new, window, cx);
            self.cells.push(new);
        }
        self.at = self.at.min(self.cells.len() - 1);
    }

    fn cell(&mut self, value: Value, window: &mut Window, cx: &mut Context<Self>) -> Cell {
        let id = self.next_id;
        self.next_id += 1;
        let language = match ipynb::kind(&value) {
            Kind::Code => match self.book.language() {
                "python" | "ipython" => "python",
                _ => "text",
            },
            Kind::Markdown => "markdown",
            Kind::Raw => "text",
        };
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .line_number(false)
                .folding(false)
                .searchable(false)
                .active_line_only_when_focused(true)
                .scroll_beyond_last_line(Some(0))
                .soft_wrap(language != "python")
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: false,
                })
                .default_value(ipynb::text(&value["source"]))
        });
        let watch = cx.subscribe_in(&editor, window, move |this, _, e, _, cx| match e {
            InputEvent::Change => {
                this.touch(cx);
                this.reveal(cx);
            }
            InputEvent::Focus => {
                if let Some(i) = this.find(id) {
                    (this.at, this.editing) = (i, true);
                    cx.emit(Changed);
                    cx.notify();
                }
            }
            _ => {}
        });
        Cell {
            id,
            shown: output::prepare(&value),
            value,
            editor,
            open: false,
            took: None,
            hint: None,
            _watch: watch,
        }
    }

    fn find(&self, id: u64) -> Option<usize> {
        self.cells.iter().position(|c| c.id == id)
    }

    /// Algo mudou e ainda não foi salvo.
    fn touch(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        cx.emit(Changed);
        cx.notify();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn conflict(&self) -> bool {
        self.conflict
    }

    /// A pessoa está dentro de uma célula?
    pub fn editing(&self) -> bool {
        self.editing
    }

    pub fn busy(&self) -> bool {
        self.running.is_some() || !self.queue.is_empty()
    }

    pub fn set_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.mtime = mtime(&path);
        self.path = path;
        cx.emit(Changed);
    }

    /// Para a barra de baixo.
    pub fn place(&self) -> String {
        let engine = match &self.engine {
            Engine::Off => "Python desligado".to_string(),
            Engine::Starting => "ligando o Python\u{2026}".into(),
            Engine::On(_) => {
                let env = self.python.as_ref().and_then(|p| p.env.as_ref());
                let env = env
                    .and_then(|e| e.file_name())
                    .map_or_else(|| "do sistema".into(), |n| n.to_string_lossy().into_owned());
                format!("Python {} ({env})", self.version)
            }
        };
        let busy = if self.busy() { "rodando  " } else { "" };
        format!(
            "{busy}{engine}  célula {}/{}",
            self.at + 1,
            self.cells.len()
        )
    }

    /// O texto do arquivo como está na tela.
    fn text(&mut self, cx: &App) -> String {
        for cell in &mut self.cells {
            ipynb::set_source(&mut cell.value, &cell.editor.read(cx).value());
        }
        self.book.cells = self.cells.iter().map(|c| c.value.clone()).collect();
        let text = self.book.write();
        self.book.cells = Vec::new();
        text
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        let text = self.text(cx);
        std::fs::write(&self.path, &text)?;
        self.mtime = mtime(&self.path);
        self.saved = text;
        self.dirty = false;
        self.conflict = false;
        cx.emit(Changed);
        cx.notify();
        Ok(())
    }

    pub fn changed_on_disk(&self) -> bool {
        match read(&self.path) {
            Ok(text) => text != self.saved,
            Err(e) => e.kind() != io::ErrorKind::NotFound,
        }
    }

    fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = mtime(&self.path);
        if now == self.mtime {
            return;
        }
        self.mtime = now;
        let Ok(text) = read(&self.path) else { return };
        if text == self.saved {
            return;
        }
        // pela metade (ainda sendo gravado) ou com defeito: espera a próxima
        let Ok(book) = Book::read(&text) else { return };
        if self.dirty || self.busy() {
            self.conflict = true;
        } else {
            let inside = self.editing && self.focus_handle(cx).is_focused(window);
            let inside = inside || self.focus.is_focused(window);
            self.book = book;
            self.saved = text;
            self.deleted.clear();
            self.fill(window, cx);
            self.editing = false;
            if inside {
                self.focus.focus(window, cx);
            }
        }
        cx.emit(Changed);
        cx.notify();
    }

    /// Escolhe uma célula, sem entrar nela.
    fn select(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.at = i.min(self.cells.len() - 1);
        self.editing = false;
        self.focus.focus(window, cx);
        self.reveal(cx);
        cx.emit(Changed);
        cx.notify();
    }

    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = true;
        let editor = self.cells[self.at].editor.clone();
        editor.update(cx, |e, cx| e.focus(window, cx));
        self.reveal(cx);
        cx.emit(Changed);
        cx.notify();
    }

    /// Rola até a célula escolhida (ou a linha do cursor) aparecer. Acontece no
    /// próximo desenho, porque só nele se sabe onde cada uma ficou.
    fn reveal(&mut self, cx: &mut Context<Self>) {
        self.hidden = true;
        cx.notify();
    }

    fn scroll_to_here(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.hidden) {
            return;
        }
        let Some(item) = self.scroll.bounds_for_item(self.at) else {
            return;
        };
        let view = self.scroll.bounds();
        let (mut top, mut bottom) = (item.top(), item.bottom());
        if self.editing {
            let line = self.cells[self.at].editor.read(cx).cursor_position().line;
            top += px(line as f32 * row() + INSET);
            bottom = top + px(row() * 2.0);
        }
        let old = self.scroll.offset();
        let mut y = old.y;
        if bottom + y > view.bottom() {
            y = view.bottom() - bottom;
        }
        // maior que a tela: vale o começo
        if top + y < view.top() {
            y = view.top() - top;
        }
        if y != old.y {
            self.scroll.set_offset(point(old.x, y));
            // no meio de um desenho, pedir outro não vale: pede logo depois
            let this = cx.entity();
            cx.defer(move |cx| this.update(cx, |_, cx| cx.notify()));
        }
    }

    fn insert(&mut self, i: usize, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let cell = self.cell(value, window, cx);
        self.cells.insert(i, cell);
        self.select(i, window, cx);
        self.touch(cx);
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cell = self.cells.remove(self.at);
        self.queue.retain(|id| *id != cell.id);
        self.deleted.push((self.at, cell));
        if self.cells.is_empty() {
            let new = self.book.cell(Kind::Code);
            let new = self.cell(new, window, cx);
            self.cells.push(new);
        }
        self.select(self.at, window, cx);
        self.touch(cx);
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((i, cell)) = self.deleted.pop() else {
            return cx.emit(Say("Nenhuma célula apagada para trazer de volta.".into()));
        };
        let i = i.min(self.cells.len());
        self.cells.insert(i, cell);
        self.select(i, window, cx);
        self.touch(cx);
    }

    fn copy(&mut self, cx: &App) {
        let cell = &mut self.cells[self.at];
        ipynb::set_source(&mut cell.value, &cell.editor.read(cx).value());
        self.clipboard = Some(cell.value.clone());
    }

    fn convert(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let old = &mut self.cells[self.at];
        if ipynb::kind(&old.value) == kind {
            return;
        }
        if self.running.is_some_and(|(id, _)| id == old.id) {
            return cx.emit(Say("Esta célula está rodando.".into()));
        }
        ipynb::set_source(&mut old.value, &old.editor.read(cx).value());
        let mut value = old.value.clone();
        ipynb::set_kind(&mut value, kind);
        self.cells[self.at] = self.cell(value, window, cx);
        self.touch(cx);
    }

    fn shift(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let to = if down {
            self.at + 1
        } else {
            self.at.wrapping_sub(1)
        };
        if to < self.cells.len() {
            self.cells.swap(self.at, to);
            self.select(to, window, cx);
            self.touch(cx);
        }
    }

    /// Roda a célula escolhida. Texto só volta a ser mostrado pronto.
    fn run_here(&mut self, cx: &mut Context<Self>) {
        let id = self.cells[self.at].id;
        self.run([id], cx);
    }

    fn run_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_here(cx);
        if self.at + 1 == self.cells.len() {
            let new = self.book.cell(Kind::Code);
            self.insert(self.at + 1, new, window, cx);
            self.edit(window, cx);
        } else {
            self.select(self.at + 1, window, cx);
        }
    }

    fn run_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(self.at, window, cx);
        let all: Vec<_> = self.cells.iter().map(|c| c.id).collect();
        self.run(all, cx);
    }

    fn run(&mut self, ids: impl IntoIterator<Item = u64>, cx: &mut Context<Self>) {
        let language = self.book.language();
        if !matches!(language, "python" | "ipython") {
            let text = format!("Só sei rodar notebooks em Python; este é de {language}.");
            return cx.emit(Say(text));
        }
        for id in ids {
            let code = self.find(id).map(|i| ipynb::kind(&self.cells[i].value)) == Some(Kind::Code);
            if code && !self.queue.contains(&id) {
                self.queue.push_back(id);
            }
        }
        if self.queue.is_empty() {
            return;
        }
        if matches!(self.engine, Engine::Off) {
            self.start(cx);
        }
        self.next(cx);
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.engine = Engine::Starting;
        let folder = self.path.parent().unwrap_or(Path::new("/")).to_path_buf();
        let ready = cx.background_executor().spawn(async move {
            let (python, path) =
                kernel::find_python(&folder).ok_or("não achei o Python neste computador")?;
            match Kernel::start(&python, &path, &folder) {
                Ok((kernel, inbox)) => Ok((python, kernel, inbox)),
                Err(e) => Err(format!("{}: {e}", python.program.display())),
            }
        });
        self.listening = cx.spawn(async move |this, cx| {
            let mut inbox = match ready.await {
                Ok((python, kernel, inbox)) => {
                    let set = this.update(cx, |this, _| {
                        this.python = Some(python);
                        this.engine = Engine::On(kernel);
                    });
                    if set.is_err() {
                        return;
                    }
                    inbox
                }
                Err(e) => {
                    this.update(cx, |this, cx| {
                        this.stop();
                        cx.emit(Say(format!("Não consegui ligar o Python: {e}")));
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            while let Some(first) = inbox.next().await {
                let mut batch = vec![first];
                while let Ok(more) = inbox.try_recv() {
                    batch.push(more);
                }
                if this.update(cx, |this, cx| this.receive(batch, cx)).is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.stop();
                cx.emit(Say(
                    "O Python parou sozinho. As variáveis se perderam; rode as células de novo."
                        .into(),
                ));
                cx.emit(Changed);
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn stop(&mut self) {
        self.engine = Engine::Off;
        self.running = None;
        self.queue.clear();
        self.version.clear();
    }

    /// Manda a próxima da fila, se o Python estiver livre.
    fn next(&mut self, cx: &mut Context<Self>) {
        // a versão chega quando ele está pronto
        if self.running.is_some() || self.version.is_empty() {
            return;
        }
        while let Some(id) = self.queue.pop_front() {
            let Some(i) = self.find(id) else { continue };
            let cell = &mut self.cells[i];
            let code = cell.editor.read(cx).value().to_string();
            ipynb::clear(&mut cell.value);
            cell.shown.clear();
            (cell.hint, cell.took) = (None, None);
            self.touch(cx);
            if code.trim().is_empty() {
                continue;
            }
            let Engine::On(kernel) = &mut self.engine else {
                return;
            };
            // se falhar, o canal fecha logo e a pessoa é avisada por lá
            if kernel.run(id, &code).is_ok() {
                self.running = Some((id, Instant::now()));
            }
            return;
        }
    }

    fn receive(&mut self, batch: Vec<Value>, cx: &mut Context<Self>) {
        let mut changed = None;
        for message in batch {
            let here = self.running.and_then(|(id, _)| self.find(id));
            match message["kind"].as_str() {
                Some("ready") => {
                    self.version = message["version"].as_str().unwrap_or("?").into();
                    self.next(cx);
                }
                Some("start") => {
                    if let Some(i) = here {
                        self.cells[i].value["execution_count"] = message["count"].clone();
                    }
                }
                Some("done") => {
                    // a próxima da fila pode ser outra: prepara esta antes
                    if let Some(i) = here {
                        let cell = &mut self.cells[i];
                        cell.shown = output::prepare(&cell.value);
                        cell.took = self.running.map(|(_, start)| start.elapsed());
                    }
                    changed = None;
                    self.running = None;
                    if message["ok"] != true {
                        self.queue.clear();
                    }
                    self.next(cx);
                }
                _ => {
                    if let Some(i) = here {
                        let system = self.python.as_ref().is_none_or(|p| p.env.is_none());
                        let cell = &mut self.cells[i];
                        ipynb::receive(&mut cell.value, &message);
                        if message["kind"] == "error" {
                            cell.hint = output::hint(&message, system);
                        }
                        changed = Some(i);
                    }
                }
            }
        }
        if let Some(i) = changed {
            let cell = &mut self.cells[i];
            cell.shown = output::prepare(&cell.value);
        }
        self.touch(cx);
    }

    fn interrupt(&mut self, cx: &mut Context<Self>) {
        self.queue.clear();
        match (&self.engine, self.running) {
            (Engine::On(kernel), Some(_)) => kernel.interrupt(),
            _ => cx.emit(Say("Nada está rodando.".into())),
        }
        cx.notify();
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.listening = Task::ready(());
        self.stop();
        self.start(cx);
        cx.emit(Say("Python reiniciado: as variáveis foram apagadas.".into()));
        cx.emit(Changed);
    }

    fn clear_all(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return cx.emit(Say("Espere terminar de rodar.".into()));
        }
        for cell in &mut self.cells {
            ipynb::clear(&mut cell.value);
            cell.shown.clear();
            (cell.hint, cell.took) = (None, None);
        }
        self.touch(cx);
    }

    /// Seta para cima ou para baixo dentro da célula: na ponta, passa para a vizinha.
    fn line(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let e = self.cells[self.at].editor.read(cx);
        let last = e.text().lines_len().saturating_sub(1);
        let line = e.cursor_position().line as usize;
        let edge = if down { line >= last } else { line == 0 };
        if !edge {
            self.reveal(cx);
            return cx.propagate();
        }
        let to = if down {
            self.at + 1
        } else {
            self.at.wrapping_sub(1)
        };
        let Some(next) = self.cells.get(to) else {
            return cx.propagate();
        };
        // texto pronto não abre sozinho: só fica escolhido
        if ipynb::kind(&next.value) == Kind::Markdown {
            return self.select(to, window, cx);
        }
        let editor = next.editor.clone();
        self.at = to;
        editor.update(cx, |e, cx| {
            let line = if down {
                0
            } else {
                e.text().lines_len().saturating_sub(1) as u32
            };
            e.set_cursor_position(Position::new(line, 0), window, cx)
        });
        self.edit(window, cx);
    }

    fn render_cell(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let cell = &self.cells[i];
        let kind = ipynb::kind(&cell.value);
        let here = self.at == i;
        let inside = here && self.editing;
        let bar = match (here, inside) {
            (_, true) => theme::c(theme::GREEN),
            (true, _) => theme::c(theme::BLUE),
            _ => gpui::transparent_black(),
        };
        let running = self.running.filter(|(id, _)| *id == cell.id);
        let (mark, color) = if running.is_some() {
            ("[*]".to_string(), theme::PEACH)
        } else if self.queue.contains(&cell.id) {
            ("[\u{2026}]".into(), theme::PEACH)
        } else {
            let n = cell.value["execution_count"].as_u64();
            let n = n.map_or(" ".into(), |n| n.to_string());
            (format!("[{n}]"), theme::OVERLAY0)
        };
        let took = cell.took.filter(|t| t.as_secs_f32() >= 0.1).map(|t| {
            let s = t.as_secs_f32();
            if s < 60.0 {
                format!("{s:.1} s")
            } else {
                format!("{}m{:02}", s as u32 / 60, s as u32 % 60)
            }
        });
        let gutter = div()
            .flex_none()
            .w(px(58.0))
            .pr_2()
            .text_size(px(12.0))
            .text_color(theme::c(color))
            .flex()
            .flex_col()
            .items_end()
            .when(kind == Kind::Code, |d| {
                d.child(mark)
                    .children(took.map(|t| div().text_color(theme::c(theme::OVERLAY0)).child(t)))
            });
        let editor = &cell.editor;
        let text = editor.read(cx).text();
        let ready = kind == Kind::Markdown && !inside;
        let body = if ready && text.len() > 0 {
            let text = text.to_string();
            let view = output::markdown(("texto", cell.id), text);
            div().py_1().child(view).into_any_element()
        } else if ready {
            div()
                .text_color(theme::c(theme::OVERLAY0))
                .child("texto vazio: Enter para escrever")
                .into_any_element()
        } else {
            let rows = text.lines_len().max(1) as f32;
            // texto corrido quebra linha: conta as da tela, se já souber
            let rows = match kind {
                Kind::Code => rows,
                _ => {
                    // o que sobra para o texto, tirando as margens
                    let width = f32::from(self.scroll.bounds().size.width) - 110.0;
                    let letters = width / (config::get().tamanho_fonte * 0.6);
                    rows.max(wrapped(&text.to_string(), letters.max(20.0)))
                }
            };
            div()
                .relative()
                .rounded(theme::small_radius())
                .bg(theme::c(theme::MANTLE).opacity(0.6))
                .px_2()
                .py_1()
                .child(
                    Editor::new(editor)
                        .appearance(false)
                        .bordered(false)
                        .p(px(0.0))
                        .h(px(rows * row() + INSET * 2.0 + 2.0)),
                )
                .child(crate::editor::link_layer(editor))
                .into_any_element()
        };
        let results =
            (kind == Kind::Code && !(cell.shown.is_empty() && cell.hint.is_none())).then(|| {
                div()
                    .pt_1()
                    .px_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(
                        cell.shown
                            .iter()
                            .enumerate()
                            .map(|(n, s)| s.render((cell.id, n), cell.open)),
                    )
                    .children(cell.hint.clone().map(|h| {
                        div()
                            .text_color(theme::c(theme::YELLOW))
                            .text_size(px(13.0))
                            .child(h)
                    }))
            });
        div()
            .id(("celula", cell.id))
            .flex()
            .py_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let text = ipynb::kind(&this.cells[i].value) == Kind::Markdown;
                    if text && e.click_count == 2 {
                        this.at = i;
                        this.edit(window, cx);
                    } else if !(this.at == i && this.editing) {
                        this.at = i;
                        this.editing = false;
                        this.focus.focus(window, cx);
                        cx.emit(Changed);
                        cx.notify();
                    }
                }),
            )
            .child(div().flex_none().w(px(3.0)).rounded(px(2.0)).bg(bar))
            .child(gutter)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            // um clique no código é do editor, não da lista
                            .when(!ready, |d| {
                                d.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            })
                            .child(body),
                    )
                    .children(results),
            )
            .into_any_element()
    }

    /// Soltou o mouse num texto selecionado: copia, como no editor.
    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if !self.editing || config::get().copiar_ao_selecionar != "tudo" {
            return;
        }
        let text = self.cells[self.at].editor.read(cx).selected_value();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
    }
}

/// Quantas linhas um texto corrido ocupa, por alto.
fn wrapped(text: &str, letters: f32) -> f32 {
    text.split('\n')
        .map(|l| (l.chars().count() as f32 / letters).ceil().max(1.0))
        .sum()
}

impl Focusable for Notebook {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.cells.get(self.at) {
            Some(cell) if self.editing => cell.editor.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl Render for Notebook {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let this = cx.entity();
        let cells: Vec<_> = (0..self.cells.len())
            .map(|i| self.render_cell(i, cx))
            .collect();
        let outer = div()
            .size_full()
            .track_focus(&self.focus)
            // as teclas de uma letra só valem fora das células
            .key_context(if self.editing {
                "NotebookEdit"
            } else {
                "Notebook"
            })
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.copy_selection(cx)),
            );
        on!(outer,
            Up => |this, window, cx| this.select(this.at.saturating_sub(1), window, cx),
            Down => |this, window, cx| this.select(this.at + 1, window, cx),
            First => |this, window, cx| this.select(0, window, cx),
            Last => |this, window, cx| this.select(usize::MAX, window, cx),
            Edit => |this, window, cx| this.edit(window, cx),
            Leave => |this, window, cx| this.select(this.at, window, cx),
            LineUp => |this, window, cx| this.line(false, window, cx),
            LineDown => |this, window, cx| this.line(true, window, cx),
            RunNext => |this, window, cx| this.run_next(window, cx),
            RunHere => |this, window, cx| { this.run_here(cx); this.select(this.at, window, cx) },
            RunInsert => |this, window, cx| {
                this.run_here(cx);
                let new = this.book.cell(Kind::Code);
                this.insert(this.at + 1, new, window, cx);
                this.edit(window, cx)
            },
            RunAll => |this, window, cx| this.run_all(window, cx),
            Above => |this, window, cx| { let new = this.book.cell(Kind::Code); this.insert(this.at, new, window, cx) },
            Below => |this, window, cx| { let new = this.book.cell(Kind::Code); this.insert(this.at + 1, new, window, cx) },
            Delete => |this, window, cx| this.delete(window, cx),
            Undo => |this, window, cx| this.undo(window, cx),
            Cut => |this, window, cx| { this.copy(cx); this.delete(window, cx) },
            Copy => |this, _w, cx| { this.copy(cx); cx.emit(Say("Célula copiada.".into())) },
            Paste => |this, window, cx| match this.clipboard.clone() {
                Some(cell) => { let cell = this.book.copy(&cell); this.insert(this.at + 1, cell, window, cx) }
                None => cx.emit(Say("Nenhuma célula copiada.".into())),
            },
            ToCode => |this, window, cx| this.convert(Kind::Code, window, cx),
            ToMarkdown => |this, window, cx| this.convert(Kind::Markdown, window, cx),
            MoveUp => |this, window, cx| this.shift(false, window, cx),
            MoveDown => |this, window, cx| this.shift(true, window, cx),
            Interrupt => |this, _w, cx| this.interrupt(cx),
            Restart => |this, _w, cx| this.restart(cx),
            ClearAll => |this, _w, cx| this.clear_all(cx),
            Expand => |this, _w, cx| { let c = &mut this.cells[this.at]; c.open = !c.open; this.reveal(cx) },
            CopyOutput => |this, _w, cx| {
                let text: String = this.cells[this.at].shown.iter().map(Shown::text).collect::<Vec<_>>().join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.emit(Say("Resultado copiado.".into()))
            },
        )
        .child(
            div()
                .id("celulas")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .pb(relative(0.3))
                .children(cells),
        )
        // vem depois da lista, quando as posições já são conhecidas
        .child(
            canvas(
                move |_, _, cx| this.update(cx, |this, cx| this.scroll_to_here(cx)),
                |_, _, _, _| {},
            )
            .absolute(),
        )
    }
}

/// Para os testes do latty.
impl Notebook {
    #[doc(hidden)]
    pub fn summary(&self, cx: &App) -> Vec<(String, String)> {
        let text = |c: &Cell| {
            let all: Vec<_> = c.shown.iter().map(Shown::text).collect();
            (c.editor.read(cx).value().to_string(), all.join("\n"))
        };
        self.cells.iter().map(text).collect()
    }

    #[doc(hidden)]
    pub fn at(&self) -> usize {
        self.at
    }

    #[doc(hidden)]
    pub fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }

    #[doc(hidden)]
    pub fn hint(&self) -> Option<String> {
        self.cells.iter().find_map(|c| c.hint.clone())
    }
}
