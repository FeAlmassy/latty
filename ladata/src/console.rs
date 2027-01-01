//! Tile de SQL: os comandos em cima, o resultado embaixo. O texto é um arquivo `.sql` comum;
//! o banco que ele usa fica escrito na primeira linha.

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Task,
    Window, div, prelude::*, px, relative,
};
use gpui_component::input::{Editor, EditorState, InputEvent, Position, RopeExt, TabSize};
use latty_base::{
    Tip,
    picker::{Item, Picker, PickerEvent},
    theme,
};

use crate::{
    db::{Control, Guard, STOPPED},
    sql::{self, Done, Known, Session, Setup},
    table::{Kind, Table},
    value,
    view::{DataView, OpenSql},
};

gpui::actions!(
    sql,
    [
        Run, RunAll, Banks, Tables, Examples, Export, Unlock, ToResult
    ]
);

/// Um aviso para a pessoa.
pub struct Say(pub String);

/// Onde ficam as cópias dos bancos, feitas antes de liberar mudanças.
pub struct Copies(pub PathBuf);
impl gpui::Global for Copies {}

/// De onde a pessoa veio, quando pediu SQL numa tabela.
#[derive(Clone)]
pub struct From {
    pub path: PathBuf,
    pub sheet: usize,
    /// A tabela, se o arquivo for um banco.
    pub table: Option<String>,
}

enum Note {
    None,
    Good(String),
    Bad(String),
}

struct Job {
    _task: Task<()>,
    _guard: Guard,
}

pub struct SqlView {
    path: PathBuf,
    state: Entity<EditorState>,
    /// O que está no disco.
    saved: String,
    crlf: bool,
    dirty: bool,
    conflict: bool,
    mtime: Option<SystemTime>,
    /// A planilha de onde a pessoa veio.
    sheet: Option<(PathBuf, usize)>,
    /// Pode mudar o banco. Nunca fica guardado: cada vez que abre, está protegido.
    writing: bool,
    session: Option<(Setup, Arc<Session>)>,
    running: Option<Job>,
    note: Note,
    result: Option<Entity<DataView>>,
    /// O teclado está no resultado, e não no texto.
    below: bool,
    picker: Option<Entity<Picker>>,
}

impl EventEmitter<Say> for SqlView {}

impl Focusable for SqlView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match (&self.picker, &self.result) {
            (Some(picker), _) => picker.focus_handle(cx),
            (None, Some(result)) if self.below => result.focus_handle(cx),
            _ => self.state.focus_handle(cx),
        }
    }
}

pub fn tips() -> Vec<Tip> {
    vec![
        Tip::run("F5", "rodar o comando do cursor", Run),
        Tip::run("Shift F5", "rodar todos", RunAll),
        Tip::run("F4", "exemplos prontos com os seus dados", Examples),
        Tip::run("F3", "tabelas e colunas que existem", Tables),
        Tip::run("F2", "escolher o banco", Banks),
        Tip::run("Esc", "ir para o resultado, ou parar", ToResult),
        Tip::show("s", "no resultado: voltar ao comando"),
        Tip::run("F6", "guardar o resultado como CSV", Export),
        Tip::run("F9", "liberar ou proteger o banco", Unlock),
    ]
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// O texto, e se as linhas terminam como no Windows.
fn read(path: &Path) -> io::Result<(String, bool)> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8(bytes).unwrap_or_else(|e| {
        encoding_rs::WINDOWS_1252
            .decode(e.as_bytes())
            .0
            .into_owned()
    });
    let crlf = text.contains("\r\n");
    Ok((text.replace("\r\n", "\n"), crlf))
}

fn hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "texto",
        Kind::Number => "número",
        Kind::Date => "data",
    }
}

impl SqlView {
    /// Abre um `.sql`, que pode ainda não existir: nasce ao salvar.
    pub fn open(
        path: PathBuf,
        from: Option<From>,
        window: &mut Window,
        cx: &mut App,
    ) -> io::Result<Entity<Self>> {
        let (mut text, crlf) = match read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (String::new(), false),
            r => r?,
        };
        let begun = text.trim().is_empty() && from.is_some();
        let mut sheet = None;
        if let Some(from) = from {
            let table = from.table.clone().unwrap_or_else(|| {
                let stem = from.path.file_stem().unwrap_or_default();
                sql::plain_name(&stem.to_string_lossy())
            });
            if begun {
                let bank = from.table.as_ref().and(from.path.file_name());
                let bank = bank.map(|n| n.to_string_lossy().into_owned());
                text = sql::with_bank(&sql::starter(&table), bank.as_deref());
            }
            if from.table.is_none() {
                sheet = Some((from.path, from.sheet));
            }
        }
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("sql")
                .line_number(true)
                .folding(false)
                .searchable(true)
                .soft_wrap(true)
                .scroll_beyond_last_line(Some(0))
                .tab_size(TabSize {
                    tab_size: 2,
                    hard_tabs: false,
                })
                .placeholder(
                    "Escreva um comando, ou aperte F4 para ver exemplos com os seus dados.",
                )
                .default_value(text.clone())
        });
        Ok(cx.new(|cx| {
            cx.subscribe(&state, |this: &mut Self, _, e: &InputEvent, cx| match e {
                InputEvent::Change => this.edited(cx),
                // clicaram no texto
                InputEvent::Focus if this.below => {
                    this.below = false;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
            // o Claude pode escrever os comandos com o arquivo aberto
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    let wait = Duration::from_millis(700);
                    cx.background_executor().timer(wait).await;
                    let look = this.update_in(cx, |this, window, cx| this.look(window, cx));
                    if look.is_err() {
                        break;
                    }
                }
            })
            .detach();
            let mut this = Self {
                mtime: mtime(&path),
                path,
                state,
                saved: text,
                crlf,
                dirty: false,
                conflict: false,
                sheet,
                writing: false,
                session: None,
                running: None,
                note: Note::None,
                result: None,
                below: false,
                picker: None,
            };
            if begun {
                // já mostra alguma coisa: é só uma consulta, e foi o latty que escreveu
                this.run(true, window, cx);
            }
            this
        }))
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

    pub fn tips(&self, cx: &App) -> Vec<Tip> {
        match &self.result {
            Some(result) if self.below => {
                let all = result.read(cx).tips().into_iter();
                let all = all.filter(|t| t.key != "s");
                [
                    Tip::show("s", "voltar ao comando"),
                    Tip::run("F6", "guardar como CSV", Export),
                ]
                .into_iter()
                .chain(all)
                .collect()
            }
            _ => tips(),
        }
    }

    pub fn text(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }

    /// O que a linha do meio diz: o erro, ou quantas linhas vieram.
    pub fn note(&self) -> &str {
        match &self.note {
            Note::None => "",
            Note::Good(text) | Note::Bad(text) => text,
        }
    }

    pub fn result(&self) -> Option<&Entity<DataView>> {
        self.result.as_ref()
    }

    /// "linha 3 de 20", com o teclado no resultado.
    pub fn place(&self, cx: &App) -> String {
        match &self.result {
            Some(result) if self.below => result.read(cx).place(),
            _ => {
                let at = self.state.read(cx).cursor_position();
                format!("{}:{}", at.line + 1, at.character + 1)
            }
        }
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        self.dirty = self.text(cx) != self.saved;
        cx.notify();
    }

    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            (self.saved, self.crlf) = (text.clone(), crlf);
            self.set_text(text, window, cx);
        }
        cx.notify();
    }

    /// Troca o texto sem tirar o teclado de onde está.
    fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let focused = window.focused(cx);
        self.state.update(cx, |s, cx| {
            let at = s.cursor_position();
            s.replace_all(text, window, cx);
            s.set_cursor_position(at, window, cx);
        });
        if let Some(focused) = focused {
            focused.focus(window, cx);
        }
        self.edited(cx);
    }

    pub fn changed_on_disk(&self) -> bool {
        match read(&self.path) {
            Ok((text, _)) => text != self.saved && mtime(&self.path).is_some(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(_) => true,
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        let text = self.text(cx);
        let bytes = match self.crlf {
            true => text.replace('\n', "\r\n"),
            false => text.clone(),
        };
        std::fs::write(&self.path, bytes)?;
        self.mtime = mtime(&self.path);
        self.saved = text;
        (self.dirty, self.conflict) = (false, false);
        cx.notify();
        Ok(())
    }

    /// O que os comandos usam agora.
    fn setup(&self, cx: &App) -> Setup {
        let folder = self.path.parent().unwrap_or(Path::new("/")).to_path_buf();
        let text = self.text(cx);
        Setup {
            bank: sql::bank(&text).map(|b| folder.join(b)),
            folder,
            writing: self.writing,
            sheet: self.sheet.clone(),
            copies: cx.try_global::<Copies>().map(|c| c.0.clone()),
        }
    }

    /// Faz `work` fora da tela, com o banco aberto, e entrega o resultado a `done`.
    fn job<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Session, &Control) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let setup = self.setup(cx);
        let kept = self.session.take().filter(|s| s.0 == setup);
        let control = Control::default();
        let guard = Guard(control.clone());
        let work = cx.background_spawn(async move {
            let session = match kept {
                Some((_, session)) => session,
                None => Arc::new(Session::open(&setup, &control)?),
            };
            let done = work(&session, &control);
            Ok::<_, String>((setup, session, done))
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let found = work.await;
            this.update_in(cx, |this, window, cx| {
                this.running = None;
                let found = match found {
                    Ok((setup, session, found)) => {
                        this.session = Some((setup, session));
                        found
                    }
                    Err(e) => Err(sql::explain(&e)),
                };
                done(this, found, window, cx);
                cx.notify();
            })
            .ok();
        });
        self.running = Some(Job {
            _task: task,
            _guard: guard,
        });
        cx.notify();
    }

    fn run(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let state = self.state.read(cx);
        let (text, chosen) = (state.value(), state.selected_value());
        let cursor = state.text().position_to_offset(&state.cursor_position());
        let commands: Vec<String> = if !chosen.trim().is_empty() && !all {
            let all = sql::split(&chosen).into_iter();
            all.map(|r| chosen[r].to_string()).collect()
        } else if all {
            let all = sql::split(&text).into_iter();
            all.map(|r| text[r].to_string()).collect()
        } else {
            let one = sql::at(&text, cursor).into_iter();
            one.map(|r| text[r].to_string()).collect()
        };
        if commands.is_empty() {
            self.note = Note::Bad("Não há comando para rodar. F4 mostra exemplos prontos.".into());
            return cx.notify();
        }
        self.note = Note::None;
        self.job(
            window,
            cx,
            move |session, control| session.run(&commands, control),
            |this, done, window, cx| match done {
                Ok((done, took)) => this.show(done, took, window, cx),
                Err(e) if e == STOPPED => this.note = Note::Bad("Parei.".into()),
                // o resultado de antes continua ali, para comparar
                Err(e) => this.note = Note::Bad(e),
            },
        );
    }

    fn show(&mut self, done: Done, took: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let took = match took.as_secs_f64() {
            s if s < 0.01 => "na hora".to_string(),
            s => format!("{} s", value::show((s * 100.0).round() / 100.0)),
        };
        let lines = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{} {many}", value::show(n as f64)),
        };
        match done {
            Done::Rows { table, cut } => {
                let count = lines(table.rows, "linha", "linhas");
                self.note = Note::Good(match cut {
                    true => format!("só as primeiras {count}, {took}. Use WHERE ou LIMIT"),
                    false => format!("{count}, {took}"),
                });
                self.show_table(*table, window, cx);
            }
            Done::Changed(0) => self.note = Note::Good(format!("Feito, {took}")),
            Done::Changed(n) => {
                let count = lines(n, "linha mudou", "linhas mudaram");
                self.note = Note::Good(format!("{count}, {took}"));
            }
        }
    }

    fn show_table(&mut self, table: Table, window: &mut Window, cx: &mut Context<Self>) {
        let view = DataView::result(table, cx);
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&view, window, |this, _, _: &OpenSql, window, cx| {
            this.go_text(window, cx)
        })
        .detach();
        // o resultado novo toma o lugar do antigo, com o teclado se ele estava lá
        let inside = self.below && self.focus_handle(cx).contains_focused(window, cx);
        self.result = Some(view);
        if inside {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn go_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.below = false;
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Esc: para o que está rodando; senão, vai para o resultado.
    fn go_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.take().is_some() {
            self.note = Note::Bad("Parei.".into());
        } else if self.result.is_some() {
            self.below = true;
            self.focus_handle(cx).focus(window, cx);
        } else {
            // o do próprio editor: fechar a busca, soltar a seleção
            cx.propagate();
        }
        cx.notify();
    }

    fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let Some(bank) = self.setup(cx).bank else {
            self.note = Note::Good(
                "Sem banco escolhido não há o que proteger: nada do que você roda aqui fica guardado."
                    .into(),
            );
            return cx.notify();
        };
        self.writing = !self.writing;
        // o banco é reaberto do outro jeito, e ninguém pode estar com ele
        (self.session, self.result, self.below) = (None, None, false);
        self.focus_handle(cx).focus(window, cx);
        let name = bank.file_name().unwrap_or_default().display().to_string();
        let kept = cx.has_global::<Copies>();
        self.job(
            window,
            cx,
            |_, _| Ok(()),
            move |this, done, _, _| {
                this.note = match (done, this.writing) {
                    (Ok(()), true) if kept => Note::Good(format!(
                        "Liberado: os comandos agora mudam {name}. Guardei uma cópia de como estava."
                    )),
                    (Ok(()), true) => {
                        Note::Good(format!("Liberado: os comandos agora mudam {name}."))
                    }
                    (Ok(()), false) => Note::Good(format!("Protegido: {name} só pode ser lido.")),
                    (Err(e), _) => {
                        this.writing = false;
                        Note::Bad(e)
                    }
                }
            },
        );
    }

    fn pick(
        &mut self,
        title: &str,
        items: Vec<Item>,
        empty: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        chosen: impl Fn(&mut Self, usize, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let picker = Picker::open(title.to_string(), items, empty.to_string(), window, cx);
        cx.subscribe_in(
            &picker,
            window,
            move |this, _, e: &PickerEvent, window, cx| {
                let picked = match e {
                    PickerEvent::Moved(_) | PickerEvent::Query(_) => return,
                    PickerEvent::Picked(i) => Some(*i),
                    PickerEvent::Canceled => None,
                };
                this.picker = None;
                this.go_text(window, cx);
                if let Some(i) = picked {
                    chosen(this, i, window, cx);
                }
            },
        )
        .detach();
        self.picker = Some(picker);
        cx.notify();
    }

    fn banks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setup = self.setup(cx);
        let name = |p: &Path| p.file_name().unwrap_or_default().display().to_string();
        let found = sql::banks(&setup.folder);
        let now = |is: bool| if is { "em uso" } else { "" };
        let mut items = vec![Item::new(
            "Nenhum: só as planilhas desta pasta",
            now(setup.bank.is_none()),
        )];
        for bank in &found {
            items.push(Item::new(
                name(bank),
                now(setup.bank.as_ref() == Some(bank)),
            ));
        }
        // um nome que ainda não existe
        let stem = self
            .path
            .file_stem()
            .unwrap_or_default()
            .display()
            .to_string();
        let names = std::iter::once(format!("{stem}.duckdb"));
        let mut names = names.chain((2..).map(|n| format!("{stem}-{n}.duckdb")));
        let new = names.find(|n| !setup.folder.join(n).exists());
        let new = new.unwrap_or_else(|| "banco.duckdb".into());
        items.push(Item::new(format!("Criar um banco vazio: {new}"), "novo"));
        self.pick(
            "Que banco estes comandos usam?",
            items,
            "Nenhum banco assim nesta pasta.",
            window,
            cx,
            move |this, i, window, cx| {
                let bank = match i.checked_sub(1) {
                    None => None,
                    Some(i) if i < found.len() => Some(name(&found[i])),
                    Some(_) => {
                        if let Err(e) = sql::create(&setup.folder.join(&new)) {
                            this.note = Note::Bad(format!("Não consegui criar {new}: {e}"));
                            return cx.notify();
                        }
                        Some(new.clone())
                    }
                };
                // um banco vazio não serve para nada se não puder mudar
                this.writing = i > found.len();
                let text = sql::with_bank(&this.text(cx), bank.as_deref());
                this.set_text(text, window, cx);
                (this.session, this.result) = (None, None);
                this.note = Note::Good(match &bank {
                    Some(bank) if this.writing => {
                        format!("Criei {bank}. Ele já pode ser mudado; F4 mostra exemplos.")
                    }
                    Some(bank) => format!("Usando {bank}, só para leitura. F3 mostra as tabelas."),
                    None => "Usando as planilhas desta pasta. F3 mostra quais.".into(),
                });
                cx.notify();
            },
        );
    }

    /// Descobre as tabelas e segue com elas.
    fn with_known(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<Known>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.running.is_some() {
            return;
        }
        self.job(
            window,
            cx,
            |session, control| session.known(true, control),
            move |this, known, window, cx| match known {
                Ok(known) => then(this, known, window, cx),
                Err(e) => this.note = Note::Bad(e),
            },
        );
    }

    fn tables(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_known(window, cx, |this, known, window, cx| {
            let (mut items, mut texts) = (Vec::new(), Vec::new());
            for table in &known {
                let file = table.file.as_ref().and_then(|f| f.file_name());
                let place = file.map_or("no banco".into(), |f| f.display().to_string());
                items.push(Item::new(format!("\u{f0ce} {}", table.name), place));
                texts.push(sql::written(&table.name));
                for (column, kind) in &table.columns {
                    items.push(Item::new(
                        format!("    {column}"),
                        format!("{} · {}", hint(*kind), table.name),
                    ));
                    texts.push(sql::written(column));
                }
            }
            this.pick(
                "Tabelas e colunas: Enter escreve o nome no comando",
                items,
                "Nenhuma tabela. Ponha uma planilha nesta pasta, ou escolha um banco com F2.",
                window,
                cx,
                move |this, i, window, cx| {
                    let text = texts[i].clone();
                    this.state.update(cx, |s, cx| s.replace(text, window, cx));
                    this.edited(cx);
                },
            );
        });
    }

    fn examples(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_known(window, cx, |this, known, window, cx| {
            let state = this.state.read(cx);
            let text = state.value();
            let cursor = state.text().position_to_offset(&state.cursor_position());
            let here = sql::at(&text, cursor).map_or("", |r| &text[r]);
            let all = match sql::about(here, &known) {
                Some(table) => sql::examples(table, &known),
                None => sql::first_steps(),
            };
            let items = all.iter().map(|e| {
                let line = e.sql.lines().filter(|l| !l.starts_with("--"));
                let line: String = line
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(48)
                    .collect();
                Item::new(e.title.clone(), line)
            });
            this.pick(
                "Exemplos: Enter escreve no fim do arquivo e roda",
                items.collect(),
                "Nenhum exemplo assim.",
                window,
                cx,
                move |this, i, window, cx| this.add(&all[i].sql, window, cx),
            );
        });
    }

    /// Escreve um comando no fim do arquivo, e roda.
    fn add(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.text(cx);
        let old = old.trim_end();
        // sem o `;`, os dois virariam um comando só
        let open = sql::split(old)
            .last()
            .is_some_and(|r| !old[r.end..].contains(';'));
        let before = match (old.is_empty(), open) {
            (true, _) => String::new(),
            // numa linha própria: a última pode terminar num comentário
            (false, true) => format!("{old}\n;\n\n"),
            (false, false) => format!("{old}\n\n"),
        };
        let line = before.matches('\n').count() as u32 + 1;
        let text = before + command;
        self.state.update(cx, |s, cx| {
            s.replace_all(text, window, cx);
            s.set_cursor_position(Position::new(line, 0), window, cx);
        });
        self.edited(cx);
        self.run(false, window, cx);
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let table = self
            .result
            .as_ref()
            .and_then(|r| r.read(cx).whole().cloned());
        let Some(table) = table else {
            self.note = Note::Bad("Ainda não há resultado para guardar. F5 roda o comando.".into());
            return cx.notify();
        };
        if self.running.is_some() {
            return;
        }
        let near = self.path.clone();
        self.job(
            window,
            cx,
            move |_, control| sql::export(&table, &near, control),
            |this, done, _, _| {
                this.note = match done {
                    Ok(to) => {
                        let name = to.file_name().unwrap_or_default().display().to_string();
                        Note::Good(format!("Guardei em {name}, nesta pasta."))
                    }
                    Err(e) => Note::Bad(format!("Não consegui guardar: {e}")),
                }
            },
        );
    }

    fn render_head(&self, cx: &App) -> Div {
        let p = theme::palette();
        let bank = self.setup(cx).bank;
        let (text, color) = match &bank {
            None => ("planilhas desta pasta".to_string(), p.subtext),
            Some(bank) => {
                let name = bank.file_name().unwrap_or_default().display();
                match self.writing {
                    true => (format!("\u{f09c} {name}: pode mudar"), p.red),
                    false => (format!("\u{f023} {name}: só leitura"), p.green),
                }
            }
        };
        div()
            .flex_none()
            .flex()
            .gap_3()
            .px_2()
            .pb_1()
            .overflow_hidden()
            .text_size(px(13.0))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::c(color))
                    .child(text),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::c(p.overlay0))
                    .child("F5 roda · F4 exemplos · F3 tabelas · F2 banco"),
            )
    }

    fn render_note(&self) -> Option<Div> {
        let p = theme::palette();
        let (text, color) = match (&self.note, self.running.is_some()) {
            (_, true) => ("Rodando\u{2026} Esc para".to_string(), p.overlay0),
            (Note::None, _) => return None,
            (Note::Good(text), _) => (text.clone(), p.green),
            (Note::Bad(text), _) => (text.clone(), p.red),
        };
        Some(
            div()
                .flex_none()
                .px_2()
                .py_1()
                .text_size(px(13.0))
                .text_color(theme::c(color))
                .child(text),
        )
    }

    fn render_result(&self) -> Option<AnyElement> {
        let p = theme::palette();
        let result = self.result.clone()?;
        let edge = if self.below { p.blue } else { p.surface1 };
        Some(
            div()
                .flex_1()
                .min_h_0()
                .pt_1()
                .border_t_1()
                .border_color(theme::c(edge))
                .child(result)
                .into_any_element(),
        )
    }
}

impl Render for SqlView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let editor = div().min_h_0().w_full().child(
            Editor::new(&self.state)
                .appearance(false)
                .bordered(false)
                .p(px(0.0))
                .h(relative(1.0)),
        );
        let editor = match self.result {
            Some(_) => editor.flex_none().h(relative(0.38)),
            None => editor.flex_1(),
        };
        let tile = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .key_context("Sql")
            .text_size(theme::font_size());
        on!(tile,
            Run => |this, window, cx| this.run(false, window, cx),
            RunAll => |this, window, cx| this.run(true, window, cx),
            Banks => |this, window, cx| this.banks(window, cx),
            Tables => |this, window, cx| this.tables(window, cx),
            Examples => |this, window, cx| this.examples(window, cx),
            Export => |this, window, cx| this.export(window, cx),
            Unlock => |this, window, cx| this.unlock(window, cx),
            ToResult => |this, window, cx| this.go_result(window, cx),
        )
        .child(self.render_head(cx))
        .child(editor)
        .children(self.render_note())
        .children(self.render_result())
        .children(self.picker.clone().map(|picker| {
            div()
                .absolute()
                .inset_0()
                .pt(px(24.0))
                .flex()
                .justify_center()
                .items_start()
                .child(picker)
        }))
    }
}

/// O SQL desta tabela: o arquivo de comandos ao lado dela, com o mesmo nome.
pub fn beside(path: &Path) -> PathBuf {
    path.with_extension("sql")
}

/// Um arquivo que o latty abre com o SQL.
pub fn is(path: &Path) -> bool {
    sql::is(path)
}
