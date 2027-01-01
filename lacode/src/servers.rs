//! Qual programa entende cada linguagem, de que pasta ele cuida e onde achá-lo.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::{Value, json};

/// Arch Linux, ou um feito em cima dele, como o Omarchy.
fn arch() -> bool {
    cfg!(target_os = "linux") && Path::new("/etc/arch-release").exists()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Rust,
    Python,
    C,
}

impl Kind {
    pub fn of(language: &str) -> Option<Self> {
        Some(match language {
            "rust" => Kind::Rust,
            "python" => Kind::Python,
            "c" | "cpp" => Kind::C,
            _ => return None,
        })
    }

    pub fn program(self) -> &'static str {
        match self {
            Kind::Rust => "rust-analyzer",
            Kind::Python => "ty",
            Kind::C => "clangd",
        }
    }

    pub fn args(self) -> &'static [&'static str] {
        match self {
            Kind::Rust => &[],
            Kind::Python => &["server"],
            // sem .clang-format no projeto, não muda o estilo de ninguém
            Kind::C => &["-j=2", "--fallback-style=none", "--log=error"],
        }
    }

    /// Arquivos que interessam a ele, pela extensão.
    pub fn reads(self, path: &Path) -> bool {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match self {
            Kind::Rust => ["rs", "toml"].contains(&ext),
            Kind::Python => ["py", "pyi", "toml"].contains(&ext),
            Kind::C => ["c", "h", "cc", "cpp", "cxx", "hpp", "hh"].contains(&ext),
        }
    }

    pub fn how_to_install(self) -> &'static str {
        match self {
            Kind::Rust if arch() => "sudo pacman -S rust-analyzer",
            Kind::Rust => "rustup component add rust-analyzer",
            Kind::Python if cfg!(target_os = "macos") => "brew install ty ruff",
            Kind::Python if arch() => "sudo pacman -S ty ruff",
            Kind::Python => "pipx install ty ruff",
            Kind::C if cfg!(target_os = "macos") => "xcode-select --install",
            Kind::C if arch() => "sudo pacman -S clang",
            Kind::C => "sudo apt install clangd",
        }
    }

    pub fn options(self, file: &Path, root: &Path) -> Value {
        match self {
            Kind::Rust => {
                let mut options = json!({
                    // só analisa o que for aberto, em vez de tudo ao começar
                    "cachePriming": { "enable": false },
                    "lru": { "capacity": 64 },
                    "numThreads": 3,
                });
                if !root.join("Cargo.toml").exists() {
                    options["detachedFiles"] = json!([file]);
                }
                options
            }
            _ => json!({}),
        }
    }

    /// Pasta do projeto a que o arquivo pertence.
    pub fn root(self, file: &Path) -> PathBuf {
        let folder = file.parent().unwrap_or(Path::new("/"));
        let nearest = |marks: &[&str]| {
            folder
                .ancestors()
                .find(|d| marks.iter().any(|m| d.join(m).exists()))
        };
        let found = match self {
            Kind::Rust => return cargo_root(folder).unwrap_or(folder.into()),
            Kind::Python => nearest(&["pyproject.toml", "setup.py", "requirements.txt", ".venv"])
                .or_else(|| nearest(&[".git"])),
            Kind::C => nearest(&["compile_commands.json", "compile_flags.txt", ".clangd"])
                .or_else(|| nearest(&[".git"])),
        };
        found.unwrap_or(folder).into()
    }
}

/// O pacote pode dizer que faz parte de um conjunto em outra pasta, como a lacode
/// faz com o latty: um programa só cuida de todos.
fn cargo_root(folder: &Path) -> Option<PathBuf> {
    let manifest = |d: &Path| std::fs::read_to_string(d.join("Cargo.toml")).ok();
    let nearest = folder.ancestors().find(|d| d.join("Cargo.toml").exists())?;
    let elsewhere = manifest(nearest)?.lines().find_map(|l| {
        let (key, value) = l.split_once('=')?;
        let path = value.trim().strip_prefix('"')?.split('"').next()?;
        (key.trim() == "workspace").then(|| nearest.join(path))
    });
    if let Some(root) = elsewhere.and_then(|p| p.canonicalize().ok()) {
        return Some(root);
    }
    let whole = folder
        .ancestors()
        .find(|d| manifest(d).is_some_and(|t| t.lines().any(|l| l.trim() == "[workspace]")));
    Some(whole.unwrap_or(nearest).into())
}

/// Código de bibliotecas: dá para ler e navegar, não para mudar.
pub fn is_library(path: &Path) -> bool {
    let p = path.to_string_lossy();
    [
        "/.cargo/registry/",
        "/.cargo/git/",
        "/lib/rustlib/",
        "/site-packages/",
        "/ty/vendored/",
        "/CommandLineTools/",
        "/Xcode.app/",
        "/usr/include/",
    ]
    .iter()
    .any(|part| p.contains(part))
}

/// O PATH do terminal da pessoa. Aberto pelo Dock, o app só recebe o básico, e
/// não acharia nem o Rust.
pub fn user_path() -> String {
    let ours = std::env::var("PATH").unwrap_or_default();
    let shell = std::env::var("SHELL").unwrap_or("/bin/sh".into());
    let out = Command::new(shell)
        .args(["-l", "-i", "-c", "printf '\\n<PATH>%s</PATH>\\n' \"$PATH\""])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let path = text.ok().and_then(|t| {
        let (_, rest) = t.split_once("<PATH>")?;
        Some(rest.split_once("</PATH>")?.0.to_string())
    });
    path.filter(|p| !p.is_empty()).unwrap_or(ours)
}

pub fn find(program: &str, path: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path)
        .map(|d| d.join(program))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasta_do_projeto() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let write = |f: &str, t: &str| {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        write("tudo/Cargo.toml", "[workspace]\nmembers = [\"a\"]\n");
        write("tudo/a/Cargo.toml", "[package]\nname = \"a\"\n");
        write(
            "lado/Cargo.toml",
            "[package]\nworkspace = \"../tudo\" # x\n",
        );
        write("so/Cargo.toml", "[package]\nversion.workspace = true\n");
        let r = |k: Kind, f: &str| {
            k.root(&root.join(f))
                .strip_prefix(&root)
                .unwrap()
                .to_owned()
        };
        assert_eq!(r(Kind::Rust, "tudo/a/src/main.rs"), Path::new("tudo"));
        assert_eq!(r(Kind::Rust, "lado/src/lib.rs"), Path::new("tudo"));
        assert_eq!(r(Kind::Rust, "so/src/lib.rs"), Path::new("so"));
        assert_eq!(r(Kind::Rust, "solto/x.rs"), Path::new("solto"));
        write("py/requirements.txt", "");
        assert_eq!(r(Kind::Python, "py/pacote/x.py"), Path::new("py"));
    }

    #[test]
    fn acha_programas() {
        assert_eq!(find("sh", "/nada:/bin"), Some("/bin/sh".into()));
        assert_eq!(find("nao-existe-mesmo", "/bin"), None);
    }
}
