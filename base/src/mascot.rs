//! O latty, o computadorzinho: as mesmas formas do `assets/logo/logo.swift`, sem tela.

/// O que ele está fazendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Asleep,
    Awake,
    Blinking,
    Startled,
    Angry,
}

/// Um retângulo: esquerda, topo, largura, altura (em quadradinhos) e cor.
pub type Block = (f32, f32, f32, f32, u32);

/// Quantos quadradinhos ele ocupa.
pub const COLUMNS: f32 = 20.0;
pub const LINES: f32 = 19.0;

const BODY: u32 = 0xf2e3c9;
const LIGHT: u32 = 0xfff6e3;
const SHADE: u32 = 0xcdb592;
const DARK: u32 = 0x9c8465;
const SCREEN: u32 = 0x1e1e2e;
const GREEN: u32 = 0xa6e3a1;
const RED: u32 = 0xf38ba8;

/// O desenho, do fundo para a frente.
pub fn blocks(mood: Mood) -> Vec<Block> {
    let mut all = vec![
        // pezinhos
        (3.0, 17.0, 2.0, 2.0, SHADE),
        (7.0, 17.0, 2.0, 2.0, SHADE),
        (11.0, 17.0, 2.0, 2.0, SHADE),
        (15.0, 17.0, 2.0, 2.0, SHADE),
        // bracinhos
        (0.0, 7.0, 2.0, 2.0, SHADE),
        (18.0, 7.0, 2.0, 2.0, SHADE),
        // monitor
        (2.0, 0.0, 16.0, 12.0, BODY),
        (2.0, 0.0, 16.0, 1.0, LIGHT),
        (2.0, 11.0, 16.0, 1.0, SHADE),
        (4.0, 2.0, 12.0, 8.0, SCREEN),
        // pescoço
        (5.0, 12.0, 10.0, 1.0, DARK),
        // teclado, com a listra colorida da época
        (0.0, 13.0, 20.0, 4.0, BODY),
        (0.0, 13.0, 20.0, 1.0, LIGHT),
        (0.0, 16.0, 20.0, 1.0, SHADE),
        (2.0, 14.5, 1.0, 1.0, RED),
        (3.0, 14.5, 1.0, 1.0, 0xfab387),
        (4.0, 14.5, 1.0, 1.0, 0xf9e2af),
        (5.0, 14.5, 1.0, 1.0, GREEN),
        (6.0, 14.5, 1.0, 1.0, 0x89b4fa),
        (9.0, 14.5, 1.0, 1.0, DARK),
        (11.0, 14.5, 1.0, 1.0, DARK),
        (13.0, 14.5, 1.0, 1.0, DARK),
        (15.0, 14.5, 3.0, 1.0, DARK),
    ];
    let eyes: &[Block] = match mood {
        Mood::Awake | Mood::Startled => {
            &[(6.0, 3.0, 2.0, 3.0, GREEN), (12.0, 3.0, 2.0, 3.0, GREEN)]
        }
        Mood::Asleep | Mood::Blinking => {
            &[(5.0, 6.0, 3.0, 1.0, GREEN), (12.0, 6.0, 3.0, 1.0, GREEN)]
        }
        // apertados, debaixo das sobrancelhas franzidas
        Mood::Angry => &[
            (5.0, 2.0, 1.0, 1.0, RED),
            (6.0, 3.0, 1.0, 1.0, RED),
            (7.0, 4.0, 1.0, 1.0, RED),
            (14.0, 2.0, 1.0, 1.0, RED),
            (13.0, 3.0, 1.0, 1.0, RED),
            (12.0, 4.0, 1.0, 1.0, RED),
            (6.0, 4.0, 1.0, 2.0, GREEN),
            (7.0, 5.0, 1.0, 1.0, GREEN),
            (13.0, 4.0, 1.0, 2.0, GREEN),
            (12.0, 5.0, 1.0, 1.0, GREEN),
        ],
    };
    let mouth: &[Block] = match mood {
        Mood::Asleep => &[(9.0, 8.0, 2.0, 1.0, GREEN)],
        Mood::Startled => &[(9.0, 7.0, 2.0, 2.0, GREEN)],
        Mood::Awake | Mood::Blinking => &[
            (8.0, 7.0, 1.0, 1.0, GREEN),
            (9.0, 8.0, 2.0, 1.0, GREEN),
            (11.0, 7.0, 1.0, 1.0, GREEN),
        ],
        Mood::Angry => &[
            (8.0, 8.0, 1.0, 1.0, GREEN),
            (9.0, 7.0, 2.0, 1.0, GREEN),
            (11.0, 8.0, 1.0, 1.0, GREEN),
        ],
    };
    all.extend(eyes);
    all.extend(mouth);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_latty_cabe_no_espaco_dele() {
        for mood in [
            Mood::Asleep,
            Mood::Awake,
            Mood::Blinking,
            Mood::Startled,
            Mood::Angry,
        ] {
            for (x, y, w, h, _) in blocks(mood) {
                assert!(x >= 0.0 && y >= 0.0 && x + w <= COLUMNS && y + h <= LINES);
            }
        }
        assert_ne!(blocks(Mood::Asleep), blocks(Mood::Awake));
    }
}
