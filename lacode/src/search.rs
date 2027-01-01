//! Busca de texto em todos os arquivos do projeto. Ignora maiúsculas e acentos.

use std::{
    ops::Range,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use ignore::WalkState;
use latty_base::fuzzy::fold;

use crate::files;

/// Limite de resultados: mais que isto ninguém lê.
pub const MAX: usize = 1000;
/// Arquivos maiores costumam ser dados, não texto de gente.
const MAX_SIZE: u64 = 2 * 1024 * 1024;
/// Quanto mostrar de uma linha, e quanto antes do achado.
const WIDTH: usize = 160;
const BEFORE: usize = 30;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// A partir da pasta buscada.
    pub path: String,
    /// A partir de 1.
    pub line: u32,
    /// Pedaço da linha em volta do achado.
    pub text: String,
    /// Onde o achado está dentro de `text`.
    pub mark: Option<Range<usize>>,
}

/// Recorta a linha em volta do achado, que começa no byte `at` de `folded`.
fn cut(line: &str, folded: &str, at: usize, query: &str) -> (String, Option<Range<usize>>) {
    let start = folded[..at].chars().count();
    let len = query.chars().count();
    let chars: Vec<char> = line.chars().collect();
    // acento solto (comum no Mac) some no `fold`, e aí as posições não batem
    let exact = chars.len() == folded.chars().count();
    let indent = chars.iter().take_while(|c| c.is_whitespace()).count();
    let from = indent.max(if start > indent + 2 * BEFORE {
        start - BEFORE
    } else {
        0
    });
    let from = from.min(start);
    let mut text = String::from(if from > indent { "…" } else { "" });
    let mut mark = None;
    for (i, c) in chars.iter().enumerate().skip(from).take(WIDTH) {
        if exact && i == start {
            mark = Some(text.len()..text.len());
        }
        text.push(if *c == '\t' { ' ' } else { *c });
        if let Some(m) = &mut mark
            && i < start + len
        {
            m.end = text.len();
        }
    }
    text.truncate(text.trim_end().len());
    // o corte do espaço no final não pode deixar a marca para fora do texto
    let mark = mark
        .map(|m| m.start..m.end.min(text.len()))
        .filter(|m| m.start < m.end);
    (text, mark)
}

fn search_file(path: &Path, name: &str, query: &str) -> Vec<Hit> {
    let small = path.metadata().is_ok_and(|m| m.len() <= MAX_SIZE);
    let Some(text) = small.then(|| std::fs::read(path).ok()).flatten() else {
        return Vec::new();
    };
    if text.contains(&0) {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&text);
    // quase todo código é só ASCII, e aí dá para ir bem mais rápido
    let folded = if text.is_ascii() {
        text.to_ascii_lowercase()
    } else {
        fold(&text)
    };
    if !folded.contains(query) {
        return Vec::new();
    }
    text.lines()
        .zip(folded.lines())
        .zip(1..)
        .filter_map(|((line, folded), n)| {
            let (text, mark) = cut(line, folded, folded.find(query)?, query);
            Some(Hit {
                path: name.into(),
                line: n,
                text,
                mark,
            })
        })
        .take(MAX + 1)
        .collect()
}

/// Linhas que contêm `query`, exatamente nessa ordem de letras. O segundo valor
/// diz se parou no limite.
pub fn search(root: &Path, query: &str, stop: &AtomicBool) -> (Vec<Hit>, bool) {
    let query = fold(query.trim());
    let hits = Mutex::new(Vec::new());
    if query.is_empty() {
        return (Vec::new(), false);
    }
    // vários arquivos ao mesmo tempo, sem tomar o computador inteiro
    let walk = files::walker(root, false).threads(4).build_parallel();
    walk.run(|| {
        Box::new(|entry| {
            if stop.load(Ordering::Relaxed) || hits.lock().unwrap().len() > MAX {
                return WalkState::Quit;
            }
            if let Ok(e) = entry
                && e.file_type().is_some_and(|t| t.is_file())
                && let Ok(name) = e.path().strip_prefix(root)
            {
                let found = search_file(e.path(), &name.to_string_lossy(), &query);
                if !found.is_empty() {
                    hits.lock().unwrap().extend(found);
                }
            }
            WalkState::Continue
        })
    });
    let mut hits = hits.into_inner().unwrap();
    hits.sort_by_cached_key(|h| (files::order(&h.path), h.line));
    let cut = hits.len() > MAX;
    hits.truncate(MAX);
    (hits, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_texto_no_projeto() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for d in [".git", "src", "target"] {
            std::fs::create_dir(root.join(d)).unwrap();
        }
        let write = |f: &str, t: &[u8]| std::fs::write(root.join(f), t).unwrap();
        write(".gitignore", b"/target\n");
        write("target/x.rs", b"Configuracao\n");
        write("binario", b"configuracao\0\n");
        write(
            "src/b.rs",
            b"nada\n\tlet configuracao = 1; // configuracao\r\n",
        );
        write(
            "a.md",
            "# Configuração\noutra CONFIGURAÇÃO aqui\n".as_bytes(),
        );
        let go = AtomicBool::new(false);
        let (hits, cut) = search(root, " configuração ", &go);
        let seen: Vec<_> = hits.iter().map(|h| (h.path.as_str(), h.line)).collect();
        assert_eq!(seen, [("a.md", 1), ("a.md", 2), ("src/b.rs", 2)]);
        assert!(!cut);
        assert_eq!(hits[2].text, "let configuracao = 1; // configuracao");
        for h in &hits {
            assert_eq!(fold(&h.text[h.mark.clone().unwrap()]), "configuracao");
        }
        assert!(search(root, "outra aqui", &go).0.is_empty());
        assert!(search(root, "  ", &go).0.is_empty());
        assert!(search(root, "nada", &AtomicBool::new(true)).0.is_empty());
    }

    #[test]
    fn linhas_compridas_e_limite() {
        let dir = tempfile::tempdir().unwrap();
        let long = format!("{}ALVO{}", "é".repeat(500), "ã".repeat(500));
        std::fs::write(dir.path().join("a"), &long).unwrap();
        std::fs::write(dir.path().join("b"), "ac\u{327}a\u{303}o\n").unwrap();
        let go = AtomicBool::new(false);
        let hit = &search(dir.path(), "alvo", &go).0[0];
        assert!(hit.text.starts_with('…') && hit.text.chars().count() <= WIDTH + 1);
        assert_eq!(&hit.text[hit.mark.clone().unwrap()], "ALVO");
        // acento guardado separado: acha, só não pinta
        let hits = search(dir.path(), "ação", &go).0;
        assert_eq!((hits.len(), &hits[0].mark), (1, &None));
        std::fs::write(dir.path().join("c"), "zz\n".repeat(MAX + 5)).unwrap();
        std::fs::write(dir.path().join("d"), "zz\n".repeat(5)).unwrap();
        let (hits, cut) = search(dir.path(), "zz", &go);
        assert!(hits.len() == MAX && cut);
    }
}
