//! Tile de notas: a lista de um lado e a nota do outro. Num tile estreito, uma coisa
//! por vez. Tudo é salvo sozinho.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    MouseButton, PromptLevel, ScrollHandle, ScrollStrategy, Task, UniformListScrollHandle, Window,
    canvas, div, prelude::*, px, relative, uniform_list,
};
use gpui_component::{
    Sizable,
    input::{Editor, EditorState, Input, InputEvent, InputState, TabSize},
};
use latty_base::{
    Tip, config, fuzzy, theme,
    trash::trash,
    welcome::{self, Banner, Row},
};

use crate::{
    Folder,
    notes::{self, Note},
    text::{self, Edit},
};

gpui::actions!(
    notes,
    [Up, Down, Write, New, Delete, Find, Leave, NewLine, Check]
);

/// A partir desta largura cabem a lista e a nota lado a lado.
const WIDE: f32 = 560.0;
/// Quanto esperar depois da última letra para salvar.
const PAUSE: Duration = Duration::from_millis(500);

/// O título ou o lado em uso mudou.
pub struct Changed;

/// Algo para contar à pessoa.
pub struct Say(pub String);

pub fn tips() -> Vec<Tip> {
    vec![
        Tip::run("n", "nota nova", New),
        Tip::run("Enter", "escrever na nota", Write),
        Tip::show("↑ ↓", "escolher nota"),
        Tip::run("/", "buscar nas notas", Find),
        Tip::run("d", "apagar nota", Delete),
    ]
}

/// Com o teclado dentro da nota.
pub fn writing_tips() -> Vec<Tip> {
    let check = match config::get().tecla.as_str() {
        "cmd" => "Cmd D",
        "alt" => "Alt D",
        _ => "Ctrl D",
    };
    vec![
        Tip::run(check, "criar ou marcar tarefa", Check),
        Tip::show("Enter", "numa lista, continua a lista"),
        Tip::run("Esc", "voltar à lista de notas", Leave),
    ]
}

/// O que dá para fazer ao chegar. São as teclas de sempre da lista.
fn first_steps(any: bool) -> Vec<Row> {
    let new = Row::new("n", "\u{f067}", "Nota nova", New);
    if !any {
        return vec![new];
    }
    vec![
        new,
        Row::new("Enter", "\u{f040}", "Continuar a última", Write),
        Row::new("/", "\u{f002}", "Buscar nas notas", Find),
    ]
}

pub struct NotesView {
    folder: PathBuf,
    notes: Vec<Note>,
    /// A nota que está no editor. `None`: uma nova, que ainda não tem arquivo, ou nenhuma.
    open: Option<PathBuf>,
    /// Há uma nota nova começada, no alto da lista.
    fresh: bool,
    editor: Entity<EditorState>,
    /// O texto da nota aberta que está no disco, até onde sabemos.
    saved: String,
    dirty: bool,
    /// Mexeram nesta nota desde que ela foi aberta: o arquivo pode mudar de nome.
    touched: bool,
    /// O teclado é do texto, e não da lista.
    writing: bool,
    finding: Option<Entity<InputState>>,
    /// Boas-vindas no lugar da nota, até a primeira tecla.
    welcome: bool,
    wide: Rc<Cell<bool>>,
    selecting: bool,
    /// Sobe a cada mudança feita aqui: uma leitura do disco começada antes não vale mais.
    version: usize,
    saving: Task<()>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Changed> for NotesView {}
impl EventEmitter<Say> for NotesView {}

impl NotesView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = cx.global::<Folder>().0.clone();
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("markdown")
                .line_number(false)
                .folding(false)
                .searchable(true)
                .soft_wrap(true)
                .active_line_only_when_focused(true)
                .scroll_beyond_last_line(Some(0))
                .tab_size(TabSize {
                    tab_size: 2,
                    hard_tabs: false,
                })
                .placeholder("Escreva aqui. A primeira linha é o título.")
        });
        cx.subscribe(&editor, |this: &mut Self, _, e: &InputEvent, cx| match e {
            InputEvent::Change => this.edited(cx),
            // clicaram no texto
            InputEvent::Focus if !this.writing => {
                this.writing = true;
                this.finding = None;
                this.welcome = false;
                cx.emit(Changed);
                cx.notify();
            }
            _ => {}
        })
        .detach();
        // o Claude pode mexer nas notas, e pode haver outro latty aberto
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let read = this.update_in(cx, |this, window, cx| {
                    let folder = this.folder.clone();
                    let read = cx.background_spawn(async move { notes::list(&folder) });
                    window.is_window_active().then_some((this.version, read))
                });
                let (version, read) = match read {
                    Err(_) => break,
                    Ok(None) => continue,
                    Ok(Some(read)) => read,
                };
                let Ok(notes) = read.await else { continue };
                this.update_in(cx, |this, window, cx| {
                    if this.version == version && this.notes != notes {
                        this.refresh(notes, window, cx);
                    }
                })
                .ok();
            }
        })
        .detach();
        let mut this = Self {
            notes: Vec::new(),
            folder,
            open: None,
            fresh: false,
            editor,
            saved: String::new(),
            dirty: false,
            touched: false,
            writing: false,
            finding: None,
            welcome: false,
            wide: Rc::default(),
            selecting: false,
            version: 0,
            saving: Task::ready(()),
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
        };
        match notes::list(&this.folder) {
            Ok(notes) => this.notes = notes,
            // depois que o latty começar a escutar
            Err(e) => cx.defer_in(window, move |_, _, cx| {
                cx.emit(Say(format!("Não consegui ler as notas: {e}")))
            }),
        }
        this.show(this.notes.first().cloned(), window, cx);
        this
    }

    /// Mostra ou tira as boas-vindas.
    pub fn set_welcome(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.welcome != on {
            self.welcome = on;
            cx.notify();
        }
    }

    pub fn welcoming(&self) -> bool {
        self.welcome
    }

    /// O teclado está no texto de uma nota.
    pub fn writing(&self) -> bool {
        self.writing
    }

    /// O arquivo da nota aberta, ou a pasta de todas.
    pub fn path(&self) -> &Path {
        self.open.as_deref().unwrap_or(&self.folder)
    }

    pub fn title(&self, cx: &App) -> String {
        notes::title(&self.editor.read(cx).value())
    }

    fn has_note(&self) -> bool {
        self.fresh || self.open.is_some()
    }

    /// As notas da lista, só as que batem com a busca.
    fn rows(&self, cx: &App) -> Vec<usize> {
        let words = self
            .finding
            .as_ref()
            .map(|f| fuzzy::fold(&f.read(cx).value()));
        let words = words.unwrap_or_default();
        let fits = |n: &Note| {
            let text = match words.is_empty() {
                true => return true,
                false => fuzzy::fold(&n.text),
            };
            words.split_whitespace().all(|w| text.contains(w))
        };
        let all = self.notes.iter().enumerate();
        all.filter(|(_, n)| fits(n)).map(|(i, _)| i).collect()
    }

    /// Linhas antes das notas: a da nota nova, se houver.
    fn extra(&self) -> usize {
        usize::from(self.fresh && self.open.is_none() && self.finding.is_none())
    }

    /// A linha escolhida na lista.
    fn at(&self, rows: &[usize]) -> Option<usize> {
        match &self.open {
            Some(path) => {
                let at = rows.iter().position(|i| self.notes[*i].path == *path);
                Some(at? + self.extra())
            }
            None => (self.extra() > 0).then_some(0),
        }
    }

    /// Põe uma nota no editor. `None` deixa vazio.
    fn show(&mut self, note: Option<Note>, window: &mut Window, cx: &mut Context<Self>) {
        self.fresh = false;
        self.open = note.as_ref().map(|n| n.path.clone());
        self.saved = note.map(|n| n.text).unwrap_or_default();
        self.dirty = false;
        self.touched = false;
        self.saving = Task::ready(());
        self.version += 1;
        let text = self.saved.clone();
        self.editor.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.set_selected_range(0..0, cx);
        });
        cx.emit(Changed);
        cx.notify();
    }

    /// O disco tem algo diferente do que está na tela.
    fn refresh(&mut self, notes: Vec<Note>, window: &mut Window, cx: &mut Context<Self>) {
        self.notes = notes;
        cx.notify();
        // com algo por salvar, quem resolve é o `flush`
        let Some(path) = self.open.as_ref().filter(|_| !self.dirty) else {
            return;
        };
        match self.notes.iter().find(|n| n.path == *path).cloned() {
            Some(note) if note.text != self.saved => {
                let mut at = self.editor.read(cx).cursor().min(note.text.len());
                while !note.text.is_char_boundary(at) {
                    at -= 1;
                }
                self.show(Some(note), window, cx);
                self.editor
                    .update(cx, |s, cx| s.set_selected_range(at..at, cx));
            }
            Some(_) => {}
            // apagada por fora. O teclado sai do texto, para não escrever em outra nota
            None => {
                let writing = self.writing && self.editor.focus_handle(cx).is_focused(window);
                self.writing = false;
                self.show(self.notes.first().cloned(), window, cx);
                if writing {
                    self.focus.focus(window, cx);
                }
            }
        }
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        let value = self.editor.read(cx).value();
        // escreveram sem nenhuma nota aberta: é uma nova
        if self.open.is_none() && !value.is_empty() {
            self.fresh = true;
        }
        self.dirty = value != self.saved;
        self.version += 1;
        self.saving = match self.dirty {
            false => Task::ready(()),
            true => cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                this.update(cx, |this, cx| this.flush(cx)).ok();
            }),
        };
        cx.emit(Changed);
        cx.notify();
    }

    /// Salva agora o que falta. Devolve `false` se não deu.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.dirty {
            return true;
        }
        let text = self.editor.read(cx).value().to_string();
        let result = match &self.open {
            None if text.trim().is_empty() => return true,
            None => notes::create(&self.folder, &text).map(|n| (n, false)),
            Some(path) => notes::save(path, &self.saved, &text),
        };
        match result {
            Ok((note, copied)) => {
                if copied {
                    cx.emit(Say(
                        "A nota mudou por fora enquanto você escrevia: ficaram as duas versões."
                            .into(),
                    ));
                } else if let Some(old) = &self.open {
                    self.notes.retain(|n| n.path != *old);
                }
                self.open = Some(note.path.clone());
                self.fresh = false;
                self.notes.push(note);
                notes::sort(&mut self.notes);
                self.saved = text;
                self.dirty = false;
                self.touched = true;
                self.version += 1;
                cx.emit(Changed);
                cx.notify();
                true
            }
            Err(e) => {
                cx.emit(Say(format!("Não consegui salvar a nota: {e}")));
                // continua tentando, mesmo que a pessoa pare de escrever
                self.saving = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    this.update(cx, |this, cx| this.flush(cx)).ok();
                });
                false
            }
        }
    }

    /// Ao sair da nota: salva, e o arquivo passa a ter o nome do título. `false` se não
    /// deu para salvar.
    pub fn settle(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.flush(cx) {
            return false;
        }
        if let Some(old) = self.open.clone().filter(|_| self.touched) {
            let new = notes::rename(&old, &self.saved);
            if let Some(n) = self.notes.iter_mut().find(|n| n.path == old) {
                n.path = new.clone();
            }
            self.open = Some(new);
            self.touched = false;
            self.version += 1;
            cx.emit(Changed);
        }
        true
    }

    /// Começa uma nota, com o teclado nela.
    pub fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // a que está aberta já é nova e vazia
        let empty = self.open.is_none() && self.editor.read(cx).value().trim().is_empty();
        if !empty {
            if !self.settle(cx) {
                return;
            }
            self.show(None, window, cx);
        }
        self.fresh = true;
        self.write(window, cx);
    }

    /// Leva o teclado para o texto da nota.
    fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_note() {
            // a busca não achou nada: continua nela
            if self.finding.is_some() {
                return;
            }
            self.fresh = true;
        }
        self.welcome = false;
        self.finding = None;
        self.writing = true;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.emit(Changed);
        cx.notify();
    }

    /// Volta para a lista.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.writing = false;
        self.finding = None;
        // a nova em que nada foi escrito some
        if self.open.is_none() && !self.dirty || !self.has_note() {
            self.show(self.notes.first().cloned(), window, cx);
        }
        self.focus.focus(window, cx);
        self.reveal(cx);
        cx.emit(Changed);
        cx.notify();
    }

    fn reveal(&self, cx: &App) {
        if let Some(at) = self.at(&self.rows(cx)) {
            self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    /// Mostra a nota desta linha.
    fn select(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let Some(i) = at.checked_sub(self.extra()).and_then(|at| rows.get(at)) else {
            return;
        };
        // salvar pode mudar a ordem e o nome
        let path = self.notes[*i].path.clone();
        if self.open.as_ref() == Some(&path) || !self.settle(cx) {
            return;
        }
        let note = self.notes.iter().find(|n| n.path == path).cloned();
        self.show(note, window, cx);
        self.reveal(cx);
    }

    fn step(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let last = (rows.len() + self.extra()).saturating_sub(1);
        let to = match self.at(&rows) {
            None => 0,
            Some(at) if down => (at + 1).min(last),
            Some(at) => at.saturating_sub(1),
        };
        self.select(to, window, cx);
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settle(cx) {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar nas notas"));
        cx.subscribe_in(&input, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::Change) {
                let rows = this.rows(cx);
                if this.at(&rows).is_none() {
                    let first = rows.first().map(|i| this.notes[*i].clone());
                    this.show(first, window, cx);
                }
                this.reveal(cx);
                cx.notify();
            }
        })
        .detach();
        input.focus_handle(cx).focus(window, cx);
        self.finding = Some(input);
        self.writing = false;
        self.welcome = false;
        cx.emit(Changed);
        cx.notify();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settle(cx) {
            return;
        }
        let Some(path) = self.open.clone() else {
            return self.leave(window, cx);
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!(
                "Mandar a nota \u{201c}{}\u{201d} para a Lixeira?",
                self.title(cx)
            ),
            None,
            &["Cancelar", "Mandar para a Lixeira"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let job = cx.background_spawn({
                let path = path.clone();
                async move { trash(&path) }
            });
            let result = job.await;
            this.update_in(cx, |this, window, cx| match result {
                Err(e) => cx.emit(Say(format!("Não apaguei: {e}"))),
                Ok(()) => this.gone(&path, window, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Esta nota foi apagada: mostra a seguinte.
    fn gone(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.version += 1;
        let at = self.notes.iter().position(|n| n.path == path);
        self.notes.retain(|n| n.path != path);
        if self.open.as_deref() == Some(path) {
            let last = self.notes.len().saturating_sub(1);
            let next = self.notes.get(at.unwrap_or(0).min(last)).cloned();
            self.show(next, window, cx);
        }
        cx.notify();
    }

    fn change(
        &mut self,
        what: impl Fn(&str, std::ops::Range<usize>) -> Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.update(cx, |s, cx| {
            let edit = what(&s.value(), s.selected_range());
            s.replace_ranges(vec![(edit.range, edit.text)], window, cx);
            s.set_selected_range(edit.cursor..edit.cursor, cx);
        });
    }

    /// Soltou o botão do mouse: copia o que ficou selecionado, como no editor.
    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.selecting) || config::get().copiar_ao_selecionar != "tudo" {
            return;
        }
        let text = self.editor.read(cx).selected_value();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
    }

    fn render_list(&self, rows: Vec<usize>, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let at = self.at(&rows);
        let extra = self.extra();
        let total = rows.len() + extra;
        if total == 0 {
            let text = match self.finding {
                Some(_) => "Nada assim.",
                None => "Nenhuma nota. n começa uma.",
            };
            let p = theme::palette();
            return div()
                .p_2()
                .text_color(theme::c(p.overlay0))
                .child(text)
                .into_any_element();
        }
        let line = cx.processor(
            move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let p = theme::palette();
                range
                    .filter_map(|i| {
                        let note = match i.checked_sub(extra) {
                            Some(i) => Some(this.notes.get(*rows.get(i)?)?),
                            None => None,
                        };
                        let (title, when, more) = match note {
                            Some(n) => (
                                notes::title(&n.text),
                                notes::ago(n.changed),
                                notes::preview(&n.text),
                            ),
                            None => (this.title(cx), "agora".into(), String::new()),
                        };
                        let row = div()
                            .id(i)
                            .h(px(46.0))
                            .w_full()
                            .px_2()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .rounded(theme::small_radius())
                            .when(Some(i) == at, |d| {
                                d.bg(theme::c(if focused { p.surface1 } else { p.surface0 }))
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.select(i, window, cx);
                                    this.write(window, cx);
                                }),
                            )
                            .child(div().truncate().child(title))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .text_size(px(12.0))
                                    .text_color(theme::c(p.overlay0))
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_color(theme::c(p.yellow))
                                            .child(when),
                                    )
                                    .child(div().min_w_0().truncate().child(more)),
                            );
                        Some(row)
                    })
                    .collect::<Vec<_>>()
            },
        );
        uniform_list("notas", total, line)
            .size_full()
            .track_scroll(&self.scroll)
            .into_any_element()
    }

    fn render_welcome(&self, window: &Window) -> AnyElement {
        let p = theme::palette();
        let about = match self.notes.len() {
            0 => "Para anotar ao lado e ir programando.".into(),
            1 => "1 nota guardada.".into(),
            n => format!("{n} notas guardadas."),
        };
        let any = !self.notes.is_empty();
        let banner = Banner {
            name: "LANOTES",
            colors: (p.yellow, p.peach),
            about: about.into(),
            foot: if any { "↑↓ escolhe uma nota" } else { "" }.into(),
        };
        let click = move |i: usize, window: &mut Window, cx: &mut App| {
            if let Some(row) = first_steps(any).into_iter().nth(i) {
                window.dispatch_action(row.action, cx);
            }
        };
        let scroll = ScrollHandle::new();
        welcome::card(&banner, &first_steps(any), None, &scroll, window, click).into_any_element()
    }

    fn render_note(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .key_context("NoteText")
            .size_full()
            .on_action(cx.listener(|this, _: &Leave, window, cx| this.leave(window, cx)))
            .on_action(
                cx.listener(|this, _: &NewLine, window, cx| {
                    this.change(text::new_line, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Check, window, cx| {
                this.change(|text, at| text::check(text, at.end), window, cx)
            }))
            .capture_any_mouse_down(cx.listener(|this, e: &gpui::MouseDownEvent, _, _| {
                this.selecting = e.button == MouseButton::Left
            }))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.copy_selection(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.copy_selection(cx)),
            )
            .child(
                Editor::new(&self.editor)
                    .appearance(false)
                    .bordered(false)
                    .p(px(0.0))
                    .h(relative(1.0)),
            )
            .into_any_element()
    }

    /// Mede o tile. Se passou a caber (ou não) a lista ao lado, desenha de novo.
    fn measure(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (wide, this) = (self.wide.clone(), cx.entity_id());
        canvas(
            move |bounds, window, cx| {
                let now = f32::from(bounds.size.width) >= WIDE;
                if wide.replace(now) != now {
                    window.on_next_frame(move |_, cx| cx.notify(this));
                    let _ = cx;
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    #[cfg(feature = "test-support")]
    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }
}

impl Focusable for NotesView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.finding {
            Some(find) => find.focus_handle(cx),
            None if self.writing => self.editor.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for NotesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let wide = self.wide.get();
        let focused = self.focus.is_focused(window) || self.finding.is_some();
        let find = self.finding.as_ref().map(|input| {
            div()
                .key_context("NoteFind")
                .flex_none()
                .pb_1()
                .child(Input::new(input).small())
        });
        // contexto só na lista: na busca, as letras são texto
        let list = (wide || !self.writing && !self.welcome).then(|| {
            div().size_full().flex().flex_col().children(find).child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_list(self.rows(cx), focused, cx)),
            )
        });
        let side = (wide || self.writing || self.welcome).then(|| {
            if self.welcome {
                self.render_welcome(window)
            } else if self.has_note() || self.writing {
                self.render_note(cx)
            } else {
                div().into_any_element()
            }
        });
        let both = list.is_some() && side.is_some();
        div()
            .size_full()
            .relative()
            .child(self.measure(cx))
            .on_action(cx.listener(|this, _: &Up, window, cx| this.step(false, window, cx)))
            .on_action(cx.listener(|this, _: &Down, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &Write, window, cx| this.write(window, cx)))
            .on_action(cx.listener(|this, _: &New, window, cx| this.new_note(window, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.find(window, cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| this.delete(window, cx)))
            .on_action(cx.listener(|this, _: &Leave, window, cx| this.leave(window, cx)))
            .child(
                div()
                    .size_full()
                    .flex()
                    .gap_2()
                    .children(list.map(|list| {
                        div()
                            .h_full()
                            .when(both, |d| d.w(relative(0.36)).flex_none())
                            .when(!both, |d| d.w_full())
                            .child(list)
                    }))
                    .children(side.map(|side| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when(both, |d| {
                                d.pl_2().border_l_1().border_color(theme::c(p.surface0))
                            })
                            .child(side)
                    })),
            )
            // recebe as teclas da lista, inclusive quando só as boas-vindas aparecem
            .child(
                div()
                    .key_context("Notes")
                    .track_focus(&self.focus)
                    .absolute(),
            )
    }
}
