//! As notas no disco, sem tela: cada uma é um arquivo `.md` com o título no nome.

use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Maior que isto não é uma nota.
const MAX: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub path: PathBuf,
    pub text: String,
    pub changed: SystemTime,
}

/// A primeira linha com algo escrito, sem os sinais de título e de lista.
pub fn title(text: &str) -> String {
    let mut lines = text.lines().map(clean).filter(|l| !l.is_empty());
    let title: String = lines.next().unwrap_or_default().chars().take(120).collect();
    if title.is_empty() {
        "Nota nova".into()
    } else {
        title
    }
}

/// O que vem depois do título.
pub fn preview(text: &str) -> String {
    let lines = text.lines().map(clean).filter(|l| !l.is_empty());
    lines
        .skip(1)
        .take(1)
        .flat_map(|l| l.chars().take(120))
        .collect()
}

fn clean(line: &str) -> &str {
    let line = line.trim().trim_start_matches('#').trim_start();
    let marks = ["- [ ]", "- [x]", "- [X]", "- ", "* "];
    let rest = marks.iter().find_map(|m| line.strip_prefix(m));
    rest.unwrap_or(line).trim()
}

/// O título como nome de arquivo.
fn file_name(text: &str) -> String {
    let plain = |c: char| match c {
        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
        c if c.is_control() => ' ',
        c => c,
    };
    let name: String = title(text).chars().map(plain).take(60).collect();
    // com ponto na frente, o arquivo ficaria oculto
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        "Nota nova".into()
    } else {
        name.into()
    }
}

/// Um nome que ainda não existe: "Ideias", "Ideias 2"...
fn names(folder: &Path, text: &str) -> impl Iterator<Item = PathBuf> {
    let (folder, name) = (folder.to_path_buf(), file_name(text));
    (1..).map(move |n| match n {
        1 => folder.join(format!("{name}.md")),
        n => folder.join(format!("{name} {n}.md")),
    })
}

pub fn read(path: &Path) -> io::Result<String> {
    Ok(std::fs::read_to_string(path)?.replace("\r\n", "\n"))
}

fn changed(path: &Path) -> SystemTime {
    let time = std::fs::metadata(path).and_then(|m| m.modified());
    time.unwrap_or(SystemTime::UNIX_EPOCH)
}

/// As notas da pasta, da que mudou por último para a mais antiga. Sem a pasta, nenhuma.
pub fn list(folder: &Path) -> io::Result<Vec<Note>> {
    let entries = match std::fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut notes: Vec<Note> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            let meta = std::fs::metadata(&path).ok()?;
            let fits = meta.is_file() && meta.len() <= MAX;
            if hidden || !fits || path.extension().is_none_or(|e| e != "md") {
                return None;
            }
            Some(Note {
                text: read(&path).ok()?,
                changed: meta.modified().ok()?,
                path,
            })
        })
        .collect();
    sort(&mut notes);
    Ok(notes)
}

pub fn sort(notes: &mut [Note]) {
    notes.sort_by(|a, b| b.changed.cmp(&a.changed).then(a.path.cmp(&b.path)));
}

/// Cria um arquivo para a nota. Nunca escreve por cima de outro.
pub fn create(folder: &Path, text: &str) -> io::Result<Note> {
    std::fs::create_dir_all(folder)?;
    for path in names(folder, text) {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(text.as_bytes())?;
                let (text, changed) = (text.into(), changed(&path));
                return Ok(Note {
                    path,
                    text,
                    changed,
                });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("os nomes não acabam")
}

/// Grava a nota. `old` é o que estava no disco da última vez: se outro programa mexeu
/// nela depois disso, nada é perdido, e o texto daqui vai para uma nota nova.
/// Devolve `true` nesse caso.
pub fn save(path: &Path, old: &str, text: &str) -> io::Result<(Note, bool)> {
    let folder = path.parent().unwrap_or(Path::new("."));
    match read(path) {
        // apagada por fora, mas a pessoa continuou escrevendo
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((create(folder, text)?, false)),
        Err(e) => return Err(e),
        Ok(now) if now != old && now != text => return Ok((create(folder, text)?, true)),
        Ok(_) => {}
    }
    // troca de uma vez: se o computador desligar no meio, fica a anterior
    let new = folder.join(format!(".nota-{}.tmp", std::process::id()));
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path)?;
    let note = Note {
        path: path.into(),
        text: text.into(),
        changed: changed(path),
    };
    Ok((note, false))
}

/// Dá ao arquivo o nome do título. Devolve onde ele ficou.
pub fn rename(path: &Path, text: &str) -> PathBuf {
    let (Some(folder), Some(now)) = (path.parent(), path.file_stem()) else {
        return path.into();
    };
    let (want, now) = (file_name(text), now.to_string_lossy());
    // "Ideias 2" já é o nome certo de "Ideias", se houver outra
    let number = now.strip_prefix(&want).map(str::trim_start);
    if number.is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())) {
        return path.into();
    }
    let free = names(folder, text).find(|p| !p.exists());
    match free {
        Some(to) if std::fs::rename(path, &to).is_ok() => to,
        _ => path.into(),
    }
}

/// Há quanto tempo, em poucas letras.
pub fn ago(time: SystemTime) -> String {
    let past: Duration = time.elapsed().unwrap_or_default();
    let m = past.as_secs() / 60;
    match (m, m / 60, m / 60 / 24) {
        (0, ..) => "agora".into(),
        (m, 0, _) => format!("{m} min"),
        (_, h, 0) => format!("{h} h"),
        (_, _, 1) => "1 dia".into(),
        (_, _, d) => format!("{d} dias"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titulo_e_nome() {
        assert_eq!(title("\n# Compras\n- pão"), "Compras");
        assert_eq!(preview("\n# Compras\n\n- [ ] pão\nx"), "pão");
        assert_eq!(title(" \n"), "Nota nova");
        assert_eq!(title("- [ ] \n- [ ] pão"), "pão");
        assert_eq!(file_name("../a/b: c"), "-a-b- c");
        assert_eq!(file_name("..."), "Nota nova");
    }

    #[test]
    fn nunca_perde_texto() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("notas");
        assert_eq!(list(&d).unwrap(), []);
        let a = create(&d, "Ideias\num").unwrap();
        let b = create(&d, "Ideias\ndois").unwrap();
        assert!(a.path.ends_with("Ideias.md") && b.path.ends_with("Ideias 2.md"));

        let (a, copied) = save(&a.path, &a.text, "Ideias\ntrês").unwrap();
        assert!(!copied);
        // outro programa mexeu: os dois textos ficam
        std::fs::write(&a.path, "Ideias\ndo claude").unwrap();
        let (mine, copied) = save(&a.path, &a.text, "Ideias\nmeu").unwrap();
        assert!(copied && mine.path.ends_with("Ideias 3.md"));
        assert_eq!(read(&a.path).unwrap(), "Ideias\ndo claude");
        assert_eq!(read(&mine.path).unwrap(), "Ideias\nmeu");

        // apagada por fora: volta
        std::fs::remove_file(&b.path).unwrap();
        save(&b.path, &b.text, "Ideias\ndois!").unwrap();
        assert_eq!(list(&d).unwrap().len(), 3);
        let all = std::fs::read_dir(&d).unwrap().count();
        assert_eq!(all, 3, "não sobram arquivos provisórios");
    }

    #[test]
    fn nome_acompanha_o_titulo() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        create(d, "Ideias").unwrap();
        let b = create(d, "Ideias").unwrap();
        assert_eq!(rename(&b.path, "Ideias\nx"), b.path);
        assert_eq!(rename(&b.path, "Compras"), d.join("Compras.md"));
        let c = create(d, "Com").unwrap();
        assert_eq!(rename(&c.path, "Compras"), d.join("Compras 2.md"));
    }

    #[test]
    fn so_notas_na_lista() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for name in ["a.md", "b.txt", ".c.md"] {
            std::fs::write(d.join(name), "x").unwrap();
        }
        std::fs::write(d.join("d.md"), [0xff, 0xfe]).unwrap();
        std::fs::create_dir(d.join("e.md")).unwrap();
        let notes = list(d).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(ago(notes[0].changed), "agora");
    }
}
