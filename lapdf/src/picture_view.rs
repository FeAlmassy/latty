//! Tile de imagem: uma de cada vez, do tamanho do tile, com as outras da pasta nas setas.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    ImageSource, ObjectFit, ScrollEvent, Task, Window, canvas, div, img, prelude::*, px,
};
use latty_base::{Tip, theme};

use crate::{
    picture::{self, Picture},
    view::Say,
};

gpui::actions!(
    imagem,
    [
        Previous, Next, First, Last, Up, Down, PanLeft, PanRight, ZoomIn, ZoomOut, Fit, RealSize,
        Copy, AsText,
    ]
);

/// Pedido para abrir o arquivo no editor.
pub struct OpenText(pub PathBuf);

const STEP: f32 = 80.0;
/// Quantos pontos da tela um ponto da imagem pode ocupar.
const ZOOM: (f32, f32) = (0.02, 32.0);

enum Data {
    Loading,
    Failed(String),
    Ready(Picture),
}

pub struct PictureView {
    path: PathBuf,
    data: Data,
    mtime: Option<SystemTime>,
    /// As imagens da pasta, contando esta.
    around: Vec<PathBuf>,
    /// `None`: do tamanho do tile.
    zoom: Option<f32>,
    /// Quanto o centro da imagem está longe do centro do tile.
    pan: (f32, f32),
    area: Rc<Cell<(f32, f32)>>,
    /// Pontos da tela em cada ponto do gpui: 2 nas telas Retina.
    dots: f32,
    loading: Task<()>,
    focus: FocusHandle,
}

impl EventEmitter<Say> for PictureView {}
impl EventEmitter<OpenText> for PictureView {}

impl Focusable for PictureView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Todas. As de uma imagem aberta vêm de `PictureView::tips`.
pub fn tips() -> Vec<Tip> {
    vec![
        Tip::run("→", "próxima imagem da pasta", Next),
        Tip::run("←", "imagem anterior", Previous),
        Tip::run("=", "aumentar", ZoomIn),
        Tip::run("-", "diminuir", ZoomOut),
        Tip::run("0", "do tamanho do tile", Fit),
        Tip::run("1", "tamanho real", RealSize),
        Tip::show("↑ ↓", "andar na imagem, com zoom"),
        Tip::show("Shift ← →", "ir para o lado, com zoom"),
        Tip::run("Cmd C", "copiar a imagem", Copy),
        Tip::run("t", "abrir o SVG como texto", AsText),
        Tip::run("Home", "primeira da pasta", First),
        Tip::run("End", "última da pasta", Last),
    ]
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

impl PictureView {
    pub fn open(path: PathBuf, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut this = Self {
                path,
                data: Data::Loading,
                mtime: None,
                around: Vec::new(),
                zoom: None,
                pan: (0.0, 0.0),
                area: Rc::new(Cell::new((700.0, 700.0))),
                dots: 1.0,
                loading: Task::ready(()),
                focus: cx.focus_handle(),
            };
            this.load(cx);
            cx.on_release(|this: &mut Self, cx| this.forget(cx))
                .detach();
            // a imagem pode ser refeita com ela aberta (um gráfico do Claude, por exemplo)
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

    pub fn tips(&self) -> Vec<Tip> {
        let text = picture::is_text(&self.path);
        tips()
            .into_iter()
            .filter(|t| t.key != "t" || text)
            .collect()
    }

    fn picture(&self) -> Option<&Picture> {
        match &self.data {
            Data::Ready(picture) => Some(picture),
            _ => None,
        }
    }

    /// "1920 × 1080 · 45% · 3 de 12", para a barra de baixo.
    pub fn status(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = self.picture() {
            parts.push(format!("{} × {}", p.size.0, p.size.1));
            parts.push(format!("{:.0}%", self.scale() * self.dots * 100.0));
        }
        let at = self.around.iter().position(|p| *p == self.path);
        if let Some(at) = at.filter(|_| self.around.len() > 1) {
            parts.push(format!("{} de {}", at + 1, self.around.len()));
        }
        parts.join(" · ")
    }

    /// Tira da memória da placa de vídeo.
    fn forget(&mut self, cx: &mut App) {
        if let Data::Ready(old) = std::mem::replace(&mut self.data, Data::Loading) {
            cx.drop_image(old.image, None);
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.mtime = mtime(&self.path);
        let (path, svg) = (self.path.clone(), cx.svg_renderer());
        let read = cx.background_spawn(async move {
            let around = picture::around(&path);
            (Picture::open(&path, svg), around, path)
        });
        self.loading = cx.spawn(async move |this, cx| {
            let (read, around, path) = read.await;
            this.update(cx, |this, cx| {
                this.around = around;
                match read {
                    Ok(picture) => {
                        this.forget(cx);
                        this.data = Data::Ready(picture);
                    }
                    Err(e) => {
                        this.forget(cx);
                        this.data = Data::Failed(e);
                    }
                }
                debug_assert_eq!(path, this.path);
                this.pan(0.0, 0.0, cx);
            })
            .ok();
        });
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        // olha a pasta de novo: pode ter chegado outra
        self.around = picture::around(&self.path);
        let Some(last) = self.around.len().checked_sub(1) else {
            return;
        };
        let at = self.around.iter().position(|p| *p == self.path);
        let to = at.unwrap_or(0).saturating_add_signed(by).min(last);
        if self.around[to] != self.path {
            self.path = self.around[to].clone();
            (self.zoom, self.pan) = (None, (0.0, 0.0));
            self.load(cx);
        } else if by.unsigned_abs() == 1 {
            let side = if by > 0 { "última" } else { "primeira" };
            cx.emit(Say(format!("Esta é a {side} imagem da pasta")));
        }
        cx.notify();
    }

    /// Pontos do gpui por ponto da imagem.
    fn scale(&self) -> f32 {
        let Some(p) = self.picture() else { return 1.0 };
        self.zoom.unwrap_or_else(|| {
            let (w, h) = self.area.get();
            let fit = (w / p.size.0 as f32).min(h / p.size.1 as f32);
            // uma foto pequena não é esticada; um desenho pode
            let most = if p.vector { f32::MAX } else { 1.0 / self.dots };
            fit.min(most)
        })
    }

    fn zoom(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        let before = self.scale();
        let (low, high) = ZOOM;
        // o mínimo nunca é maior do que o que já cabe no tile
        self.zoom = zoom.map(|z| z.clamp(low.min(before), high));
        let grew = self.scale() / before;
        // o que está no meio do tile continua no meio
        self.pan = (self.pan.0 * grew, self.pan.1 * grew);
        self.pan(0.0, 0.0, cx);
    }

    fn pan(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let (w, h) = self.picture().map_or((0, 0), |p| p.size);
        let scale = self.scale();
        let spare = |side: u32, room: f32| (side as f32 * scale - room).max(0.0) / 2.0;
        let (sx, sy) = (spare(w, self.area.get().0), spare(h, self.area.get().1));
        self.pan = (
            (self.pan.0 + x).clamp(-sx, sx),
            (self.pan.1 + y).clamp(-sy, sy),
        );
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = self.picture().map(|p| p.source.clone()) {
            cx.write_to_clipboard(ClipboardItem::new_image(&source));
            cx.emit(Say("Imagem copiada".into()));
        }
    }

    fn render_picture(&self, p: &Picture) -> AnyElement {
        let scale = self.scale();
        let (w, h) = (p.size.0 as f32 * scale, p.size.1 as f32 * scale);
        let (room_w, room_h) = self.area.get();
        div()
            .absolute()
            .left(px(((room_w - w) / 2.0 + self.pan.0).round()))
            .top(px(((room_h - h) / 2.0 + self.pan.1).round()))
            .w(px(w.max(1.0)))
            .h(px(h.max(1.0)))
            .when_some(p.dark_paper, |d, dark| {
                d.bg(gpui::rgb(if dark { 0x26262b } else { 0xf2f2f2 }))
            })
            .child(
                // com nome, o gpui anima os GIFs
                img(ImageSource::Render(p.image.clone()))
                    .id(("imagem", p.image.id.0))
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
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

impl Render for PictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.dots = window.scale_factor();
        let body = match &self.data {
            Data::Loading => self.render_message("Abrindo\u{2026}".into()),
            Data::Failed(e) => self.render_message(format!("Não consegui abrir: {e}")),
            Data::Ready(p) => self.render_picture(p),
        };
        let (area, view) = (self.area.clone(), cx.entity().downgrade());
        let measure = canvas(
            move |bounds, window, _| {
                let now = (bounds.size.width.into(), bounds.size.height.into());
                if area.replace(now) != now {
                    // o tile mudou de tamanho: a imagem não pode ficar fora dele
                    window.on_next_frame(move |_, cx| {
                        view.update(cx, |this, cx| this.pan(0.0, 0.0, cx)).ok();
                    });
                }
            },
            |_, _, _, _| (),
        );
        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, _, $cx| { $body; })))*
            };
        }
        let tile = div()
            .id("imagem")
            .relative()
            .size_full()
            .overflow_hidden()
            .key_context("Picture")
            .track_focus(&self.focus)
            .text_size(theme::font_size())
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let by = e.delta.pixel_delta(px(40.0));
                let (x, y) = (f32::from(by.x), f32::from(by.y));
                if e.modifiers.platform || e.modifiers.control {
                    this.zoom(Some(this.scale() * (y / 200.0).clamp(-0.5, 0.5).exp()), cx);
                } else {
                    this.pan(x, y, cx);
                }
            }));
        on!(tile,
            Previous => |this, cx| this.step(-1, cx),
            Next => |this, cx| this.step(1, cx),
            First => |this, cx| this.step(isize::MIN, cx),
            Last => |this, cx| this.step(isize::MAX, cx),
            Up => |this, cx| this.pan(0.0, STEP, cx),
            Down => |this, cx| this.pan(0.0, -STEP, cx),
            PanLeft => |this, cx| this.pan(STEP, 0.0, cx),
            PanRight => |this, cx| this.pan(-STEP, 0.0, cx),
            ZoomIn => |this, cx| this.zoom(Some(this.scale() * 1.25), cx),
            ZoomOut => |this, cx| this.zoom(Some(this.scale() / 1.25), cx),
            Fit => |this, cx| this.zoom(None, cx),
            RealSize => |this, cx| this.zoom(Some(1.0 / this.dots), cx),
            Copy => |this, cx| this.copy(cx),
            AsText => |this, cx| if picture::is_text(&this.path) {
                cx.emit(OpenText(this.path.clone()))
            },
        )
        .child(measure.absolute().size_full())
        .child(body)
    }
}
