//! Os comandos `lacode`, `lagit` e `lanotes`, digitados num terminal do latty: pedem à
//! janela de onde foram chamados para abrir uma pasta, um arquivo, o Git de uma pasta ou
//! as notas.

use std::{
    ffi::OsString,
    io::{self, Read, Write},
    net::Shutdown,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::Duration,
};

use futures::channel::mpsc::{self, UnboundedReceiver};

/// Como o comando `lacode` chama este programa.
pub const OPEN: &str = "--lacode";
/// Como o comando `lagit` chama este programa.
pub const OPEN_GIT: &str = "--lagit";
/// Como o comando `lanotes` chama este programa.
pub const OPEN_NOTES: &str = "--lanotes";
/// Abre uma janela nova já nas notas.
pub const NEW_NOTES: &str = "--notas";
/// Abre uma janela nova já no Git da pasta.
pub const NEW_GIT: &str = "--git";
/// Abre uma janela nova só de agentes, na pasta.
pub const NEW_OVERKILL: &str = "--overkill";
/// Onde cada terminal acha a janela em que está.
pub const SOCKET: &str = "LATTY_SOCKET";

/// Vem antes da pasta quando o pedido é do Git. Sem isto, é só o caminho.
const GIT: &[u8] = b"git:";
/// O pedido inteiro quando é das notas.
const NOTES: &[u8] = b"notas:";
const DONE: &[u8] = b"ok";

/// O que um comando pediu à janela.
#[derive(Debug, PartialEq)]
pub enum Asked {
    Open(PathBuf),
    Git(PathBuf),
    Notes,
}

impl Asked {
    fn read(text: &[u8]) -> Option<Self> {
        if text == NOTES {
            return Some(Self::Notes);
        }
        let (git, path) = match text.strip_prefix(GIT) {
            Some(path) => (true, path),
            None => (false, text),
        };
        let path = PathBuf::from(OsString::from_vec(path.to_vec()));
        path.is_absolute().then_some(match git {
            true => Self::Git(path),
            false => Self::Open(path),
        })
    }
}

/// O endereço desta janela. Vazio nos testes, que não podem falar com um latty aberto.
static HERE: OnceLock<PathBuf> = OnceLock::new();

pub fn here() -> OsString {
    HERE.get().cloned().unwrap_or_default().into()
}

/// Passa a receber pedidos, num endereço só deste processo.
pub fn start(folder: &Path) -> io::Result<UnboundedReceiver<Asked>> {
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

pub fn listen(path: &Path) -> io::Result<UnboundedReceiver<Asked>> {
    let listener = UnixListener::bind(path)?;
    // só a própria pessoa pode pedir
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let (tx, rx) = mpsc::unbounded();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            // quem conecta e não fala nada não pode travar os próximos
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut text = Vec::new();
            if (&stream).take(64 * 1024).read_to_end(&mut text).is_err() {
                continue;
            }
            let Some(asked) = Asked::read(&text) else {
                continue;
            };
            if tx.unbounded_send(asked).is_err() {
                return;
            }
            // o `lacode` não espera a resposta
            stream.write_all(DONE).ok();
        }
    });
    Ok(rx)
}

/// O latty. Nos testes, só se alguém disser qual: eles não abrem janelas na tela de ninguém.
pub fn program() -> io::Result<PathBuf> {
    if cfg!(test) {
        let found = std::env::var_os("LATTY").map(PathBuf::from);
        return found.ok_or_else(|| io::Error::other("sem LATTY, os testes não abrem janelas"));
    }
    std::env::current_exe()
}

/// Abre outro latty, que continua vivo se este fechar.
pub fn launch(args: &[OsString], folder: &Path) -> io::Result<()> {
    let mut child = Command::new(program()?)
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    // alguém precisa esperar o fim dele, senão o sistema guarda o processo morto
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Pede à janela para abrir. Dá erro se ela não existir mais.
pub fn ask(socket: &Path, path: &Path) -> io::Result<()> {
    UnixStream::connect(socket)?.write_all(path.as_os_str().as_bytes())
}

/// Pede à janela o Git da pasta. Dá erro se ela não existir mais, e `false` se for de
/// um latty aberto antes de este pedido existir, que não o entende.
pub fn ask_git(socket: &Path, folder: &Path) -> io::Result<bool> {
    request(socket, &[GIT, folder.as_os_str().as_bytes()].concat())
}

/// Pede à janela as notas. Responde como o `ask_git`.
pub fn ask_notes(socket: &Path) -> io::Result<bool> {
    request(socket, NOTES)
}

/// Manda um pedido e espera a janela dizer que entendeu.
fn request(socket: &Path, text: &[u8]) -> io::Result<bool> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.write_all(text)?;
    stream.shutdown(Shutdown::Write)?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).ok();
    Ok(answer == DONE)
}
