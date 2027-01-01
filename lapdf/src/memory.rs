//! O que fica guardado de cada livro: onde a pessoa parou e as páginas marcadas.
//! Um arquivo por livro. O PDF nunca é tocado.

use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::pages::Place;

/// Onde guardar. Só o programa de verdade define; sem isto, nada é guardado.
pub struct Folder(pub PathBuf);

impl gpui::Global for Folder {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub path: PathBuf,
    /// Páginas contadas a partir de 0.
    pub place: Place,
    pub zoom: f32,
    pub marks: BTreeSet<usize>,
}

fn read(file: &Path) -> Option<Book> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

fn file(folder: &Path, key: &str) -> PathBuf {
    folder.join(format!("{key}.json"))
}

/// O que se sabe do livro. Se o conteúdo mudou (uma edição nova por cima da antiga), vale
/// o que estava guardado do mesmo caminho.
pub fn load(folder: &Path, key: &str, path: &Path) -> Option<Book> {
    read(&file(folder, key)).or_else(|| {
        let all = std::fs::read_dir(folder).ok()?.flatten();
        let same = all.filter_map(|e| {
            let book = read(&e.path()).filter(|b| b.path == path)?;
            Some((e.metadata().ok()?.modified().ok()?, book))
        });
        same.max_by_key(|(when, _)| *when).map(|(_, book)| book)
    })
}

/// Muda o que está guardado. Lê de novo antes, porque o livro pode estar aberto em outra
/// janela, e uma não pode apagar as marcas da outra.
pub fn change(
    folder: &Path,
    key: &str,
    now: &Book,
    change: impl FnOnce(&mut Book),
) -> io::Result<Book> {
    let file = file(folder, key);
    let mut book = read(&file).unwrap_or_else(|| now.clone());
    book.path = now.path.clone();
    change(&mut book);
    std::fs::create_dir_all(folder)?;
    // troca de uma vez: se o computador desligar no meio, fica a anterior
    let new = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&new, serde_json::to_string_pretty(&book)?)?;
    std::fs::rename(new, file)?;
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_e_reconhece() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().join("pdf");
        let book = Book {
            path: "/a.pdf".into(),
            place: Place { page: 4, part: 0.5 },
            zoom: 1.0,
            marks: [2].into(),
        };
        assert_eq!(load(&dir, "k", &book.path), None);
        change(&dir, "k", &book, |_| ()).unwrap();
        // mudou de nome
        assert_eq!(load(&dir, "k", Path::new("/b.pdf")), Some(book.clone()));
        // mudou por dentro
        assert_eq!(load(&dir, "outro", &book.path), Some(book.clone()));
        assert_eq!(load(&dir, "outro", Path::new("/b.pdf")), None);
        // outra janela marcou a 7 enquanto esta guardava o lugar
        change(&dir, "k", &book, |b| _ = b.marks.insert(7)).unwrap();
        let both = change(&dir, "k", &book, |b| b.place.page = 5).unwrap();
        assert_eq!(both.marks, [2, 7].into());
        assert_eq!(load(&dir, "k", &book.path), Some(both));
    }
}
