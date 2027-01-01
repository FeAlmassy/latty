//! Tile de tabela. Só as células à vista são desenhadas, então o tamanho do arquivo não
//! pesa na tela. Filtrar, ordenar e resumir acontecem em segundo plano.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, MouseButton, ScrollEvent, SharedString, Task, Window, canvas, div, prelude::*, px,
    relative,
};
use latty_base::{
    Tip,
    ask::{Answer, Ask},
    theme,
};

use crate::{
    query::{self, Filter, Sort, Summary},
    table::{self, Kind, Table},
    value,
};

gpui::actions!(
    ladata,
    [
        Up, Down, Left, Right, PageUp, PageDown, Top, Bottom, First, Last, FilterBy, Same, Leave,
        Order, Chart, Record, AsText, NextSheet, Copy,
    ]
);

/// Pedido para abrir o arquivo no editor.
pub struct OpenText(pub PathBuf);

/// O que mostra por baixo da tabela.
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    None,
    Chart,
    Record,
}

enum Data {
    Loading,
    Failed(String),
    Ready(Arc<Table>),
}

/// Espaço dos números das linhas.
const GUTTER: f32 = 64.0;

pub struct DataView {
    path: PathBuf,
    data: Data,
    mtime: Option<SystemTime>,
    /// As linhas que passam no filtro, na ordem pedida.
    rows: Arc<Vec<u32>>,
    filter: Filter,
    sort: Option<Sort>,
    /// A célula em uso: posição em `rows` e coluna.
    row: usize,
    column: usize,
    /// A primeira linha e a primeira coluna à vista.
    top: usize,
    left: usize,
    widths: Vec<f32>,
    /// O tamanho da grade no último desenho.
    area: Rc<Cell<(f32, f32)>>,
    wheel: (f32, f32),
    panel: Panel,
    summary: Option<Summary>,
    /// A barra do gráfico embaixo do mouse.
    hover: Option<usize>,
    ask: Option<Entity<Ask>>,
    focus: FocusHandle,
    loading: Task<()>,
    searching: Task<()>,
    summing: Task<()>,
}

impl EventEmitter<OpenText> for DataView {}

impl Focusable for DataView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.ask {
            Some(ask) => ask.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

pub fn tips() -> Vec<Tip> {
    vec![
        Tip::run("/", "filtrar: ana, ou idade > 30", FilterBy),
        Tip::run("espaço", "só as linhas iguais a esta célula", Same),
        Tip::run("Esc", "tirar o filtro", Leave),
        Tip::run("o", "ordenar pela coluna", Order),
        Tip::run("g", "gráfico e resumo da coluna", Chart),
        Tip::run("Enter", "ver a linha inteira", Record),
        Tip::run("a", "próxima aba da planilha", NextSheet),
        Tip::run("t", "abrir como texto", AsText),
        Tip::run("Cmd C", "copiar a célula", Copy),
        Tip::show("↑ ↓ ← →", "andar"),
        Tip::run("Home", "primeira linha", Top),
        Tip::run("End", "última linha", Bottom),
    ]
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn row_height() -> f32 {
    (f32::from(theme::font_size()) * 1.75).round()
}

/// Largura de uma letra da fonte do latty.
fn letter() -> f32 {
    f32::from(theme::font_size()) * 0.6
}

/// O texto numa linha só, sem medir um romance que não cabe.
fn one_line(text: &str) -> SharedString {
    let short = text.chars().take(200);
    let plain = |c: char| if c.is_control() { ' ' } else { c };
    short.map(plain).collect::<String>().into()
}

impl DataView {
    pub fn open(path: PathBuf, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut this = Self {
                path,
                data: Data::Loading,
                mtime: None,
                rows: Arc::default(),
                filter: Filter::default(),
                sort: None,
                row: 0,
                column: 0,
                top: 0,
                left: 0,
                widths: Vec::new(),
                area: Rc::new(Cell::new((700.0, 500.0))),
                wheel: (0.0, 0.0),
                panel: Panel::None,
                summary: None,
                hover: None,
                ask: None,
                focus: cx.focus_handle(),
                loading: Task::ready(()),
                searching: Task::ready(()),
                summing: Task::ready(()),
            };
            this.load(0, cx);
            // o arquivo pode ser refeito por um notebook, ou pelo Claude
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let look = this.update(cx, |this: &mut Self, cx| {
                        let now = mtime(&this.path);
                        if now.is_some() && now != this.mtime {
                            this.load(this.table().map_or(0, |t| t.sheet), cx);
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

    /// "linha 3 de 2.000", para a barra de baixo.
    pub fn place(&self) -> String {
        match self.rows.len() {
            0 => String::new(),
            n => format!(
                "linha {} de {}",
                value::show(self.row as f64 + 1.0),
                value::show(n as f64)
            ),
        }
    }

    /// O texto da célula em uso.
    pub fn cell(&self) -> Option<&str> {
        let row = *self.rows.get(self.row)? as usize;
        Some(self.table()?.columns.get(self.column)?.text(row))
    }

    pub fn tips(&self) -> Vec<Tip> {
        let sheets = self.table().is_some_and(|t| t.sheets.len() > 1);
        let text = table::is_text(&self.path);
        let fits = |t: &Tip| match t.key {
            "a" => sheets,
            "t" => text,
            _ => true,
        };
        tips().into_iter().filter(fits).collect()
    }

    fn table(&self) -> Option<&Arc<Table>> {
        match &self.data {
            Data::Ready(table) => Some(table),
            _ => None,
        }
    }

    fn load(&mut self, sheet: usize, cx: &mut Context<Self>) {
        self.mtime = mtime(&self.path);
        let path = self.path.clone();
        let read = cx.background_spawn(async move { table::load(&path, sheet) });
        self.loading = cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(table) => this.show(table, cx),
                    // pego no meio de uma gravação: fica a de antes até a próxima olhada
                    Err(_) if this.table().is_some() => {}
                    Err(e) => this.data = Data::Failed(e),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Troca a tabela, mantendo o filtro e a ordem se as colunas ainda existirem.
    fn show(&mut self, table: Table, cx: &mut Context<Self>) {
        let old = self.table().cloned();
        let same_sheet = old.as_ref().is_some_and(|t| t.sheet == table.sheet);
        let filter = old
            .as_ref()
            .filter(|_| same_sheet)
            .and_then(|t| Filter::read(&self.filter.show(t), &table).ok());
        self.filter = filter.unwrap_or_default();
        self.sort = self.sort.filter(|_| same_sheet).and_then(|sort| {
            let name = &old.as_ref()?.columns.get(sort.column)?.name;
            let column = table.columns.iter().position(|c| c.name == *name)?;
            Some(Sort { column, ..sort })
        });
        if !same_sheet {
            (self.row, self.column, self.top, self.left) = (0, 0, 0, 0);
        }
        let fit = |c: &table::Column| {
            let cells = (0..table.rows.min(300)).map(|r| c.text(r).chars().take(40).count());
            // o nome ainda divide o espaço com a seta da ordem
            let widest = cells.chain([c.name.chars().count() + 2]).max();
            widest.unwrap_or(0).clamp(4, 34) as f32 * letter() + 20.0
        };
        self.widths = table.columns.iter().map(fit).collect();
        self.column = self.column.min(table.columns.len().saturating_sub(1));
        // a lista de linhas é da tabela de antes: até a busca terminar, só valem as que
        // ainda existem (o arquivo pode ter encolhido)
        let still = self.rows.iter().copied();
        let still = still.filter(|r| same_sheet && (*r as usize) < table.rows);
        self.rows = Arc::new(still.collect());
        self.summary = None;
        self.data = Data::Ready(Arc::new(table));
        self.search(false, cx);
    }

    /// Refaz a lista de linhas. `from_top`: volta ao começo dela.
    fn search(&mut self, from_top: bool, cx: &mut Context<Self>) {
        let Some(table) = self.table().cloned() else {
            return;
        };
        let (filter, sort) = (self.filter.clone(), self.sort);
        let found = cx.background_spawn(async move { query::rows(&table, &filter, sort) });
        self.searching = cx.spawn(async move |this, cx| {
            let rows = found.await;
            this.update(cx, |this, cx| {
                this.rows = Arc::new(rows);
                if from_top {
                    (this.row, this.top) = (0, 0);
                }
                this.go(this.row, this.column, cx);
                this.summary = None;
                this.sum(cx);
            })
            .ok();
        });
    }

    /// Resume a coluna em uso, se o gráfico estiver aberto.
    fn sum(&mut self, cx: &mut Context<Self>) {
        let Some(table) = self.table().cloned().filter(|_| self.panel == Panel::Chart) else {
            return;
        };
        let column = self.column;
        if column >= table.columns.len()
            || self.summary.as_ref().is_some_and(|s| s.column == column)
        {
            return;
        }
        let rows = self.rows.clone();
        let sum = cx.background_spawn(async move { query::summary(&table, &rows, column) });
        self.summing = cx.spawn(async move |this, cx| {
            let sum = sum.await;
            this.update(cx, |this, cx| {
                this.summary = Some(sum);
                this.hover = None;
                cx.notify();
            })
            .ok();
        });
    }

    /// Quantas linhas inteiras cabem.
    fn fits(&self) -> usize {
        ((self.area.get().1 / row_height()) as usize).max(1)
    }

    /// Vai para uma célula e a deixa à vista.
    fn go(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        self.row = row.min(self.rows.len().saturating_sub(1));
        self.column = column.min(self.widths.len().saturating_sub(1));
        let fits = self.fits();
        self.top = self
            .top
            .min(self.row)
            .max((self.row + 1).saturating_sub(fits))
            .min(self.rows.len().saturating_sub(fits));
        self.left = self.left.min(self.column);
        let room = self.area.get().0 - GUTTER;
        while self.left < self.column
            && self.widths[self.left..=self.column].iter().sum::<f32>() > room
        {
            self.left += 1;
        }
        self.sum(cx);
        cx.notify();
    }

    fn step(&mut self, rows: isize, columns: isize, cx: &mut Context<Self>) {
        let row = self.row.saturating_add_signed(rows);
        let column = self.column.saturating_add_signed(columns);
        self.go(row, column, cx);
    }

    fn on_wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = e.delta.pixel_delta(px(row_height()));
        self.wheel.0 -= f32::from(delta.x);
        self.wheel.1 -= f32::from(delta.y);
        let whole = |left: &mut f32, size: f32| {
            let n = (*left / size).trunc();
            *left -= n * size;
            n as isize
        };
        let down = whole(&mut self.wheel.1, row_height());
        let right = whole(&mut self.wheel.0, 90.0);
        let last = self.rows.len().saturating_sub(self.fits());
        let top = self.top.saturating_add_signed(down).min(last);
        let left = self.left.saturating_add_signed(right);
        let left = left.min(self.widths.len().saturating_sub(1));
        if (top, left) != (self.top, self.left) {
            (self.top, self.left) = (top, left);
            cx.notify();
        }
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.search(true, cx);
        cx.notify();
    }

    fn ask_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(table) = self.table().cloned() else {
            return;
        };
        let label = "Filtrar: um texto, ou coluna e valor (cidade = Recife e valor > 100)";
        let ask = Ask::open(label, &self.filter.show(&table), window, cx);
        cx.subscribe_in(&ask, window, |this, ask, e: &Answer, window, cx| {
            if let (Answer::Done(text), Some(table)) = (e, this.table()) {
                match Filter::read(text, table) {
                    Ok(filter) => this.set_filter(filter, cx),
                    Err(e) => return ask.update(cx, |a, cx| a.fail(e, cx)),
                }
            }
            this.ask = None;
            this.focus.focus(window, cx);
            cx.notify();
        })
        .detach();
        self.ask = Some(ask);
        cx.notify();
    }

    fn same(&mut self, cx: &mut Context<Self>) {
        if let (Some(table), Some(row)) = (self.table(), self.rows.get(self.row)) {
            let same = Filter::same(table, self.column, *row as usize);
            self.set_filter(self.filter.clone().and(same), cx);
        }
    }

    /// Esc: tira o filtro; sem filtro, fecha o que está embaixo.
    fn leave(&mut self, cx: &mut Context<Self>) {
        if !self.filter.is_empty() {
            self.set_filter(Filter::default(), cx);
        } else if self.panel != Panel::None {
            self.toggle(self.panel, cx);
        }
    }

    /// Crescente, decrescente e como no arquivo.
    fn order(&mut self, column: usize, cx: &mut Context<Self>) {
        self.sort = match self.sort.filter(|s| s.column == column) {
            None => Some(Sort {
                column,
                down: false,
            }),
            Some(s) if !s.down => Some(Sort { column, down: true }),
            Some(_) => None,
        };
        self.search(true, cx);
        cx.notify();
    }

    fn toggle(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = if self.panel == panel {
            Panel::None
        } else {
            panel
        };
        self.sum(cx);
        cx.notify();
    }

    fn next_sheet(&mut self, cx: &mut Context<Self>) {
        if let Some(table) = self.table().filter(|t| t.sheets.len() > 1) {
            let next = (table.sheet + 1) % table.sheets.len();
            self.load(next, cx);
        }
    }

    fn render_head(&self, table: &Table) -> Div {
        let p = theme::palette();
        let part = |text: String, color| div().flex_none().text_color(theme::c(color)).child(text);
        let all = value::show(table.rows as f64);
        let count = if self.filter.is_empty() {
            format!("{all} linhas")
        } else {
            format!("{} de {all} linhas", value::show(self.rows.len() as f64))
        };
        let sheet = table
            .sheets
            .get(table.sheet)
            .filter(|_| table.sheets.len() > 1);
        div()
            .flex_none()
            .flex()
            .gap_3()
            .px_2()
            .pb_1()
            .overflow_hidden()
            .text_size(px(13.0))
            .children(sheet.map(|name| {
                let at = format!("{name} ({} de {})", table.sheet + 1, table.sheets.len());
                part(at, p.mauve)
            }))
            .child(part(count, p.subtext))
            .when(table.partial, |d| {
                let text = "só o começo: o arquivo é grande demais";
                d.child(part(text.into(), p.peach))
            })
            .when(!self.filter.is_empty(), |d| {
                d.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::c(p.yellow))
                        .child(self.filter.show(table)),
                )
            })
    }

    /// As colunas à vista, com a largura de cada uma.
    fn columns(&self) -> Vec<(usize, f32)> {
        let mut room = self.area.get().0 - GUTTER;
        let mut columns = Vec::new();
        for (i, w) in self.widths.iter().enumerate().skip(self.left) {
            if room <= 0.0 {
                break;
            }
            columns.push((i, *w));
            room -= w;
        }
        columns
    }

    fn render_grid(&self, table: &Table, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let h = px(row_height());
        let columns = self.columns();
        let cell = |w: f32, kind: Kind| {
            div()
                .flex_none()
                .w(px(w))
                .h(h)
                .px(px(8.0))
                .flex()
                .items_center()
                .when(kind == Kind::Number, |d| d.justify_end())
        };
        let gutter = || {
            div()
                .flex_none()
                .w(px(GUTTER))
                .pr_2()
                .text_right()
                .text_color(theme::c(p.overlay0))
        };
        let head = columns.iter().map(|(i, w)| {
            let (i, c) = (*i, &table.columns[*i]);
            let arrow = self.sort.filter(|s| s.column == i);
            let arrow = arrow.map(|s| if s.down { " ↓" } else { " ↑" });
            cell(*w, c.kind)
                .id(("coluna", i))
                .cursor_pointer()
                .text_color(theme::c(if i == self.column { p.blue } else { p.subtext }))
                .font_weight(FontWeight::BOLD)
                .child(div().min_w_0().truncate().child(one_line(&c.name)))
                .children(arrow.map(|a| div().flex_none().child(a)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.column = i;
                    this.order(i, cx)
                }))
        });
        let head = div()
            .flex_none()
            .flex()
            .h(h)
            .border_b_1()
            .border_color(theme::c(p.surface1))
            .child(gutter())
            .children(head);
        // uma a mais, para a última aparecer pela metade
        let shown = self.top..(self.top + self.fits() + 1).min(self.rows.len());
        let body = shown.map(|at| {
            let row = self.rows[at] as usize;
            let here = at == self.row;
            let cells = columns.iter().map(|(i, w)| {
                let (i, c) = (*i, &table.columns[*i]);
                let color = if c.empty(row) { p.overlay0 } else { p.text };
                cell(*w, c.kind)
                    .text_color(theme::c(color))
                    .when(here && i == self.column, |d| {
                        d.rounded(theme::small_radius()).bg(theme::c(p.surface2))
                    })
                    .child(div().min_w_0().truncate().child(one_line(c.text(row))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.go(at, i, cx)),
                    )
            });
            div()
                .flex()
                .flex_none()
                .h(h)
                .when(here, |d| d.bg(theme::c(p.surface0)))
                .child(gutter().child(value::show(row as f64 + 1.0)))
                .children(cells)
        });
        // mede a grade; se mudou de tamanho, desenha de novo com o número certo de linhas
        let (area, view) = (self.area.clone(), cx.entity().downgrade());
        let measure = canvas(
            move |bounds, window, _| {
                let now = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if area.replace(now) != now {
                    window.on_next_frame(move |_, cx| {
                        view.update(cx, |this, cx| this.go(this.row, this.column, cx))
                            .ok();
                    });
                }
            },
            |_, _, _, _| {},
        );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.on_wheel(e, cx)))
                    .child(measure.absolute().inset_0())
                    .children(body)
                    .children(self.render_thumb()),
            )
            .into_any_element()
    }

    /// Onde a parte à vista fica no todo.
    fn render_thumb(&self) -> Option<Div> {
        let (all, fits) = (self.rows.len(), self.fits());
        if all <= fits {
            return None;
        }
        let height = self.area.get().1;
        let size = (height * fits as f32 / all as f32).max(24.0);
        let at = self.top as f32 / (all - fits) as f32;
        let color = theme::c(theme::palette().overlay0).opacity(0.5);
        Some(
            div()
                .absolute()
                .right_0()
                .top(px(at * (height - size)))
                .w(px(5.0))
                .h(px(size))
                .rounded_full()
                .bg(color),
        )
    }

    fn render_chart(&self, table: &Table, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let Some(s) = &self.summary else {
            return div().into_any_element();
        };
        let Some(column) = table.columns.get(s.column) else {
            return div().into_any_element();
        };
        let facts = s.facts.iter().map(|(name, n)| {
            div()
                .flex_none()
                .flex()
                .gap_1()
                .child(div().text_color(theme::c(p.overlay0)).child(*name))
                .child(n.clone())
        });
        let title = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap_x_3()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(one_line(&column.name)),
            )
            .children(facts);
        let most = s.bars.iter().map(|b| b.count).max().unwrap_or(0).max(1);
        let chart = if s.kind == Kind::Text {
            self.render_groups(s, most)
        } else {
            self.render_bins(s, most, cx)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(title)
            .child(chart)
            .into_any_element()
    }

    /// Categorias: barras deitadas, para o nome caber.
    fn render_groups(&self, s: &Summary, most: usize) -> AnyElement {
        let p = theme::palette();
        let bars = s.bars.iter().map(|b| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .h(px(20.0))
                .child(
                    div()
                        .flex_none()
                        .w(relative(0.28))
                        .truncate()
                        .text_color(theme::c(p.subtext))
                        .child(one_line(&b.label)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .h(px(12.0))
                                // sobra lugar para o número da maior
                                .w(relative(b.count as f32 / most as f32 * 0.82))
                                .min_w(px(2.0))
                                .rounded_r(px(4.0))
                                .bg(theme::c(p.blue)),
                        )
                        .child(div().flex_none().child(value::show(b.count as f64))),
                )
        });
        div()
            .id("categorias")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(bars)
            .when(s.others > 0, |d| {
                let text = format!("e mais {} diferentes", value::show(s.others as f64));
                d.child(div().text_color(theme::c(p.overlay0)).child(text))
            })
            .into_any_element()
    }

    /// Números e datas: quantas linhas caem em cada faixa.
    fn render_bins(&self, s: &Summary, most: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let bars = s.bars.iter().enumerate().map(|(i, b)| {
            div()
                .id(("faixa", i))
                .flex_1()
                .h_full()
                .flex()
                .items_end()
                // a área toda responde ao mouse, não só a barra
                .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    if *on {
                        this.hover = Some(i);
                    } else if this.hover == Some(i) {
                        this.hover = None;
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w_full()
                        .h(relative(b.count as f32 / most as f32))
                        .when(b.count > 0, |d| d.min_h(px(2.0)))
                        .rounded_t(px(4.0))
                        .bg(theme::c(p.blue).opacity(match self.hover {
                            Some(h) if h != i => 0.5,
                            _ => 1.0,
                        })),
                )
        });
        let small = |text: String| div().text_color(theme::c(p.overlay0)).child(text);
        let lines = |n: usize| match n {
            1 => "1 linha".to_string(),
            n => format!("{} linhas", value::show(n as f64)),
        };
        // sem o mouse, conta qual é a faixa mais cheia
        let tallest = s.bars.iter().position(|b| b.count == most);
        let note = match (self.hover.and_then(|i| s.bars.get(i)), tallest) {
            (Some(b), _) => format!("{}: {}", b.label, lines(b.count)),
            (None, Some(i)) => format!("mais comum: {}, {}", s.bars[i].label, lines(most)),
            _ => "nenhum valor".into(),
        };
        let end = |b: Option<&query::Bar>, last: bool| {
            let label = b.map_or("", |b| &b.label);
            let end = match last {
                true => label.rsplit(" a ").next(),
                false => label.split(" a ").next(),
            };
            small(end.unwrap_or_default().to_string())
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_color(theme::c(p.subtext)).child(note))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(2.0))
                    .border_b_1()
                    .border_color(theme::c(p.surface2))
                    .children(bars),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(end(s.bars.first(), false))
                    .child(end(s.bars.last(), true)),
            )
            .into_any_element()
    }

    /// A linha em uso, com uma coluna por linha.
    fn render_record(&self, table: &Table) -> AnyElement {
        let p = theme::palette();
        let Some(row) = self.rows.get(self.row).map(|r| *r as usize) else {
            return div().into_any_element();
        };
        let items = table.columns.iter().enumerate().map(|(i, c)| {
            let text: String = c.text(row).chars().take(5000).collect();
            div()
                .flex()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .w(relative(0.28))
                        .truncate()
                        .text_color(theme::c(if i == self.column { p.blue } else { p.subtext }))
                        .child(one_line(&c.name)),
                )
                .child(div().flex_1().min_w_0().child(text))
        });
        div()
            .id("linha")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .children(items)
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

impl Render for DataView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let body = match &self.data {
            Data::Loading => self.render_message("Abrindo\u{2026}".into()),
            Data::Failed(e) => self.render_message(format!("Não consegui ler: {e}")),
            Data::Ready(t) if t.columns.is_empty() => {
                self.render_message("A tabela está vazia.".into())
            }
            Data::Ready(table) => {
                let table = table.clone();
                let panel = match self.panel {
                    Panel::None => None,
                    Panel::Chart => Some(self.render_chart(&table, cx)),
                    Panel::Record => Some(self.render_record(&table)),
                };
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(self.render_head(&table))
                    .child(self.render_grid(&table, cx))
                    .children(panel.map(|panel| {
                        div()
                            .flex_none()
                            .h(relative(0.4))
                            .mt_2()
                            .p_3()
                            .rounded(theme::small_radius())
                            .bg(theme::c(p.mantle))
                            .text_size(px(13.0))
                            .child(panel)
                    }))
                    .into_any_element()
            }
        };
        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let list = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .key_context("Table")
            .track_focus(&self.focus)
            .text_size(theme::font_size())
            .text_color(theme::c(p.text));
        let list = on!(list,
            Up => |this, _w, cx| this.step(-1, 0, cx),
            Down => |this, _w, cx| this.step(1, 0, cx),
            Left => |this, _w, cx| this.step(0, -1, cx),
            Right => |this, _w, cx| this.step(0, 1, cx),
            PageUp => |this, _w, cx| this.step(-(this.fits() as isize), 0, cx),
            PageDown => |this, _w, cx| this.step(this.fits() as isize, 0, cx),
            Top => |this, _w, cx| this.go(0, this.column, cx),
            Bottom => |this, _w, cx| this.go(usize::MAX - 1, this.column, cx),
            First => |this, _w, cx| this.go(this.row, 0, cx),
            Last => |this, _w, cx| this.go(this.row, usize::MAX, cx),
            FilterBy => |this, window, cx| this.ask_filter(window, cx),
            Same => |this, _w, cx| this.same(cx),
            Leave => |this, _w, cx| this.leave(cx),
            Order => |this, _w, cx| this.order(this.column, cx),
            Chart => |this, _w, cx| this.toggle(Panel::Chart, cx),
            Record => |this, _w, cx| this.toggle(Panel::Record, cx),
            NextSheet => |this, _w, cx| this.next_sheet(cx),
            AsText => |this, _w, cx| if table::is_text(&this.path) { cx.emit(OpenText(this.path.clone())) },
            Copy => |this, _w, cx| if let Some(text) = this.cell() { cx.write_to_clipboard(ClipboardItem::new_string(text.into())) },
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(Ask::view(&self.ask))
            .child(list.child(body))
    }
}
