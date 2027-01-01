//! Pular para um ponto da tela: a pessoa digita as primeiras letras de onde
//! quer ir, cada lugar igual ganha uma letra, e apertar essa letra leva até lá.

use std::ops::Range;

/// As mais fáceis de alcançar primeiro.
const LABELS: &str = "asdfghjklqwertyuiopzxcvbnm";

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Os lugares de `text` (que começa em `base`) iguais ao que foi digitado, do
/// mais perto do cursor ao mais longe, com a letra que leva a cada um. Uma
/// letra que ainda pode continuar a busca nunca vira atalho.
pub fn marks(
    text: &str,
    base: usize,
    typed: &str,
    cursor: usize,
) -> Vec<(Range<usize>, Option<char>)> {
    let want: Vec<char> = typed.chars().map(fold).collect();
    if want.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, fold(c))).collect();
    let mut next = Vec::new();
    let mut found = Vec::new();
    for (i, part) in chars.windows(want.len()).enumerate() {
        if part.iter().map(|(_, c)| c).eq(&want) {
            let after = chars.get(i + want.len());
            next.extend(after.map(|(_, c)| *c));
            let end = after.map_or(text.len(), |(at, _)| *at);
            found.push(base + part[0].0..base + end);
        }
    }
    found.sort_by_key(|r| r.start.abs_diff(cursor));
    let mut labels = LABELS.chars().filter(|c| !next.contains(c));
    found.into_iter().map(|r| (r, labels.next())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letras_dos_lugares() {
        // "sa" aparece 2 vezes; "l" e "i" continuam a busca, então não servem
        let found = marks("saldo = Saida", 100, "sa", 109);
        assert_eq!(found, [(108..110, Some('a')), (100..102, Some('s'))]);
        let all = marks("la lb li", 0, "l", 0);
        assert!(
            all.iter()
                .all(|(_, l)| !['a', 'b', 'i'].contains(&l.unwrap()))
        );
        assert_eq!(marks("é aqui", 0, "aq", 0), [(3..5, Some('a'))]);
        assert!(marks("abc", 0, "", 0).is_empty());
        assert!(marks("abc", 0, "abcd", 0).is_empty());
        // mais lugares que letras: os de longe esperam digitar mais
        assert_eq!(marks(&"a ".repeat(40), 0, "a", 0)[30].1, None);
    }
}
