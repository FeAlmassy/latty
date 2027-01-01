//! O mapa do overkill: onde fica cada terminal e de onde a pessoa olha. Só matemática, sem nada de
//! tela, para dar para testar sozinho. As medidas do mapa são pontos da tela com zoom de 100%.

use crate::strip::{Dir, Rect};

/// Espaço entre um terminal e outro. Folgado, porque as ligações passam por ali.
pub const GAP: f32 = 120.0;
pub const MIN_ZOOM: f32 = 0.05;
pub const MAX_ZOOM: f32 = 2.0;

impl Rect {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    fn touches(&self, other: &Rect, gap: f32) -> bool {
        self.x < other.x + other.w + gap
            && other.x < self.x + self.w + gap
            && self.y < other.y + other.h + gap
            && other.y < self.y + self.h + gap
    }
}

/// O ponto do mapa que está no meio da tela, e de quão perto se olha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Camera {
    /// Onde um pedaço do mapa aparece numa tela deste tamanho.
    pub fn show(&self, r: &Rect, view: (f32, f32)) -> Rect {
        Rect {
            x: (r.x - self.x) * self.zoom + view.0 / 2.0,
            y: (r.y - self.y) * self.zoom + view.1 / 2.0,
            w: r.w * self.zoom,
            h: r.h * self.zoom,
        }
    }

    /// Onde um ponto do mapa aparece.
    pub fn spot(&self, (x, y): (f32, f32), view: (f32, f32)) -> (f32, f32) {
        let x = (x - self.x) * self.zoom + view.0 / 2.0;
        (x, (y - self.y) * self.zoom + view.1 / 2.0)
    }

    /// Muda o zoom sem tirar do lugar o que está neste ponto da tela.
    pub fn zoom_at(&self, at: (f32, f32), by: f32, view: (f32, f32)) -> Self {
        let zoom = (self.zoom * by).clamp(MIN_ZOOM, MAX_ZOOM);
        let keep = 1.0 / self.zoom - 1.0 / zoom;
        Self {
            x: self.x + (at.0 - view.0 / 2.0) * keep,
            y: self.y + (at.1 - view.1 / 2.0) * keep,
            zoom,
        }
    }

    /// Mostra todos estes pedaços, com uma folga em volta, sem passar de `most`.
    pub fn fit(all: &[Rect], view: (f32, f32), margin: f32, most: f32) -> Option<Self> {
        let first = all.first()?;
        let (mut x0, mut y0) = (first.x, first.y);
        let (mut x1, mut y1) = (x0, y0);
        for r in all {
            (x0, y0) = (x0.min(r.x), y0.min(r.y));
            (x1, y1) = (x1.max(r.x + r.w), y1.max(r.y + r.h));
        }
        let room = |view: f32, size: f32| (view - 2.0 * margin).max(1.0) / size.max(1.0);
        Some(Self {
            x: (x0 + x1) / 2.0,
            y: (y0 + y1) / 2.0,
            zoom: room(view.0, x1 - x0)
                .min(room(view.1, y1 - y0))
                .clamp(MIN_ZOOM, most),
        })
    }

    /// O pedaço aparece inteiro na tela?
    pub fn sees(&self, r: &Rect, view: (f32, f32)) -> bool {
        let r = self.show(r, view);
        // meio ponto de folga para as contas
        r.x > -0.5 && r.y > -0.5 && r.x + r.w < view.0 + 0.5 && r.y + r.h < view.1 + 0.5
    }

    /// No caminho até `to`: 0 é aqui, 1 é lá.
    pub fn toward(&self, to: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            zoom: mix(self.zoom, to.zoom),
        }
    }
}

/// O vizinho naquela direção. Conta quem está mais para lá do que para o lado, e ganha o mais
/// perto; ficar fora da linha pesa o dobro.
pub fn neighbor<I: Copy + PartialEq>(all: &[(I, Rect)], from: I, dir: Dir) -> Option<I> {
    let here = all.iter().find(|(id, _)| *id == from)?.1.center();
    let score = |r: &Rect| {
        let (x, y) = r.center();
        let (dx, dy) = (x - here.0, y - here.1);
        let (ahead, aside) = match dir {
            Dir::Left => (-dx, dy.abs()),
            Dir::Right => (dx, dy.abs()),
            Dir::Up => (-dy, dx.abs()),
            Dir::Down => (dy, dx.abs()),
        };
        (ahead > 0.0 && aside <= ahead).then_some(ahead + 2.0 * aside)
    };
    all.iter()
        .filter(|(id, _)| *id != from)
        .filter_map(|(id, r)| Some((*id, score(r)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Uma ligação de um terminal até um subagente dele: início, dois pontos que puxam a curva, e fim.
pub type Curve = [(f32, f32); 4];

/// Sai do meio da borda de baixo (ou de cima) e chega pelo lado que estiver virado para lá, ou por
/// cima, se estiver bem embaixo. Assim ela acompanha qualquer um dos dois que mude de lugar.
pub fn link(from: &Rect, to: &Rect) -> Curve {
    let ((fx, fy), (tx, ty)) = (from.center(), to.center());
    let down = ty >= fy;
    let start = (fx, if down { from.y + from.h } else { from.y });
    let beside = (tx - fx).abs() > to.w / 4.0;
    let end = match (beside, tx > fx, down) {
        (true, true, _) => (to.x, to.y + to.h.min(60.0) / 2.0),
        (true, false, _) => (to.x + to.w, to.y + to.h.min(60.0) / 2.0),
        (false, _, true) => (tx, to.y),
        (false, _, false) => (tx, to.y + to.h),
    };
    let tall = (end.1 - start.1).abs();
    let pull = (tall * 0.6).max(30.0) * if down { 1.0 } else { -1.0 };
    let side = (end.0 - start.0) * 0.8;
    let last = match beside {
        true => (end.0 - side, end.1),
        false => (end.0, end.1 - pull),
    };
    [start, (start.0, start.1 + pull), last, end]
}

/// Uma ligação de um agente a outro, nas medidas do mapa.
pub type Wire = Curve;

/// Entre vizinhos, vai de um lado ao outro. Com alguém no meio, passa por cima. `low`: é a volta
/// de uma ligação que já existe, e corre separada dela.
pub fn wire(from: &Rect, to: &Rect, low: bool) -> Wire {
    let ahead = to.x - (from.x + from.w);
    let behind = from.x - (to.x + to.w);
    let gap = ahead.max(behind);
    let sign = if ahead >= behind { 1.0 } else { -1.0 };
    let (fx, tx) = match sign > 0.0 {
        true => (from.x + from.w, to.x),
        false => (from.x, to.x + to.w),
    };
    let part = if low { 0.6 } else { 0.4 };
    if gap > 0.0 && gap < GAP * 2.0 {
        let (a, b) = (from.y + from.h * part, to.y + to.h * part);
        let pull = sign * (gap * 0.5).max((b - a).abs() * 0.3);
        return [(fx, a), (fx + pull, a), (tx - pull, b), (tx, b)];
    }
    let (a, b) = (from.x + from.w * part, to.x + to.w * part);
    if gap > 0.0 && (from.y - to.y).abs() < from.h.min(to.h) {
        let lift = if low { 50.0 } else { 95.0 };
        let top = from.y.min(to.y) - lift;
        return [(a, from.y), (a, top), (b, top), (b, to.y)];
    }
    let down = to.center().1 >= from.center().1;
    let (start, end) = match down {
        true => (from.y + from.h, to.y),
        false => (from.y, to.y + to.h),
    };
    let pull = ((end - start).abs() * 0.5).max(40.0) * if down { 1.0 } else { -1.0 };
    [(a, start), (a, start + pull), (b, end - pull), (b, end)]
}

/// O meio da curva.
pub fn middle([a, b, c, d]: &Curve) -> (f32, f32) {
    let mix = |a: f32, b: f32, c: f32, d: f32| (a + 3.0 * b + 3.0 * c + d) / 8.0;
    (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
}

/// Lugar livre para mais um, à direita de `near`, sem encostar em ninguém.
pub fn free_spot(all: &[Rect], near: Option<Rect>, w: f32, h: f32) -> Rect {
    let (x, y) = near.map_or((0.0, 0.0), |r| (r.x, r.y));
    let mut spot = Rect { x, y, w, h };
    // pula quem está no caminho; cada pulo passa de um, então acaba
    while let Some(r) = all.iter().find(|r| spot.touches(r, GAP - 1.0)) {
        spot.x = r.x + r.w + GAP;
    }
    spot
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: (f32, f32) = (1400.0, 800.0);

    fn at(x: f32, y: f32) -> Rect {
        let (w, h) = (900.0, 700.0);
        Rect { x, y, w, h }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn zoom_segura_o_ponto_do_mouse() {
        let cam = Camera {
            x: 50.0,
            y: -20.0,
            zoom: 0.5,
        };
        // um pedaço sem tamanho, bem embaixo do mouse
        let (mx, my) = (300.0, 650.0);
        let under = Rect {
            x: cam.x + (mx - VIEW.0 / 2.0) / cam.zoom,
            y: cam.y + (my - VIEW.1 / 2.0) / cam.zoom,
            w: 0.0,
            h: 0.0,
        };
        for by in [1.3, 0.4, 100.0, 0.0001] {
            let new = cam.zoom_at((mx, my), by, VIEW);
            let r = new.show(&under, VIEW);
            assert!(near(r.x, mx) && near(r.y, my), "{by}: {r:?}");
            assert!((MIN_ZOOM..=MAX_ZOOM).contains(&new.zoom));
        }
    }

    #[test]
    fn mostrar_tudo() {
        assert_eq!(Camera::fit(&[], VIEW, 20.0, 1.0), None);
        let all = [at(0.0, 0.0), at(1020.0, 0.0), at(300.0, 900.0)];
        let cam = Camera::fit(&all, VIEW, 20.0, 1.0).unwrap();
        assert!(all.iter().all(|r| cam.sees(r, VIEW)));
        // pequeno numa tela grande: não passa do máximo pedido
        let one = Camera::fit(&all[..1], (5000.0, 5000.0), 20.0, 1.0).unwrap();
        assert_eq!(one.zoom, 1.0);
        assert!(!one.sees(&all[1], VIEW));
        assert_eq!(cam.toward(&one, 0.0), cam);
        assert!(near(cam.toward(&one, 1.0).zoom, one.zoom));
    }

    #[test]
    fn vizinhos() {
        let all = [
            (1, at(0.0, 0.0)),
            (2, at(1020.0, 40.0)),
            (3, at(2040.0, 0.0)),
            (4, at(1020.0, 900.0)),
        ];
        let go = |from, dir| neighbor(&all, from, dir);
        assert_eq!(go(1, Dir::Right), Some(2));
        assert_eq!(go(2, Dir::Right), Some(3));
        assert_eq!(go(3, Dir::Left), Some(2));
        assert_eq!(go(1, Dir::Left), None);
        // um pouco mais baixo ainda é "ao lado", não "embaixo"
        assert_eq!(go(1, Dir::Down), None);
        assert_eq!(go(2, Dir::Down), Some(4));
        assert_eq!(go(4, Dir::Up), Some(2));
        assert_eq!(go(4, Dir::Left), Some(1));
        assert_eq!(neighbor(&all, 9, Dir::Up), None);
    }

    #[test]
    fn ligacoes() {
        let from = at(0.0, 0.0);
        let small = |x: f32, y: f32| Rect {
            x,
            y,
            w: 400.0,
            h: 300.0,
        };
        // as colunas embaixo: a linha desce pelo meio e entra por dentro
        let left = link(&from, &small(0.0, 800.0));
        assert_eq!((left[0], left[3]), ((450.0, 700.0), (400.0, 830.0)));
        assert_eq!(link(&from, &small(500.0, 800.0))[3], (500.0, 830.0));
        // bem embaixo, por cima; e levado para cima, sai pela borda de cima
        assert_eq!(link(&from, &small(250.0, 900.0))[3], (450.0, 900.0));
        let up = link(&from, &small(250.0, -900.0));
        assert_eq!((up[0], up[3]), ((450.0, 0.0), (450.0, -600.0)));
        assert!(up[1].1 < 0.0);
    }

    #[test]
    fn linhas_entre_agentes() {
        let (a, b, c) = (at(0.0, 0.0), at(1020.0, 0.0), at(2040.0, 0.0));
        let go = wire(&a, &b, false);
        assert_eq!((go[0], go[3]), ((900.0, 280.0), (1020.0, 280.0)));
        assert_eq!(middle(&go), (960.0, 280.0));
        // a volta não fica em cima da ida
        let back = wire(&b, &a, true);
        assert!((back[0].0, back[3].0) == (1020.0, 900.0) && near(back[0].1, 420.0));
        // com um no meio, por cima dele
        let over = wire(&a, &c, false);
        assert!(middle(&over).1 < -50.0 && over[3] == (2040.0 + 360.0, 0.0));
        // um embaixo do outro
        let down = wire(&a, &at(100.0, 900.0), false);
        assert_eq!((down[0].1, down[3].1), (700.0, 900.0));
        let cam = Camera {
            x: 0.0,
            y: 0.0,
            zoom: 0.5,
        };
        assert_eq!(cam.spot((100.0, -100.0), VIEW), (750.0, 350.0));
    }

    #[test]
    fn lugar_livre() {
        let mut all = Vec::new();
        for i in 0..4 {
            let spot = free_spot(&all, all.first().copied(), 900.0, 700.0);
            assert_eq!((spot.x, spot.y), (i as f32 * (900.0 + GAP), 0.0));
            all.push(spot);
        }
        // fechou um no meio: o buraco é aproveitado
        all.remove(1);
        assert_eq!(free_spot(&all, Some(all[0]), 900.0, 700.0).x, 900.0 + GAP);
    }
}
