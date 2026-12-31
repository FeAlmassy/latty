//! Lista os arquivos de um projeto, para a busca pelo nome.

use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use ignore::WalkBuilder;

/// Limite para a busca não ficar presa numa pasta gigante.
const MAX: usize = 50_000;

/// Caminhos a partir de `root`, os mais rasos primeiro. Pula o que o `.gitignore`
/// manda pular. O segundo valor diz se parou no limite.
pub fn list(root: &Path, home: Option<&Path>, stop: &AtomicBool) -> (Vec<String>, bool) {
    // na pasta do usuário, o que está oculto e a Library são coisas de programas
    let at_home = home == Some(root);
    let mut walk = WalkBuilder::new(root);
    walk.hidden(at_home).filter_entry(move |e| {
        let name = e.file_name().to_string_lossy();
        let skip = match e.depth() {
            1 if at_home => ["Library", "Music", "Movies", "Pictures"].contains(&&*name),
            _ => false,
        };
        !skip && name != ".git" && name != ".DS_Store"
    });
    let mut files = Vec::new();
    let mut cut = false;
    for entry in walk.build().flatten() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if entry.file_type().is_none_or(|t| t.is_dir()) {
            continue;
        }
        if files.len() == MAX {
            cut = true;
            break;
        }
        if let Ok(path) = entry.path().strip_prefix(root) {
            files.push(path.to_string_lossy().into_owned());
        }
    }
    files.sort_by_cached_key(|f| (f.matches('/').count(), f.to_lowercase()));
    (files, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respeita_o_gitignore() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for d in [".git", "target", "src", "Library"] {
            std::fs::create_dir(root.join(d)).unwrap();
        }
        for f in [
            ".git/x",
            "target/lixo",
            "src/z.rs",
            "Library/l",
            ".env",
            "b.txt",
        ] {
            std::fs::write(root.join(f), "").unwrap();
        }
        std::fs::write(root.join(".gitignore"), "/target\n").unwrap();
        let go = AtomicBool::new(false);
        let (files, cut) = list(root, None, &go);
        assert_eq!(
            files,
            [".env", ".gitignore", "b.txt", "Library/l", "src/z.rs"]
        );
        assert!(!cut);
        assert_eq!(list(root, Some(root), &go).0, ["b.txt", "src/z.rs"]);
        assert!(list(root, None, &AtomicBool::new(true)).0.is_empty());
    }
}
