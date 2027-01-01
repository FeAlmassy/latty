//! Busca que aceita pedaços e ignora acentos: "wrks" acha "src/workspace.rs".

fn unaccent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        // o Mac pode guardar o acento como um caractere separado
        '\u{300}'..='\u{36f}' => '\0',
        c => c,
    }
}

/// Uma letra só, minúscula e sem acento. `None` se ela for só o acento.
pub fn plain(c: char) -> Option<char> {
    if c.is_ascii() {
        return Some(c.to_ascii_lowercase());
    }
    let c = unaccent(c.to_lowercase().next().unwrap_or(c));
    (c != '\0').then_some(c)
}

/// Minúsculas e sem acento.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(unaccent)
        .filter(|c| *c != '\0')
        .collect()
}

/// As letras aparecem nessa ordem?
fn scattered(term: &str, text: &str) -> bool {
    let mut text = text.chars();
    term.chars().all(|c| text.any(|t| t == c))
}

fn score_term(term: &str, text: &str) -> Option<i32> {
    let name = text.rsplit('/').next().unwrap_or(text);
    let whole = |rest: &str| rest.is_empty() || rest.starts_with(['.', ' ']);
    if let Some(rest) = name.strip_prefix(term) {
        return Some(if whole(rest) { 1000 } else { 900 });
    }
    if let Some(i) = name.find(term) {
        let word = !name[..i].ends_with(char::is_alphanumeric);
        return Some(if word { 800 } else { 700 });
    }
    if text.contains(term) {
        return Some(500);
    }
    if scattered(term, name) {
        return Some(300);
    }
    scattered(term, text).then_some(100)
}

/// Quanto maior, melhor. `None` se não combina. Os dois já passados por `fold`.
/// Com espaços, cada pedaço precisa combinar.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let mut total = 0;
    for term in query.split_whitespace() {
        total += score_term(term, text)?;
    }
    // no empate, o mais curto
    Some(total * 1000 - text.len() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best<'a>(query: &str, items: &[&'a str]) -> Vec<&'a str> {
        let mut found: Vec<_> = items
            .iter()
            .filter_map(|t| Some((score(&fold(query), &fold(t))?, *t)))
            .collect();
        found.sort_by_key(|(s, _)| -s);
        found.into_iter().map(|(_, t)| t).collect()
    }

    #[test]
    fn ordem_dos_resultados() {
        let files = [
            "src/domain/x.rs",
            "docs/main-old.md",
            "src/main.rs",
            "a/remain.rs",
        ];
        assert_eq!(
            best("main", &files),
            [
                "src/main.rs",
                "docs/main-old.md",
                "a/remain.rs",
                "src/domain/x.rs"
            ]
        );
        assert_eq!(
            best("wrks", &["src/workspace.rs", "b.rs"]),
            ["src/workspace.rs"]
        );
        assert_eq!(best("src main", &files)[0], "src/main.rs");
        assert!(best("zzz", &files).is_empty());
        assert_eq!(best("", &files).len(), 4);
    }

    #[test]
    fn acentos_nao_importam() {
        assert_eq!(best("acao", &["Ação.txt"]), ["Ação.txt"]);
        assert_eq!(best("AÇÃO", &["ac\u{327}a\u{303}o.txt"]).len(), 1);
    }
}
