//! O comando `lacode`, digitado num terminal do latty: pede à janela de onde foi
//! chamado para abrir uma pasta ou um arquivo.

use std::{
    ffi::OsString,
    io::{self, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

use futures::channel::mpsc::{self, UnboundedReceiver};

/// Como o comando `lacode` chama este programa.
pub const OPEN: &str = "--lacode";
/// Onde cada terminal acha a janela em que está.
pub const SOCKET: &str = "LATTY_SOCKET";

/// O endereço desta janela. Vazio nos testes, que não podem falar com um latty aberto.
static HERE: OnceLock<PathBuf> = OnceLock::new();

pub fn here() -> OsString {
    HERE.get().cloned().unwrap_or_default().into()
}

/// Passa a receber pedidos, num endereço só deste processo.
pub fn start(folder: &Path) -> io::Result<UnboundedReceiver<PathBuf>> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    // restos de lattys que já fecharam
    for old in std::fs::read_dir(folder)?.flatten() {
        if UnixStream::connect(old.path())
            .is_err_and(|e| e.kind() == io::ErrorKind::ConnectionRefused)
        {
            std::fs::remove_file(old.path()).ok();
        }
    }
    let path = folder.join(format!("{}.sock", std::process::id()));
    let asked = listen(&path)?;
    HERE.set(path).ok();
    Ok(asked)
}

pub fn listen(path: &Path) -> io::Result<UnboundedReceiver<PathBuf>> {
    let listener = UnixListener::bind(path)?;
    // só a própria pessoa pode pedir
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let (tx, rx) = mpsc::unbounded();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // quem conecta e não fala nada não pode travar os próximos
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut path = Vec::new();
            if stream.take(64 * 1024).read_to_end(&mut path).is_err() || path.is_empty() {
                continue;
            }
            let path = PathBuf::from(OsString::from_vec(path));
            if path.is_absolute() && tx.unbounded_send(path).is_err() {
                return;
            }
        }
    });
    Ok(rx)
}

/// Pede à janela para abrir. Dá erro se ela não existir mais.
pub fn ask(socket: &Path, path: &Path) -> io::Result<()> {
    UnixStream::connect(socket)?.write_all(path.as_os_str().as_bytes())
}
