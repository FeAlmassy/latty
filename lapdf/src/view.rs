//! Tile de PDF: as páginas uma embaixo da outra. Só as que aparecem (e as vizinhas) são
//! desenhadas, em segundo plano, e saem da memória quando ficam para trás. As barras de cima e
//! de baixo ficam em `bars`.

mod bars;

use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    ImageSource, ObjectFit, RenderImage, ScrollEvent, Task, Window, canvas, div, img, prelude::*,
    px, relative,
};
use gpui_component::input::{InputEvent, InputState};
use latty_base::{Tip, theme};

use crate::{
    doc::Doc,
    memory::{self, Book, Folder},
    pages::{Column, Place},
};

gpui::actions!(
    lapdf,
    [
        Up,
        Down,
        Previous,
        Next,
        ScreenUp,
        ScreenDown,
        Top,
        Bottom,
        PanLeft,
        PanRight,
        GoTo,
        Mark,
        OnlyMarked,
        NextMark,
        PreviousMark,
        OpenHere,
        Leave,
        ZoomIn,
        ZoomOut,
        ZoomReset,
    ]
);

/// Um número apertado: começa a escrever a página.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = lapdf, no_json)]
pub struct Digit(pub u8);

/// Um aviso para a pessoa.
pub struct Say(pub String);

/// Largura de uma página sem zoom, se couber: mais que isto cansa de ler.
const WIDE: f32 = 900.0;
/// Espaço dos lados da página; à direita fica o trilho.
const SIDE: f32 = 14.0;
const STEP: f32 = 80.0;
const ZOOM: (f32, f32) = (0.3, 4.0);

enum Data {
    Loading,
    Failed(String),
    Ready(Arc<Doc>),
}

/// Uma página já desenhada, e a largura que foi pedida.
struct Drawn {
    width: u32,
    /// `None`: a página tem defeito.
    image: Option<Arc<RenderImage>>,
}

/// A página sendo escrita na barra de cima.
struct Typing {
    input: Entity<InputState>,
    /// O número que não existe no livro; vale até a pessoa mudar o texto.
    wrong: Option<String>,
}

pub struct PdfView {
    path: PathBuf,
    data: Data,
    mtime: Option<SystemTime>,
    /// Onde a pessoa está no livro. É o que fica guardado.
    place: Place,
    marks: BTreeSet<usize>,
    /// Vendo só as marcadas: onde está nelas. O lugar no livro não muda.
    marked: Option<Place>,
    zoom: f32,
    /// Quanto a página foi para o lado, quando não cabe.
    pan: f32,
    area: Rc<Cell<(f32, f32)>>,
    drawn: HashMap<usize, Drawn>,
    /// As páginas que fazem falta, da mais para a menos urgente, e a largura de cada uma.
    wanted: Vec<(usize, u32)>,
    drawing: Option<Task<()>>,
    saving: Option<Task<()>>,
    loading: Task<()>,
    typing: Option<Typing>,
    focus: FocusHandle,
}

impl EventEmitter<Say> for PdfView {}

impl Focusable for PdfView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.typing {
            Some(typing) => typing.input.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

pub fn tips() -> Vec<Tip> {
    vec![
        Tip::run("m", "marcar ou desmarcar a página", Mark),
        Tip::run("v", "só as marcadas, ou o livro todo", OnlyMarked),
        Tip::run("n", "próxima marcada", NextMark),
        Tip::run("b", "marcada anterior", PreviousMark),
        Tip::run("g", "ir para uma página (ou digite o número)", GoTo),
        Tip::run("Enter", "abrir a página marcada no livro", OpenHere),
        Tip::run("Esc", "voltar ao livro, onde estava", Leave),
        Tip::run("→", "próxima página", Next),
        Tip::run("←", "página anterior", Previous),
        Tip::show("↑ ↓", "rolar"),
        Tip::run("espaço", "descer uma tela (com Shift, sobe)", ScreenDown),
        Tip::run("=", "aumentar", ZoomIn),
        Tip::run("-", "diminuir", ZoomOut),
        Tip::run("0", "tamanho normal", ZoomReset),
        Tip::show("Shift ← →", "ir para o lado, com zoom"),
        Tip::run("Home", "começo", Top),
        Tip::run("End", "fim", Bottom),
    ]
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

impl PdfView {
    pub fn open(path: PathBuf, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut this = Self {
                path,
                data: Data::Loading,
                mtime: None,
                place: Place::default(),
                marks: BTreeSet::new(),
                marked: None,
                zoom: 1.0,
                pan: 0.0,
                area: Rc::new(Cell::new((700.0, 700.0))),
                drawn: HashMap::new(),
                wanted: Vec::new(),
                drawing: None,
                saving: None,
                loading: Task::ready(()),
                typing: None,
                focus: cx.focus_handle(),
            };
            this.load(cx);
            cx.on_release(|this: &mut Self, cx| {
                this.save_now(cx);
                this.forget(|_| false, cx);
            })
            .detach();
            cx.on_app_quit(|this: &mut Self, cx| {
                this.save_now(cx);
                async {}
            })
            .detach();
            // o PDF pode ser refeito com ele aberto (LaTeX, por exemplo)
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let look = this.update(cx, |this: &mut Self, cx| {
                        let now = mtime(&this.path);
                        if now.is_some() && now != this.mtime {
                            this.load(cx);
                        }
                    });
                    if look.is_err() {
                        break;
                    }
                }
            })
            .detach();
            this
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    fn doc(&self) -> Option<&Arc<Doc>> {
        match &self.data {
            Data::Ready(doc) => Some(doc),
            _ => None,
        }
    }

    /// "página 30 de 1059", para a barra de baixo.
    pub fn status(&self) -> String {
        let (Some(doc), Some(page)) = (self.doc(), self.page()) else {
            return String::new();
        };
        let mark = match self.marks.contains(&page) {
            true => "\u{f02e} ",
            false => "",
        };
        let marks = match self.marks.len() {
            0 => String::new(),
            1 => " · 1 marcada".into(),
            n => format!(" · {n} marcadas"),
        };
        format!("{mark}página {} de {}{marks}", page + 1, doc.sizes.len())
    }

    /// Vendo só as marcadas.
    pub fn only_marked(&self) -> bool {
        self.marked.is_some()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.mtime = mtime(&self.path);
        let path = self.path.clone();
        let folder = cx.try_global::<Folder>().map(|f| f.0.clone());
        let read = cx.background_spawn(async move {
            let doc = Doc::open(&path)?;
            let book = folder.and_then(|f| memory::load(&f, &doc.key, &path));
            Ok::<_, String>((doc, book))
        });
        self.loading = cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                match read {
                    Ok((doc, book)) => this.show(doc, book, cx),
                    // pego no meio de uma gravação: fica o de antes até mudar de novo
                    Err(_) if this.doc().is_some() => {}
                    Err(e) => this.data = Data::Failed(e),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show(&mut self, doc: Doc, book: Option<Book>, cx: &mut Context<Self>) {
        let first = self.doc().is_none();
        // só ao abrir: depois, o que está na tela é mais novo que o guardado
        if let Some(book) = book.filter(|_| first) {
            self.place = book.place;
            self.marks = book.marks;
            self.zoom = book.zoom.clamp(ZOOM.0, ZOOM.1);
        }
        let last = doc.sizes.len() - 1;
        self.marks.retain(|m| *m <= last);
        if self.place.page > last {
            self.place = Place::top(last);
        }
        if self.marks.is_empty() {
            self.marked = None;
        }
        self.drawing = None;
        self.forget(|_| false, cx);
        self.data = Data::Ready(Arc::new(doc));
    }

    /// Tira da memória as páginas que não interessam mais.
    fn forget(&mut self, keep: impl Fn(usize) -> bool, cx: &mut App) {
        self.drawn.retain(|page, drawn| {
            let keep = keep(*page);
            if !keep && let Some(image) = drawn.image.take() {
                cx.drop_image(image, None);
            }
            keep
        });
    }

    /// Largura da página na tela.
    fn width(&self) -> f32 {
        ((self.area.get().0 - SIDE * 2.0).clamp(80.0, WIDE) * self.zoom).round()
    }

    /// Faz uma conta com as páginas à mostra.
    fn column<T>(&self, work: impl FnOnce(&Column) -> T) -> Option<T> {
        let doc = self.doc()?;
        let width = self.width();
        let height = |page: usize| {
            let (w, h) = doc.sizes[page];
            (width * h / w).round()
        };
        let shown: Vec<usize> = match self.marked {
            Some(_) => self.marks.iter().copied().collect(),
            None => (0..doc.sizes.len()).collect(),
        };
        (!shown.is_empty()).then(|| {
            work(&Column {
                shown: &shown,
                height: &height,
                screen: self.area.get().1,
            })
        })
    }

    fn at(&self) -> Place {
        self.marked.unwrap_or(self.place)
    }

    /// A página que está sendo lida, a partir de 0.
    pub fn page(&self) -> Option<usize> {
        self.column(|c| c.current(self.at()))
    }

    fn go(&mut self, to: Option<Place>, cx: &mut Context<Self>) {
        let Some(to) = to else { return };
        match &mut self.marked {
            Some(at) => *at = to,
            None => {
                self.place = to;
                self.save_soon(cx);
            }
        }
        cx.notify();
    }

    fn scroll(&mut self, by: f32, cx: &mut Context<Self>) {
        self.go(self.column(|c| c.scroll(self.at(), by)), cx);
    }

    fn screen(&mut self, by: f32, cx: &mut Context<Self>) {
        // sobra um pedaço da tela anterior, para não perder a linha
        self.scroll(by * (self.area.get().1 * 0.9), cx);
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.go(self.column(|c| c.step(self.at(), by)), cx);
    }

    fn zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(ZOOM.0, ZOOM.1);
        self.pan(0.0, cx);
        self.save_soon(cx);
    }

    fn pan(&mut self, by: f32, cx: &mut Context<Self>) {
        let spare = (self.width() + SIDE * 2.0 - self.area.get().0).max(0.0) / 2.0;
        self.pan = (self.pan + by).clamp(-spare, spare);
        cx.notify();
    }

    /// Guarda o lugar quando a pessoa parar de rolar.
    fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.saving = Some(cx.spawn(async move |this, cx| {
            let wait = Duration::from_millis(400);
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.save_now(cx)).ok();
        }));
    }

    /// Guarda o lugar, se ele mudou. Se não der, tenta de novo na próxima vez.
    fn save_now(&mut self, cx: &App) {
        if self.saving.take().is_some() {
            let (place, zoom) = (self.place, self.zoom);
            self.write(cx, |b| (b.place, b.zoom) = (place, zoom)).ok();
        }
    }

    /// Muda o que está guardado. `None`: nada é guardado (nos testes).
    fn write(&self, cx: &App, change: impl FnOnce(&mut Book)) -> std::io::Result<Option<Book>> {
        let (Some(doc), Some(Folder(folder))) = (self.doc(), cx.try_global::<Folder>()) else {
            return Ok(None);
        };
        let now = Book {
            path: self.path.clone(),
            place: self.place,
            zoom: self.zoom,
            marks: self.marks.clone(),
        };
        memory::change(folder, &doc.key, &now, change).map(Some)
    }

    fn mark(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some(last) = self.doc().map(|d| d.sizes.len() - 1) else {
            return;
        };
        let add = !self.marks.contains(&page);
        let set = move |marks: &mut BTreeSet<usize>| match add {
            true => marks.insert(page),
            false => marks.remove(&page),
        };
        match self.write(cx, |b| _ = set(&mut b.marks)) {
            // vem junto o que outra janela tenha marcado
            Ok(Some(book)) => {
                self.marks = book.marks;
                self.marks.retain(|m| *m <= last);
            }
            Ok(None) => _ = set(&mut self.marks),
            Err(e) => {
                return cx.emit(Say(format!("Não consegui guardar a marca: {e}")));
            }
        }
        if self.marks.is_empty() {
            self.marked = None;
        }
        cx.notify();
    }

    fn only(&mut self, cx: &mut Context<Self>) {
        if self.marked.take().is_none() {
            let Some(page) = self.page() else { return };
            if self.marks.is_empty() {
                return cx.emit(Say("Nenhuma página marcada. Aperte m para marcar".into()));
            }
            // começa na marcada mais perto daqui para a frente
            self.marked = Some(Place::top(page));
            self.marked = self.column(|c| c.scroll(Place::top(page), 0.0));
        }
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    /// Das marcadas, vai para a mesma página no livro.
    fn open_here(&mut self, cx: &mut Context<Self>) {
        if let (Some(_), Some(page)) = (self.marked, self.page()) {
            self.marked = None;
            self.go(Some(Place::top(page)), cx);
        }
    }

    fn next_mark(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(page) = self.page() else { return };
        let found = match forward {
            true => self.marks.range(page + 1..).next(),
            false => self.marks.range(..page).next_back(),
        };
        match found {
            Some(page) => self.go(Some(Place::top(*page)), cx),
            None => cx.emit(Say("Não há mais páginas marcadas para este lado".into())),
        }
    }

    /// Abre o campo da página. Sem um número, vem a página atual, já selecionada.
    fn type_page(&mut self, digit: Option<u8>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.page() else { return };
        let text = digit.map_or(page + 1, usize::from).to_string();
        let input = cx.new(|cx| {
            let number =
                |t: &str, _: &mut App| t.len() <= 6 && t.bytes().all(|b| b.is_ascii_digit());
            InputState::new(window, cx)
                .default_value(text.clone())
                .validate(number)
        });
        input.update(cx, |input, cx| match digit {
            Some(_) => input.set_selected_range(text.len()..text.len(), cx),
            None => input.select_all(window, cx),
        });
        input.focus_handle(cx).focus(window, cx);
        cx.subscribe_in(&input, window, |this, input, e: &InputEvent, window, cx| {
            // um campo que já fechou não manda mais
            if this.typing.as_ref().is_none_or(|t| t.input != *input) {
                return;
            }
            match e {
                InputEvent::PressEnter { .. } => this.go_typed(window, cx),
                InputEvent::Change => cx.notify(),
                // clicaram em outro lugar; trocar de programa não conta
                InputEvent::Blur if window.is_window_active() => {
                    this.typing = None;
                    cx.notify();
                }
                _ => {}
            }
        })
        .detach();
        self.typing = Some(Typing { input, wrong: None });
        cx.notify();
    }

    fn go_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.doc().map_or(0, |d| d.sizes.len());
        let Some(typing) = &mut self.typing else {
            return;
        };
        let text = typing.input.read(cx).value().trim().to_string();
        match text.parse::<usize>() {
            Ok(page) if (1..=last).contains(&page) => {
                // o pedido é do livro, mesmo vindo das marcadas
                self.marked = None;
                self.go(Some(Place::top(page - 1)), cx);
            }
            _ if text.is_empty() => {}
            _ => {
                typing.wrong = Some(text);
                let input = typing.input.clone();
                input.update(cx, |input, cx| input.select_all(window, cx));
                return cx.notify();
            }
        }
        self.stop_typing(window, cx);
    }

    /// O que está escrito é uma página que não existe.
    pub fn wrong_page(&self, cx: &App) -> bool {
        let wrong = |t: &Typing| t.wrong.as_deref() == Some(t.input.read(cx).value().trim());
        self.typing.as_ref().is_some_and(wrong)
    }

    fn stop_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Anota quais páginas fazem falta, e começa a desenhar.
    fn want(&mut self, seen: &[(usize, f32)], scale: f32, cx: &mut Context<Self>) {
        let width = (self.width() * scale).round() as u32;
        let around = self.column(|c| {
            let first = c.index(seen[0].0);
            let after = c.shown.get(first + seen.len()).copied();
            let before = first.checked_sub(1).map(|i| c.shown[i]);
            after.into_iter().chain(before).collect::<Vec<_>>()
        });
        let pages = seen.iter().map(|(page, _)| *page);
        let pages: Vec<usize> = pages.chain(around.unwrap_or_default()).collect();
        self.forget(|page| pages.contains(&page), cx);
        self.wanted = pages.into_iter().map(|page| (page, width)).collect();
        if self.drawing.is_none() {
            self.draw_next(cx);
        }
    }

    /// Uma de cada vez: rolando depressa, as que já passaram nem começam.
    fn draw_next(&mut self, cx: &mut Context<Self>) {
        let missing =
            |(page, width): &&(usize, u32)| self.drawn.get(page).is_none_or(|d| d.width != *width);
        let next = self.wanted.iter().find(missing).copied();
        let (Some((page, width)), Some(doc)) = (next, self.doc().cloned()) else {
            self.drawing = None;
            return;
        };
        let draw = cx.background_spawn(async move { doc.draw(page, width as f32) });
        self.drawing = Some(cx.spawn(async move |this, cx| {
            let image = draw.await;
            this.update(cx, |this, cx| {
                let new = Drawn { width, image };
                if let Some(old) = this.drawn.insert(page, new).and_then(|d| d.image) {
                    cx.drop_image(old, None);
                }
                this.draw_next(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn render_page(&self, page: usize, y: f32, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let (w, h) = self.doc().map_or((1.0, 1.0), |d| d.sizes[page]);
        let width = self.width();
        let marked = self.marks.contains(&page);
        let faint = |text: &str| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(gpui::black().opacity(0.4))
                .child(text.to_string())
        };
        let paper = match self.drawn.get(&page) {
            Some(Drawn {
                image: Some(image), ..
            }) => img(ImageSource::Render(image.clone()))
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
            Some(_) => faint("Não consegui desenhar esta página").into_any_element(),
            None => faint("").into_any_element(),
        };
        let ribbon = div()
            .id(("marca", page))
            .absolute()
            .top_0()
            .right(px(16.0))
            .px_2()
            .pb_1()
            .cursor_pointer()
            .text_size(px(26.0))
            .line_height(px(30.0))
            .text_color(match marked {
                true => theme::c(0xd20f39),
                false => gpui::black().opacity(0.12),
            })
            .child(if marked { "\u{f02e}" } else { "\u{f097}" })
            .on_click(cx.listener(move |this, _, _, cx| this.mark(page, cx)));
        // de que página do livro é, quando as vizinhas não dizem
        let number = self.marked.map(|_| {
            div()
                .absolute()
                .top(px(8.0))
                .left(px(8.0))
                .px_2()
                .rounded(theme::small_radius())
                .bg(theme::c(p.mauve))
                .text_color(theme::c(p.on_accent))
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .child(format!("página {}", page + 1))
        });
        div()
            .absolute()
            .left(px(((self.area.get().0 - width) / 2.0 - self.pan).round()))
            .top(px(y.round()))
            .w(px(width))
            .h(px((width * h / w).round()))
            .bg(gpui::white())
            .child(paper)
            .child(ribbon)
            .children(number)
    }

    /// Ao lado das páginas: onde se está no livro, e onde estão as marcas.
    fn render_rail(&self, pages: usize, page: usize) -> Div {
        let p = theme::palette();
        let at = |page: usize| relative(page as f32 / pages as f32 * 0.99);
        let tick = |page: usize, color| {
            div()
                .absolute()
                .top(at(page))
                .right_0()
                .h(px(3.0))
                .rounded(px(1.5))
                .bg(theme::c(color))
        };
        div()
            .absolute()
            .top_0()
            .right_0()
            .w(px(8.0))
            .h_full()
            .children(self.marks.iter().map(|m| tick(*m, p.red).w(px(8.0))))
            .child(tick(page, p.blue).w(px(5.0)).h(px(14.0)))
    }

    fn render_pages(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let at = self.at();
        let found = self.column(|c| (c.visible(at), c.current(at)));
        let (Some((seen, page)), Some(pages)) = (found, self.doc().map(|d| d.sizes.len())) else {
            return div().into_any_element();
        };
        self.want(&seen, window.scale_factor(), cx);
        let (area, me) = (self.area.clone(), cx.entity_id());
        let measure = canvas(
            move |bounds, _, cx| {
                let now = (bounds.size.width.into(), bounds.size.height.into());
                if area.replace(now) != now {
                    cx.notify(me);
                }
            },
            |_, _, _, _| (),
        );
        div()
            .id("paginas")
            .debug_selector(|| "pdf-paginas".into())
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let by = e.delta.pixel_delta(px(40.0));
                if by.x != px(0.0) {
                    this.pan(-f32::from(by.x), cx);
                }
                if by.y != px(0.0) {
                    this.scroll(-f32::from(by.y), cx);
                }
            }))
            .child(measure.absolute().size_full())
            .children(
                seen.into_iter()
                    .map(|(page, y)| self.render_page(page, y, cx))
                    .collect::<Vec<_>>(),
            )
            .child(self.render_rail(pages, page))
            .into_any_element()
    }

    fn render_message(&self, text: String) -> AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme::c(theme::palette().overlay0))
            .child(text)
            .into_any_element()
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.data {
            Data::Loading => self.render_message("Abrindo\u{2026}".into()),
            Data::Failed(e) => self.render_message(format!("Não consegui ler: {e}")),
            Data::Ready(_) => self.render_pages(window, cx),
        };
        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let pages = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .key_context("Pdf")
            .track_focus(&self.focus)
            .text_size(theme::font_size());
        let pages = on!(pages,
            Up => |this, _w, cx| this.scroll(-STEP, cx),
            Down => |this, _w, cx| this.scroll(STEP, cx),
            Previous => |this, _w, cx| this.step(-1, cx),
            Next => |this, _w, cx| this.step(1, cx),
            ScreenUp => |this, _w, cx| this.screen(-1.0, cx),
            ScreenDown => |this, _w, cx| this.screen(1.0, cx),
            Top => |this, _w, cx| this.step(isize::MIN, cx),
            Bottom => |this, _w, cx| this.step(isize::MAX, cx),
            PanLeft => |this, _w, cx| this.pan(-STEP, cx),
            PanRight => |this, _w, cx| this.pan(STEP, cx),
            GoTo => |this, window, cx| this.type_page(None, window, cx),
            Mark => |this, _w, cx| if let Some(page) = this.page() { this.mark(page, cx) },
            OnlyMarked => |this, _w, cx| this.only(cx),
            NextMark => |this, _w, cx| this.next_mark(true, cx),
            PreviousMark => |this, _w, cx| this.next_mark(false, cx),
            OpenHere => |this, _w, cx| this.open_here(cx),
            Leave => |this, _w, cx| this.leave(cx),
            ZoomIn => |this, _w, cx| this.zoom(this.zoom * 1.15, cx),
            ZoomOut => |this, _w, cx| this.zoom(this.zoom / 1.15, cx),
            ZoomReset => |this, _w, cx| this.zoom(1.0, cx),
        );
        let pages =
            pages.on_action(cx.listener(|this, digit: &Digit, window, cx| {
                this.type_page(Some(digit.0), window, cx)
            }));
        let ready = self.doc().is_some();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .when(ready, |d| d.child(self.render_head(cx)))
            .child(pages.child(body))
            .when(ready, |d| d.child(self.render_keys()))
    }
}
