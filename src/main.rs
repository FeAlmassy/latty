//! latty (lazy tty): terminal, IDE (a lacode), Git e notas em tiles, tudo no teclado. Leia docs/ARQUITETURA.md.

mod alerts;
mod ansi;
mod board;
mod copies;
mod dock;
mod dropped;
mod find;
mod guide;
mod helpers;
mod keys;
mod links;
#[cfg(target_os = "macos")]
mod mac;
mod menu;
mod overkill;
mod remote;
mod session;
mod shortcuts;
mod strip;
mod terminal;
mod tips;
mod tutorial;
mod walk;
mod workspace;

#[cfg(test)]
mod app_tests;

use std::path::PathBuf;

use gpui::{
    AnyView, App, Bounds, Context, TitlebarOptions, Window, WindowBounds, WindowOptions, point,
    prelude::*, px, size,
};
use gpui_component::Root;
use overkill::Overkill;
use workspace::{Start, Workspace};

const HELP: &str = "\
latty                abre com um terminal na pasta atual
latty <pasta>        abre a pasta no explorador
latty <arquivo>      abre o arquivo no editor
overkill             abre uma janela só de agentes, na pasta atual

Num terminal do latty, `lacode .` abre a pasta, `lagit` abre o Git dela,
`lanotes` abre as notas, `lapdf livro.pdf` abre um PDF e `ladata vendas.csv`
abre uma tabela, na mesma janela.";

/// Pasta do projeto e o que mostrar, a partir do que foi digitado.
fn parse(arg: Option<PathBuf>, cwd: PathBuf, home: PathBuf) -> (PathBuf, Start) {
    let Some(arg) = arg else {
        // aberto pelo Finder, a pasta atual é "/": começa na pasta do usuário
        let root = if cwd.parent().is_none() { home } else { cwd };
        return (root, Start::Terminal);
    };
    let path = cwd.join(arg);
    let path = path.canonicalize().unwrap_or(path);
    if path.is_dir() {
        (path, Start::Folder)
    } else {
        let root = path
            .parent()
            .filter(|p| p.is_dir())
            .map_or(cwd, PathBuf::from);
        (root, Start::File(path))
    }
}

pub fn init(cx: &mut App) {
    gpui_component::init(cx);
    latty_base::theme::init(cx);
    latty_base::bind_keys(cx);
    lacode::bind_keys(cx);
    lagit::bind_keys(cx);
    lapdf::bind_keys(cx);
    ladata::bind_keys(cx);
    workspace::bind_keys(cx);
    overkill::bind_keys(cx);
    // por último: numa nota, Shift+Enter não é o "rodar" do editor
    lanotes::bind_keys(cx);
}

/// O que envolve a janela toda. Por padrão ele pinta um fundo sólido, que esconderia a
/// transparência: quem pinta o fundo é o `Workspace` ou o `Overkill`.
fn frame(workspace: impl Into<AnyView>, window: &mut Window, cx: &mut Context<Root>) -> Root {
    Root::new(workspace, window, cx).bg(gpui::transparent_black())
}

/// Onde fica o que o latty guarda de uma vez para outra.
fn state() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".local/state/latty"))
}

/// O Claude Code contando de um pedido. Nunca escreve na tela nem dá erro: o Claude
/// leria a resposta, e um problema aqui não pode atrapalhar o trabalho dele.
fn request() {
    let Some(state) = state().map(|s| s.join("claude")) else {
        return;
    };
    let told = std::io::read_to_string(std::io::stdin());
    let done = told.map_err(|e| e.to_string());
    if let Err(e) = done.and_then(|text| lagit::review::hook(&text, &state)) {
        std::fs::create_dir_all(&state).ok();
        std::fs::write(state.join("erro.txt"), e).ok();
    }
}

/// O comando `lacode`: devolve 0 se abriu, 1 se não há o que abrir e 3 se a janela
/// do latty não existe mais.
fn open_here() -> i32 {
    let arg = std::env::args_os().nth(2).unwrap_or_else(|| ".".into());
    let cwd = std::env::current_dir().unwrap_or_default();
    let (root, start) = parse(Some(arg.into()), cwd, PathBuf::new());
    let path = match start {
        Start::File(path) => path,
        _ => root,
    };
    // arquivo novo pode; numa pasta que não existe, não daria para salvar
    if !path.parent().is_none_or(|p| p.is_dir()) {
        eprintln!("Não existe: {}", path.display());
        return 1;
    }
    let socket = std::env::var_os(remote::SOCKET).unwrap_or_default();
    match remote::ask(socket.as_ref(), &path) {
        Ok(()) => 0,
        Err(_) => 3,
    }
}

/// A pasta pedida ao `lagit`, se existir e tiver Git.
fn git_folder(arg: Option<PathBuf>, cwd: PathBuf) -> Result<PathBuf, String> {
    let path = cwd.join(arg.unwrap_or_else(|| ".".into()));
    let Some(folder) = path.canonicalize().ok().filter(|p| p.is_dir()) else {
        return Err(format!("Não é uma pasta: {}", path.display()));
    };
    match lagit::git::top(&folder) {
        Ok(_) => Ok(folder),
        Err(e) if e.contains("not a git repository") => {
            Err(format!("Esta pasta não tem Git: {}", folder.display()))
        }
        Err(e) => Err(e),
    }
}

/// O comando `lagit`. Devolve o mesmo que o `open_here`.
fn open_git_here() -> i32 {
    let arg = std::env::args_os().nth(2).map(PathBuf::from);
    let folder = match git_folder(arg, std::env::current_dir().unwrap_or_default()) {
        Ok(folder) => folder,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let socket = std::env::var_os(remote::SOCKET).unwrap_or_default();
    answered(remote::ask_git(socket.as_ref(), &folder))
}

/// O comando `lanotes`. Devolve o mesmo que o `open_here`.
fn open_notes_here() -> i32 {
    let socket = std::env::var_os(remote::SOCKET).unwrap_or_default();
    answered(remote::ask_notes(socket.as_ref()))
}

fn answered(answer: std::io::Result<bool>) -> i32 {
    match answer {
        Ok(true) => 0,
        Ok(false) => {
            eprintln!("Este latty foi aberto antes da atualização. Feche e abra de novo.");
            1
        }
        Err(_) => 3,
    }
}

fn main() {
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    if arg.as_deref().is_some_and(|a| a == alerts::REQUEST) {
        return request();
    }
    if arg.as_deref().is_some_and(|a| a == helpers::TALK) {
        // como no `request`: nada na tela, e um erro aqui não atrapalha o Claude
        let told = std::io::read_to_string(std::io::stdin()).unwrap_or_default();
        if let Some(file) = std::env::args_os().nth(2) {
            helpers::note_talk(&told, file.as_ref()).ok();
        }
        return;
    }
    if arg.as_deref().is_some_and(|a| a == remote::OPEN) {
        std::process::exit(open_here());
    }
    if arg.as_deref().is_some_and(|a| a == remote::OPEN_GIT) {
        std::process::exit(open_git_here());
    }
    if arg.as_deref().is_some_and(|a| a == remote::OPEN_NOTES) {
        std::process::exit(open_notes_here());
    }
    let git = arg.as_deref().is_some_and(|a| a == remote::NEW_GIT);
    let notes = arg.as_deref().is_some_and(|a| a == remote::NEW_NOTES);
    let overkill = arg.as_deref().is_some_and(|a| a == remote::NEW_OVERKILL);
    if !git
        && !notes
        && !overkill
        && arg
            .as_deref()
            .is_some_and(|a| a.to_string_lossy().starts_with('-'))
    {
        println!("{HELP}");
        return;
    }
    if terminal::inherited_prompt() {
        // SAFETY: ainda não existe nenhuma outra thread
        unsafe { std::env::remove_var("STARSHIP_CONFIG") };
    }
    latty_base::config::load();
    let home = std::env::home_dir().unwrap_or_else(|| "/".into());
    let cwd = std::env::current_dir().unwrap_or_else(|_| home.clone());
    let (root, start) = if git {
        let folder = std::env::args_os().nth(2).map(PathBuf::from);
        match git_folder(folder, cwd) {
            Ok(folder) => (folder, Start::Git),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    } else if notes {
        (parse(None, cwd, home).0, Start::Notes)
    } else if overkill {
        let folder = std::env::args_os().nth(2).map(PathBuf::from);
        (parse(folder, cwd, home).0, Start::Terminal)
    } else {
        parse(arg, cwd, home)
    };

    #[cfg(target_os = "macos")]
    mac::install();

    // antes do primeiro terminal, que precisa saber o endereço
    // (o overkill não atende: nele não há onde abrir um arquivo, e os comandos abrem um latty)
    let asked = state()
        .filter(|_| !overkill)
        .and_then(|s| remote::start(&s.join("janelas")).ok());

    gpui_platform::application().run(move |cx| {
        init(cx);
        cx.set_app_identity("br.latty.app", "latty");
        #[cfg(target_os = "macos")]
        dock::start(mac::dock_icon, cx);
        lacode::lsp::enable(cx);
        let home = std::env::home_dir().unwrap_or_default();
        cx.set_global(lanotes::Folder(home.join("Notas")));
        if let Some(state) = state() {
            cx.set_global(session::SessionFile(state.join("sessao.json")));
            cx.set_global(lagit::review::Folder(state.join("claude")));
            cx.set_global(lapdf::Folder(state.join("pdf")));
            cx.set_global(ladata::console::Copies(state.join("copias-de-bancos")));
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1440.0), px(900.0)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(if overkill { "overkill" } else { "latty" }.into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.0), px(13.0))),
            }),
            window_background: latty_base::theme::background(),
            window_min_size: Some(size(px(480.0), px(320.0))),
            app_id: Some("latty".into()),
            ..Default::default()
        };
        if overkill {
            cx.open_window(options, |window, cx| {
                workspace::set_background(window);
                let notes = state().map(|s| s.join("overkill"));
                let view = cx.new(|cx| Overkill::new(root, notes, window, cx));
                cx.new(|cx| frame(view, window, cx))
            })
            .detach_and_log_err(cx);
            return cx.activate(true);
        }
        cx.open_window(options, |window, cx| {
            workspace::set_background(window);
            let workspace = cx.new(|cx| Workspace::new(root, start, window, cx));
            if let Some(asked) = asked {
                workspace.update(cx, |w, cx| w.listen(asked, window, cx));
            }
            let weak = workspace.downgrade();
            #[cfg(target_os = "macos")]
            {
                let (weak, window, cx) = (weak.clone(), window.window_handle(), cx.to_async());
                mac::on_quit(move || {
                    let mut cx = cx.clone();
                    let ask = window.update(&mut cx, |_, window, cx| {
                        let ok = weak.update(cx, |w, cx| w.should_close(window, cx));
                        if matches!(ok, Ok(false)) {
                            // a pergunta precisa aparecer na frente
                            cx.activate(true);
                            window.activate_window();
                        }
                        ok.unwrap_or(true)
                    });
                    // janela já fechada: não há o que perguntar
                    ask.unwrap_or(true)
                });
            }
            window.on_window_should_close(cx, move |window, cx| {
                weak.update(cx, |w, cx| w.should_close(window, cx))
                    .unwrap_or(true)
            });
            cx.new(|cx| frame(workspace, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasta_do_lagit() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().canonicalize().unwrap();
        let sub = d.join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(d.join("a.txt"), "").unwrap();
        let ask = |arg: Option<&str>| git_folder(arg.map(PathBuf::from), d.clone());
        assert!(ask(None).unwrap_err().starts_with("Esta pasta não tem Git"));
        lagit::git::run(&d, &["init"]).unwrap();
        assert_eq!(ask(None), Ok(d.clone()));
        assert_eq!(ask(Some("sub")), Ok(sub));
        for bad in ["nada", "a.txt"] {
            assert!(ask(Some(bad)).unwrap_err().starts_with("Não é uma pasta"));
        }
    }

    #[test]
    fn argumentos() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().canonicalize().unwrap();
        std::fs::write(d.join("a.txt"), "").unwrap();
        let home = PathBuf::from("/home/x");
        let p =
            |arg: Option<&str>, cwd: &str| parse(arg.map(PathBuf::from), cwd.into(), home.clone());
        let ds = d.to_str().unwrap();
        assert_eq!(p(None, "/"), (home.clone(), Start::Terminal));
        assert_eq!(p(None, ds), (d.clone(), Start::Terminal));
        assert_eq!(p(Some("."), ds), (d.clone(), Start::Folder));
        assert_eq!(
            p(Some("a.txt"), ds),
            (d.clone(), Start::File(d.join("a.txt")))
        );
        assert_eq!(
            p(Some("novo.txt"), ds),
            (d.clone(), Start::File(d.join("novo.txt")))
        );
    }
}
