//! Motor de tiling: uma fita horizontal de colunas, cada uma com tiles
//! empilhados. Só matemática, sem nada de tela, para dar para testar sozinho.

pub type TileId = u64;

pub const GAP: f32 = 8.0;
const MIN_WIDTH: f32 = 180.0;
const MIN_FRAC: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug)]
struct Column {
    tiles: Vec<TileId>,
    focus: usize,
    frac: f32,
    base: f32,
    /// O usuário redimensionou: não recebe mais a sobra de espaço.
    sized: bool,
    /// Pode receber a sobra de espaço (editores).
    grows: bool,
    /// Largura desenhada da última vez, em pixels.
    shown: f32,
}

impl Column {
    fn new(id: TileId, frac: f32, grows: bool) -> Self {
        Self {
            tiles: vec![id],
            focus: 0,
            frac,
            base: frac,
            sized: false,
            grows,
            shown: 0.0,
        }
    }
}

#[derive(Default, Debug)]
pub struct Strip {
    cols: Vec<Column>,
    focus: usize,
    scroll: f32,
    zoom: bool,
    width: f32,
}

impl Strip {
    pub fn is_empty(&self) -> bool {
        self.cols.is_empty()
    }

    pub fn zoomed(&self) -> bool {
        self.zoom
    }

    /// Todos os tiles, da esquerda para a direita e de cima para baixo.
    pub fn ids(&self) -> impl Iterator<Item = TileId> + '_ {
        self.cols.iter().flat_map(|c| c.tiles.iter().copied())
    }

    /// Os tiles de cada coluna, da esquerda para a direita.
    pub fn columns(&self) -> impl Iterator<Item = &[TileId]> {
        self.cols.iter().map(|c| c.tiles.as_slice())
    }

    pub fn focused(&self) -> Option<TileId> {
        self.cols.get(self.focus).map(|c| c.tiles[c.focus])
    }

    /// Largura de cada coluna (parte da tela) e se foi a pessoa que escolheu.
    pub fn widths(&self) -> impl Iterator<Item = (f32, bool)> {
        self.cols.iter().map(|c| (c.frac, c.sized))
    }

    /// Refaz as colunas com estes tiles. Os que não forem citados vão para o fim.
    pub fn arrange(&mut self, columns: Vec<(Vec<TileId>, f32, bool)>) {
        let focused = self.focused();
        let mut new = Vec::new();
        for (ids, frac, sized) in columns {
            let known = |id: &TileId| self.find(*id).is_some();
            let tiles: Vec<_> = ids.into_iter().filter(known).collect();
            let Some((old, _)) = tiles.first().and_then(|id| self.find(*id)) else {
                continue;
            };
            let old = &self.cols[old];
            new.push(Column {
                tiles,
                focus: 0,
                frac: frac.clamp(MIN_FRAC, 1.0),
                base: old.base,
                sized,
                grows: old.grows,
                shown: 0.0,
            });
        }
        let placed: Vec<_> = new.iter().flat_map(|c| c.tiles.clone()).collect();
        for mut c in std::mem::take(&mut self.cols) {
            c.tiles.retain(|id| !placed.contains(id));
            c.focus = 0;
            if !c.tiles.is_empty() {
                new.push(c);
            }
        }
        self.cols = new;
        self.focus = 0;
        if let Some(id) = focused {
            self.focus_id(id);
        }
    }

    fn find(&self, id: TileId) -> Option<(usize, usize)> {
        self.cols
            .iter()
            .enumerate()
            .find_map(|(ci, c)| c.tiles.iter().position(|t| *t == id).map(|ti| (ci, ti)))
    }

    pub fn focus_id(&mut self, id: TileId) {
        if let Some((ci, ti)) = self.find(id) {
            if self.focused() != Some(id) {
                self.zoom = false;
            }
            self.focus = ci;
            self.cols[ci].focus = ti;
        }
    }

    /// Coluna nova logo depois do tile `after` (ou no começo, se for `None`).
    pub fn insert(&mut self, id: TileId, after: Option<TileId>, frac: f32, grows: bool) {
        let at = after.and_then(|a| self.find(a)).map_or(0, |(ci, _)| ci + 1);
        self.cols.insert(at, Column::new(id, frac, grows));
        self.focus = at;
        self.zoom = false;
    }

    /// Empilha embaixo do tile focado.
    pub fn stack(&mut self, id: TileId, frac: f32) {
        self.zoom = false;
        match self.cols.get_mut(self.focus) {
            Some(c) => {
                c.focus += 1;
                c.tiles.insert(c.focus, id);
            }
            None => self.insert(id, None, frac, false),
        }
    }

    pub fn remove(&mut self, id: TileId) {
        let Some((ci, ti)) = self.find(id) else {
            return;
        };
        if self.focused() == Some(id) {
            self.zoom = false;
        }
        let c = &mut self.cols[ci];
        c.tiles.remove(ti);
        if c.tiles.is_empty() {
            self.cols.remove(ci);
            if self.focus >= ci {
                self.focus = self.focus.saturating_sub(1);
            }
        } else if c.focus >= ti {
            c.focus = c.focus.saturating_sub(1);
        }
    }

    pub fn move_focus(&mut self, dir: Dir) {
        let last = self.cols.len().saturating_sub(1);
        let Some(c) = self.cols.get_mut(self.focus) else {
            return;
        };
        match dir {
            Dir::Left => self.focus = self.focus.saturating_sub(1),
            Dir::Right => self.focus = (self.focus + 1).min(last),
            Dir::Up => c.focus = c.focus.saturating_sub(1),
            Dir::Down => c.focus = (c.focus + 1).min(c.tiles.len() - 1),
        }
    }

    pub fn move_tile(&mut self, dir: Dir) {
        let i = self.focus;
        let last = self.cols.len().saturating_sub(1);
        let Some(c) = self.cols.get_mut(i) else {
            return;
        };
        match dir {
            Dir::Up if c.focus > 0 => {
                c.tiles.swap(c.focus, c.focus - 1);
                c.focus -= 1;
            }
            Dir::Down if c.focus + 1 < c.tiles.len() => {
                c.tiles.swap(c.focus, c.focus + 1);
                c.focus += 1;
            }
            Dir::Up | Dir::Down => {}
            // tile empilhado movido para o lado vira coluna própria
            Dir::Left | Dir::Right if c.tiles.len() > 1 => {
                let id = c.tiles.remove(c.focus);
                c.focus = c.focus.min(c.tiles.len() - 1);
                let (frac, grows) = (c.base, c.grows);
                let at = if dir == Dir::Left { i } else { i + 1 };
                self.cols.insert(at, Column::new(id, frac, grows));
                self.focus = at;
            }
            Dir::Left if i > 0 => {
                self.cols.swap(i, i - 1);
                self.focus = i - 1;
            }
            Dir::Right if i < last => {
                self.cols.swap(i, i + 1);
                self.focus = i + 1;
            }
            Dir::Left | Dir::Right => {}
        }
    }

    pub fn resize(&mut self, delta: f32) {
        if self.zoom || self.width <= 0.0 {
            return;
        }
        let width = self.width;
        let Some(c) = self.cols.get_mut(self.focus) else {
            return;
        };
        // parte da largura que aparece na tela (pode ter ganhado a sobra)
        if c.shown > 0.0 {
            c.frac = (c.shown + GAP) / (width + GAP);
        }
        c.frac = (c.frac + delta).clamp(MIN_FRAC, 1.0);
        c.sized = true;
    }

    pub fn reset_sizes(&mut self) {
        for c in &mut self.cols {
            c.frac = c.base;
            c.sized = false;
        }
    }

    pub fn toggle_zoom(&mut self) {
        self.zoom = !self.zoom && !self.cols.is_empty();
    }

    /// Posição de cada tile numa tela `w` x `h`. Os que estão fora da tela
    /// também vêm, com x negativo ou maior que `w`.
    pub fn layout(&mut self, w: f32, h: f32) -> Vec<(TileId, Rect)> {
        self.width = w;
        if self.cols.is_empty() {
            return Vec::new();
        }
        let mut widths: Vec<f32> = self
            .cols
            .iter()
            .map(|c| (c.frac * (w + GAP) - GAP).max(MIN_WIDTH).min(w))
            .collect();
        let gaps = GAP * (widths.len() - 1) as f32;
        let rest = w - gaps - widths.iter().sum::<f32>();
        if rest > 0.0 {
            widths[self.filler()] += rest;
        }
        for (c, width) in self.cols.iter_mut().zip(&widths) {
            c.shown = *width;
        }

        // rola só o necessário para o tile focado caber
        let total = gaps + widths.iter().sum::<f32>();
        let left: f32 = widths[..self.focus].iter().map(|x| x + GAP).sum();
        let right = left + widths[self.focus];
        self.scroll = self
            .scroll
            .max(right - w)
            .min(left)
            .clamp(0.0, (total - w).max(0.0));

        let zoomed = self.zoom.then(|| self.focused()).flatten();
        let mut out = Vec::new();
        let mut x = -self.scroll;
        for (c, width) in self.cols.iter().zip(&widths) {
            let n = c.tiles.len() as f32;
            let each = ((h - GAP * (n - 1.0)) / n).max(1.0);
            for (i, id) in c.tiles.iter().enumerate() {
                let rect = if zoomed == Some(*id) {
                    Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    }
                } else {
                    Rect {
                        x,
                        y: i as f32 * (each + GAP),
                        w: *width,
                        h: each,
                    }
                };
                out.push((*id, rect));
            }
            x += width + GAP;
        }
        out
    }

    /// Quem recebe o espaço que sobra na tela: o último editor, mas nunca a
    /// coluna focada que você redimensionou (senão o resize não faria nada).
    fn filler(&self) -> usize {
        let last = self.cols.len() - 1;
        let locked = self.cols[self.focus].sized.then_some(self.focus);
        if let Some(i) = self
            .cols
            .iter()
            .enumerate()
            .rposition(|(i, c)| c.grows && Some(i) != locked)
        {
            return i;
        }
        match locked {
            Some(f) if f < last => f + 1,
            Some(f) if f > 0 => f - 1,
            _ => last,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 0.05;
    const W: f32 = 1400.0;
    const H: f32 = 800.0;

    fn rect(s: &mut Strip, id: TileId) -> Rect {
        s.layout(W, H)
            .into_iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
    }

    fn visible(r: Rect) -> bool {
        r.x >= -0.01 && r.x + r.w <= W + 0.01
    }

    /// explorador (1), editor (2) e terminal (3)
    fn three() -> Strip {
        let mut s = Strip::default();
        s.insert(1, None, 0.15, false);
        s.insert(2, Some(1), 0.50, true);
        s.insert(3, Some(2), 0.35, false);
        s
    }

    #[test]
    fn refaz_as_colunas() {
        let mut s = three();
        s.arrange(vec![(vec![3, 1], 0.4, true), (vec![9], 0.5, false)]);
        let all: Vec<_> = s.columns().map(<[_]>::to_vec).collect();
        assert_eq!(all, [vec![3, 1], vec![2]]);
        assert_eq!(s.widths().next(), Some((0.4, true)));
        // o foco segue o mesmo tile
        assert_eq!(s.focused(), Some(3));
    }

    #[test]
    fn um_tile_ocupa_a_tela() {
        let mut s = Strip::default();
        s.insert(1, None, 0.15, false);
        assert_eq!(
            rect(&mut s, 1),
            Rect {
                x: 0.0,
                y: 0.0,
                w: W,
                h: H
            }
        );
    }

    #[test]
    fn tres_tiles_preenchem_a_tela_sem_sobrepor() {
        let mut s = three();
        let l = s.layout(W, H);
        assert!((l[2].1.x + l[2].1.w - W).abs() < 0.5);
        for p in l.windows(2) {
            assert!((p[0].1.x + p[0].1.w + GAP - p[1].1.x).abs() < 0.5);
        }
    }

    #[test]
    fn foco_sempre_fica_visivel() {
        let mut s = three();
        for id in 4..9 {
            s.insert(id, Some(id - 1), 0.5, true);
            assert!(visible(rect(&mut s, id)));
        }
        for _ in 0..10 {
            s.move_focus(Dir::Left);
            let f = s.focused().unwrap();
            assert!(visible(rect(&mut s, f)));
        }
        assert_eq!(s.focused(), Some(1));
        assert!(!visible(rect(&mut s, 8)));
    }

    #[test]
    fn redimensionar_sempre_muda_o_tile_focado() {
        for id in 1..=3 {
            let mut s = three();
            s.focus_id(id);
            let before = rect(&mut s, id).w;
            s.resize(STEP);
            let bigger = rect(&mut s, id).w;
            assert!(bigger > before + 30.0, "tile {id}: {before} -> {bigger}");
            s.resize(-STEP);
            assert!(rect(&mut s, id).w < bigger - 30.0);
            s.reset_sizes();
            assert!((rect(&mut s, id).w - before).abs() < 0.5);
        }
    }

    #[test]
    fn crescer_mantem_a_borda_esquerda() {
        let mut s = three();
        s.focus_id(2);
        let x = rect(&mut s, 2).x;
        s.resize(STEP);
        assert_eq!(rect(&mut s, 2).x, x);
    }

    #[test]
    fn empilhar_e_separar() {
        let mut s = three();
        s.stack(4, 0.35);
        let (a, b) = (rect(&mut s, 3), rect(&mut s, 4));
        assert_eq!(a.x, b.x);
        assert!((a.h + GAP + b.h - H).abs() < 0.5);
        s.move_tile(Dir::Up);
        assert_eq!(s.ids().collect::<Vec<_>>(), [1, 2, 4, 3]);
        s.move_tile(Dir::Right);
        assert_eq!(s.ids().collect::<Vec<_>>(), [1, 2, 3, 4]);
        assert!(rect(&mut s, 4).x > rect(&mut s, 3).x);
        assert_eq!(s.focused(), Some(4));
    }

    #[test]
    fn mover_colunas() {
        let mut s = three();
        s.move_tile(Dir::Left);
        assert_eq!(s.ids().collect::<Vec<_>>(), [1, 3, 2]);
        assert_eq!(s.focused(), Some(3));
        s.move_tile(Dir::Left);
        s.move_tile(Dir::Left);
        assert_eq!(s.ids().collect::<Vec<_>>(), [3, 1, 2]);
    }

    #[test]
    fn tela_cheia_vai_e_volta() {
        let mut s = three();
        let before = rect(&mut s, 3);
        s.toggle_zoom();
        assert_eq!(
            rect(&mut s, 3),
            Rect {
                x: 0.0,
                y: 0.0,
                w: W,
                h: H
            }
        );
        s.toggle_zoom();
        assert_eq!(rect(&mut s, 3), before);
    }

    #[test]
    fn fechar_leva_o_foco_para_o_vizinho() {
        let mut s = three();
        s.remove(3);
        assert_eq!(s.focused(), Some(2));
        s.focus_id(1);
        s.remove(2); // fechar outro tile não muda o foco
        assert_eq!(s.focused(), Some(1));
        s.remove(1);
        assert!(s.is_empty() && s.focused().is_none());
        assert!(s.layout(W, H).is_empty());
    }
}
