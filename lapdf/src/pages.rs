//! As contas da rolagem: quais páginas aparecem, e onde. Sem tela.

use serde::{Deserialize, Serialize};

/// Espaço entre uma página e a outra.
pub const GAP: f32 = 12.0;

/// O que está no alto da tela: uma página, e quanto dela já passou (de 0 a 1). Assim o
/// lugar continua o mesmo quando o tile muda de tamanho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub page: usize,
    pub part: f32,
}

impl Place {
    pub fn top(page: usize) -> Self {
        Self { page, part: 0.0 }
    }
}

/// As páginas à mostra, já com a altura de cada uma na tela.
pub struct Column<'a> {
    /// Em ordem; são todas, ou só as marcadas. Nunca vazia.
    pub shown: &'a [usize],
    pub height: &'a dyn Fn(usize) -> f32,
    pub screen: f32,
}

impl Column<'_> {
    /// A posição na lista desta página, ou da seguinte, se ela não estiver à mostra.
    pub fn index(&self, page: usize) -> usize {
        let at = self.shown.partition_point(|p| *p < page);
        at.min(self.shown.len() - 1)
    }

    fn slot(&self, i: usize) -> f32 {
        (self.height)(self.shown[i]) + GAP
    }

    /// Desce (ou sobe) estes pixels, sem passar do começo nem da última página.
    pub fn scroll(&self, from: Place, by: f32) -> Place {
        let mut i = self.index(from.page);
        let part = if self.shown[i] == from.page {
            from.part
        } else {
            0.0
        };
        let mut y = part * self.slot(i) + by;
        while y < 0.0 && i > 0 {
            i -= 1;
            y += self.slot(i);
        }
        let last = self.shown.len() - 1;
        while i < last && y >= self.slot(i) {
            y -= self.slot(i);
            i += 1;
        }
        if i == last {
            // a última sempre pode chegar ao alto, mesmo sobrando espaço embaixo
            y = y.min((self.slot(i) - GAP - self.screen).max(0.0));
        }
        Place {
            page: self.shown[i],
            part: y.max(0.0) / self.slot(i),
        }
    }

    /// As páginas que aparecem, com a distância do alto da tela.
    pub fn visible(&self, place: Place) -> Vec<(usize, f32)> {
        let place = self.scroll(place, 0.0);
        let mut i = self.index(place.page);
        let mut y = -place.part * self.slot(i);
        let mut found = Vec::new();
        while i < self.shown.len() && (y < self.screen || found.is_empty()) {
            found.push((self.shown[i], y));
            y += self.slot(i);
            i += 1;
        }
        found
    }

    /// A página que a pessoa está lendo: a primeira que aparece pela metade, ou que
    /// ocupa metade da tela.
    pub fn current(&self, place: Place) -> usize {
        let seen = self.visible(place);
        let enough = seen.iter().find(|(page, y)| {
            let h = (self.height)(*page);
            let shows = (y + h).min(self.screen) - y.max(0.0);
            shows >= h.min(self.screen) * 0.5 - 1.0
        });
        enough.unwrap_or(&seen[0]).0
    }

    /// Anda de página em página.
    pub fn step(&self, place: Place, by: isize) -> Place {
        let i = self.index(self.current(place));
        let last = self.shown.len() - 1;
        Place::top(self.shown[i.saturating_add_signed(by).min(last)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolagem() {
        let height = |_| 88.0;
        let all: Vec<usize> = (0..10).collect();
        let c = Column {
            shown: &all,
            height: &height,
            screen: 150.0,
        };
        let p = |page, part| Place { page, part };
        assert_eq!(c.scroll(p(0, 0.0), 250.0), p(2, 0.5));
        assert_eq!(c.scroll(p(2, 0.5), -100.0), p(1, 0.5));
        assert_eq!(c.scroll(p(2, 0.5), -999.0), p(0, 0.0));
        assert_eq!(c.scroll(p(2, 0.5), 9999.0), p(9, 0.0));
        assert_eq!(c.visible(p(2, 0.5)), [(2, -50.0), (3, 50.0)]);
        assert_eq!(c.current(p(2, 0.25)), 2);
        assert_eq!(c.current(p(2, 0.75)), 3);
        assert_eq!(c.step(p(2, 0.75), 1), p(4, 0.0));
        assert_eq!(c.step(p(9, 0.0), 1), p(9, 0.0));
        assert_eq!(c.step(p(0, 0.3), -1), p(0, 0.0));
        // a última também pode ser a atual
        assert_eq!(c.current(p(9, 0.0)), 9);
    }

    #[test]
    fn so_as_marcadas() {
        let height = |_| 288.0;
        let c = Column {
            shown: &[3, 7, 20],
            height: &height,
            screen: 100.0,
        };
        assert_eq!(c.step(Place::top(3), 1), Place::top(7));
        // uma que não está na lista vai para a seguinte, do começo
        let odd = Place { page: 8, part: 0.9 };
        assert_eq!(c.scroll(odd, 0.0), Place::top(20));
        assert_eq!(c.scroll(Place::top(99), 0.0), Place::top(20));
        // a última rola até o fim dela
        let end = c.scroll(Place::top(20), 999.0);
        assert!((end.part * 300.0 - 188.0).abs() < 0.01);
    }
}
