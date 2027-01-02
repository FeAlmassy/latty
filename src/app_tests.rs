//! Testes do latty inteiro: abrem a janela (sem mostrar), apertam as mesmas
//! teclas que você aperta e conferem o resultado.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
// só as fotos usam
#[cfg(target_os = "macos")]
use std::sync::Arc;

use gpui::{
    ClipboardItem, Context, Entity, Focusable, Keystroke, Modifiers, MouseButton, TestAppContext,
    VisualTestContext, Window, point, prelude::*, px, size,
};
use gpui_component::Root;
use lacode::explorer::Home;
use latty_base::mascot::Mood;

use crate::{
    overkill::Overkill,
    terminal::{self, Terminal},
    workspace::{Start, Workspace},
};

/// Cria a janela com a pasta do teste no topo do explorador, no lugar da pasta
/// pessoal de verdade, a menos que o teste já tenha escolhido outra.
fn new_workspace(
    root: PathBuf,
    start: Start,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Workspace {
    if !cx.has_global::<Home>() {
        cx.set_global(Home(root.clone()));
    }
    // nunca as notas de verdade
    if !cx.has_global::<lanotes::Folder>() {
        cx.set_global(lanotes::Folder(root.join(".notas")));
    }
    Workspace::new(root, start, window, cx)
}

fn open<'a>(
    root: &Path,
    start: Start,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    // o terminal vive em outra thread, então o teste precisa poder esperar
    cx.executor().allow_parking();
    cx.update(crate::init);
    let root = root.canonicalize().unwrap();
    let mut workspace = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let w = cx.new(|cx| new_workspace(root, start, window, cx));
        workspace = Some(w.clone());
        crate::frame(w, window, cx)
    });
    cx.run_until_parked();
    (workspace.unwrap(), cx)
}

fn summary(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    w.read_with(cx, |w, cx| w.summary(cx))
}

/// Espera (de verdade) até a tela do terminal satisfazer a condição.
fn wait(
    t: &Entity<Terminal>,
    cx: &mut VisualTestContext,
    what: &str,
    ok: impl Fn(&str) -> bool,
) -> String {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        let screen = t.read_with(cx, |t, _| t.screen());
        if ok(&screen) {
            return screen;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "esperei por {what}, mas a tela é:\n{screen}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "um\n").unwrap();
    std::fs::write(dir.path().join("b.rs"), "fn main() {}\n").unwrap();
    dir
}

#[gpui::test]
fn abre_arquivos_edita_e_salva(cx: &mut TestAppContext) {
    let dir = project();
    let a = dir.path().join("a.txt");
    let (w, cx) = open(dir.path(), Start::Folder, cx);
    cx.simulate_keystrokes("enter");
    assert!(summary(&w, cx).ends_with("[a.txt]"));

    // digitar direto, sem modos, com acento
    cx.simulate_input("olá ");
    assert!(summary(&w, cx).ends_with("[a.txt \u{25cf}]"));
    cx.simulate_keystrokes("cmd-s");
    assert!(summary(&w, cx).ends_with("[a.txt]"));
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "olá um\n");

    // desfazer volta ao texto antigo, então fica "não salvo" de novo
    cx.simulate_keystrokes("cmd-z");
    assert!(summary(&w, cx).ends_with("[a.txt \u{25cf}]"));
    cx.simulate_keystrokes("cmd-shift-z");
    assert!(summary(&w, cx).ends_with("[a.txt]"));

    // o segundo arquivo ganha tile próprio, e reabrir o primeiro só foca
    cx.simulate_keystrokes("cmd-left down enter");
    assert!(summary(&w, cx).ends_with("a.txt [b.rs]"));
    cx.simulate_keystrokes("cmd-e up enter");
    assert!(summary(&w, cx).ends_with("[a.txt] b.rs"));
}

#[gpui::test]
fn atalhos_globais_valem_dentro_do_editor(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::File(dir.path().join("a.txt")), cx);
    cx.simulate_keystrokes("cmd-shift-left");
    assert!(summary(&w, cx).starts_with("[a.txt]"));
    cx.simulate_keystrokes("cmd-right");
    assert!(!summary(&w, cx).starts_with("[a.txt]"));
    cx.simulate_keystrokes("cmd-e");
    assert_eq!(summary(&w, cx), "[a.txt]");
    cx.simulate_keystrokes("cmd-k escape");
    cx.simulate_input("x");
    assert_eq!(
        summary(&w, cx),
        "[a.txt \u{25cf}]",
        "fechar a ajuda devolve o teclado"
    );
}

#[gpui::test]
fn fechar_sem_salvar_pergunta(cx: &mut TestAppContext) {
    let dir = project();
    let a = dir.path().join("a.txt");
    let (w, cx) = open(dir.path(), Start::File(a.clone()), cx);
    cx.simulate_input("x");
    cx.simulate_keystrokes("cmd-w");
    cx.simulate_prompt_answer("Cancelar");
    assert!(summary(&w, cx).contains("a.txt"));
    cx.simulate_keystrokes("cmd-w");
    cx.simulate_prompt_answer("Salvar");
    assert!(!summary(&w, cx).contains("a.txt"));
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "xum\n");
}

#[gpui::test]
fn mudanca_por_fora(cx: &mut TestAppContext) {
    let dir = project();
    let a = dir.path().join("a.txt");
    let (w, cx) = open(dir.path(), Start::File(a.clone()), cx);
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());

    // sem edição pendente: recarrega sozinho
    std::fs::write(&a, "do claude\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(e.read_with(cx, |e, cx| e.text(cx)), "do claude\n");

    // com edição pendente: avisa, e só salva por cima se você confirmar
    cx.simulate_input("x");
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&a, "de novo\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(summary(&w, cx).contains("mudou no disco"));
    cx.simulate_keystrokes("cmd-s");
    cx.simulate_prompt_answer("Cancelar");
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "de novo\n");
    cx.simulate_keystrokes("cmd-s");
    cx.simulate_prompt_answer("Salvar por cima");
    cx.run_until_parked();
    assert!(std::fs::read_to_string(&a).unwrap().contains('x'));
}

#[gpui::test]
fn terminal_mostra_recebe_e_fecha(cx: &mut TestAppContext) {
    let dir = project();
    cx.executor().allow_parking();
    cx.update(crate::init);
    let session =
        terminal::spawn(Some("sh -c 'stty size; pwd; exec cat'"), dir.path().into()).unwrap();
    let (t, cx) = cx.add_window_view(|_, cx| Terminal::new("t", session, cx));
    let name = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    wait(&t, cx, "a pasta", |s| s.replace('\n', "").contains(&name));
    // o tamanho acompanha a janela
    let (cols, rows) = t.read_with(cx, |t, _| t.grid());
    assert!(
        (cols, rows) != (80, 24) && cols > 20 && rows > 5,
        "{cols}x{rows}"
    );

    cx.update(|window, cx| t.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_input("ação ✓");
    cx.simulate_keystrokes("enter");
    wait(&t, cx, "o eco", |s| s.matches("ação ✓").count() == 2);
    // o cat mostra o Tab como espaço e o Ctrl+C como ^C antes de morrer
    cx.simulate_input("a");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("b");
    // o Ctrl+C joga fora o que ainda não apareceu
    wait(&t, cx, "o b", |s| {
        s.replace('\t', " ").contains("a       b")
    });
    cx.simulate_keystrokes("ctrl-c");
    wait(&t, cx, "o tab e o ctrl-c", |s| {
        s.replace('\t', " ").contains("a       b^C")
    });
}

#[gpui::test]
fn explorador_cria_renomeia_e_navega(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::Folder, cx);
    // "." e "a" são atalhos na lista, mas texto dentro da pergunta
    cx.simulate_keystrokes("a");
    cx.simulate_input("nova/arara.txt");
    cx.simulate_keystrokes("enter");
    assert!(dir.path().join("nova/arara.txt").is_file());
    assert!(summary(&w, cx).ends_with("[arara.txt]"));

    // o arquivo aberto segue o nome novo, sem perder a edição
    cx.simulate_input("oi");
    cx.simulate_keystrokes("cmd-e r cmd-a");
    cx.simulate_input("b.txt");
    cx.simulate_keystrokes("enter cmd-right");
    assert!(summary(&w, cx).ends_with("[b.txt \u{25cf}]"));
    cx.simulate_keystrokes("cmd-s");
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("nova/b.txt")).unwrap(),
        "oi"
    );
    assert!(!dir.path().join("nova/arara.txt").exists());

    // nome repetido: mostra o erro, não apaga nada, e Esc desiste
    cx.simulate_keystrokes("cmd-e a");
    cx.simulate_input("b.txt");
    cx.simulate_keystrokes("enter escape");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("nova/b.txt")).unwrap(),
        "oi"
    );

    // entrar na pasta e subir de volta
    cx.simulate_keystrokes("left shift-c");
    assert!(summary(&w, cx).starts_with("[nova]"));
    cx.simulate_keystrokes("-");
    let name = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(summary(&w, cx).starts_with(&format!("[{name}]")));

    // apagar pergunta antes; cancelar não apaga
    cx.simulate_keystrokes("d");
    cx.simulate_prompt_answer("Cancelar");
    cx.run_until_parked();
    assert!(dir.path().join("nova").is_dir());
}

/// Arrasta o mouse numa linha, da esquerda para a direita.
fn drag(cx: &mut VisualTestContext, from: (f32, f32), to_x: f32) {
    let (a, b) = (point(px(from.0), px(from.1)), point(px(to_x), px(from.1)));
    let none = Modifiers::default();
    cx.simulate_mouse_down(a, MouseButton::Left, none);
    cx.simulate_mouse_move(b, MouseButton::Left, none);
    cx.simulate_mouse_up(b, MouseButton::Left, none);
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|c| c.text())
}

#[gpui::test]
fn selecionar_com_o_mouse_copia(cx: &mut TestAppContext) {
    let dir = project();
    cx.executor().allow_parking();
    cx.update(crate::init);
    let session =
        terminal::spawn(Some("sh -c 'echo banana; exec cat'"), dir.path().into()).unwrap();
    let (t, cx) = cx.add_window_view(|_, cx| Terminal::new("t", session, cx));
    wait(&t, cx, "o texto", |s| s.contains("banana"));
    // a pasta do shell é a de verdade
    assert_eq!(
        t.read_with(cx, |t, _| t.folder()),
        dir.path().canonicalize().ok()
    );
    // um clique sem arrastar não mexe no que já estava copiado
    cx.write_to_clipboard(ClipboardItem::new_string("antes".into()));
    drag(cx, (2.0, 8.0), 2.0);
    assert_eq!(clipboard(cx).as_deref(), Some("antes"));
    // solta fora da janela do terminal: vale também
    drag(cx, (2.0, 8.0), 5000.0);
    assert_eq!(clipboard(cx).unwrap().trim(), "banana");
}

#[gpui::test]
fn clicar_no_link_abre_o_navegador(cx: &mut TestAppContext) {
    let dir = project();
    cx.executor().allow_parking();
    cx.update(crate::init);
    // um link comum, um escondido num texto, um perigoso e um que quebra de linha
    let long = format!("https://a.com/{}fim", "x".repeat(400));
    let script = format!(
        "printf 'https://a.com/um.\\n\\033]8;;https://b.com/dois\\033\\\\aqui\\033]8;;\\033\\\\\\n\
         \\033]8;;file:///etc\\033\\\\mau\\033]8;;\\033\\\\\\n{long}\\n'; exec cat"
    );
    let file = dir.path().join("links.sh");
    std::fs::write(&file, script).unwrap();
    let command = format!("sh '{}'", file.display());
    let session = terminal::spawn(Some(&command), dir.path().into()).unwrap();
    let (t, cx) = cx.add_window_view(|_, cx| Terminal::new("t", session, cx));
    wait(&t, cx, "os links", |s| s.contains("fim"));
    let line = f32::from(latty_base::theme::line_height());
    let at = |row: f32, x: f32| point(px(x), px(line * (row + 0.5)));
    let key = Modifiers {
        platform: cfg!(target_os = "macos"),
        alt: cfg!(not(target_os = "macos")),
        ..Default::default()
    };
    let none = Modifiers::default();

    // fora do link, e num link que não é de página: nada abre, com a tecla ou sem
    for held in [key, none] {
        cx.simulate_click(at(0.0, 600.0), held);
        cx.simulate_click(at(2.0, 12.0), held);
    }
    // sem a tecla, arrastar por cima do link seleciona
    cx.simulate_mouse_down(at(0.0, 20.0), MouseButton::Left, none);
    cx.simulate_mouse_move(at(0.0, 90.0), MouseButton::Left, none);
    cx.simulate_mouse_up(at(0.0, 90.0), MouseButton::Left, none);
    assert_eq!(cx.opened_url(), None);
    assert!(clipboard(cx).is_some_and(|t| "https://a.com/um".contains(&t) && t.len() > 2));
    // desceu no link e soltou fora: desistiu
    cx.simulate_mouse_down(at(0.0, 20.0), MouseButton::Left, key);
    cx.simulate_mouse_up(at(0.0, 600.0), MouseButton::Left, key);
    assert_eq!(cx.opened_url(), None);

    cx.write_to_clipboard(ClipboardItem::new_string("antes".into()));
    cx.simulate_mouse_move(at(0.0, 20.0), None, key);
    cx.simulate_click(at(0.0, 20.0), key);
    assert_eq!(cx.opened_url().as_deref(), Some("https://a.com/um"));
    cx.simulate_click(at(1.0, 12.0), key);
    assert_eq!(cx.opened_url().as_deref(), Some("https://b.com/dois"));
    // na segunda linha do link comprido, abre ele inteiro
    cx.simulate_click(at(4.0, 12.0), key);
    assert_eq!(cx.opened_url(), Some(long.clone()));
    // e basta um clique
    cx.simulate_click(at(0.0, 20.0), none);
    assert_eq!(cx.opened_url().as_deref(), Some("https://a.com/um"));
    cx.simulate_click(at(1.0, 12.0), none);
    assert_eq!(cx.opened_url().as_deref(), Some("https://b.com/dois"));
    cx.simulate_click(at(4.0, 12.0), none);
    assert_eq!(cx.opened_url(), Some(long));
    assert_eq!(clipboard(cx).as_deref(), Some("antes"));
}

#[gpui::test]
fn marcas_do_que_mudou(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let git = |args: &[&str]| lagit::git::run(&root, args).unwrap();
    repository(&root);
    let file = root.join("marcas.txt");
    std::fs::write(&file, "um\ndois\ntres\n").unwrap();
    let (w, cx) = open(&root, Start::File(file.clone()), cx);
    let marks = |cx: &mut VisualTestContext| {
        // o bastante para a pausa da digitação e para olhar o disco
        cx.executor().advance_clock(Duration::from_millis(800));
        cx.run_until_parked();
        let all = w.read_with(cx, |w, cx| w.focused_editor().unwrap().read(cx).changes(cx));
        all.iter().map(|r| (r.start, r.end)).collect::<Vec<_>>()
    };
    // fora do git ainda: nenhuma marca, nem ao digitar
    assert!(marks(cx).is_empty());
    // um commit feito por fora passa a valer sozinho
    git(&["add", "."]);
    git(&["commit", "-qm", "marcas"]);
    assert!(marks(cx).is_empty());
    cx.simulate_input("x");
    assert_eq!(marks(cx), [(0, 4)]);
    // desfazer tira a marca
    cx.simulate_keystrokes("cmd-z");
    assert!(marks(cx).is_empty());
    // o Claude mexe no arquivo por fora: muda uma linha e apaga a última
    std::fs::write(&file, "um\nDOIS\n").unwrap();
    assert_eq!(marks(cx), [(3, 8)]);
    std::fs::write(&file, "um\ndois\n").unwrap();
    assert_eq!(marks(cx), [(8, 8)]);
    git(&["commit", "-qam", "apaga"]);
    assert!(marks(cx).is_empty());
}

#[gpui::test]
fn pular_entre_mudancas(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    repository(&root);
    let file = root.join("pular.txt");
    let old: String = (0..20).map(|n| format!("l{n}\n")).collect();
    std::fs::write(&file, &old).unwrap();
    lagit::git::run(&root, &["add", "."]).unwrap();
    lagit::git::run(&root, &["commit", "-qm", "pular"]).unwrap();
    let (w, cx) = open(&root, Start::File(file.clone()), cx);
    let press = |cx: &mut VisualTestContext, key: &str| {
        cx.executor().advance_clock(Duration::from_millis(800));
        cx.run_until_parked();
        cx.simulate_keystrokes(key);
        w.read_with(cx, |w, cx| {
            w.focused_editor().unwrap().read(cx).here(cx).line
        })
    };
    // nada mudou: fica onde está
    assert_eq!(press(cx, "f7"), 0);
    // a linha 3 virou duas (uma mudança só), a 10 sumiu e a 15 mudou
    let new = old
        .replace("l3\n", "L3\nnova\n")
        .replace("l10\n", "")
        .replace("l15\n", "L15\n");
    std::fs::write(&file, new).unwrap();
    assert_eq!(["f7"; 4].map(|k| press(cx, k)), [3, 11, 15, 3]);
    assert_eq!(["shift-f7"; 3].map(|k| press(cx, k)), [15, 11, 3]);
}

#[gpui::test]
fn ver_como_era_e_desfazer_o_trecho(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    repository(&root);
    let file = root.join("antes.txt");
    let old = "a\nb\nc\nd\ne\nf\n";
    std::fs::write(&file, old).unwrap();
    lagit::git::run(&root, &["add", "."]).unwrap();
    lagit::git::run(&root, &["commit", "-qm", "antes"]).unwrap();
    // a linha b mudou, a d sumiu e há uma nova no fim
    let new = "a\nB\nc\ne\nf\ng\n";
    std::fs::write(&file, new).unwrap();
    let (w, cx) = open(&root, Start::File(file.clone()), cx);
    let press = |cx: &mut VisualTestContext, keys: &str| {
        cx.executor().advance_clock(Duration::from_millis(800));
        cx.run_until_parked();
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        let (line, open) = w.read_with(cx, |w, cx| {
            let e = w.focused_editor().unwrap();
            (e.read(cx).here(cx).line, e.read(cx).seeing_before())
        });
        (editor_text(&w, cx), line, open)
    };
    let is = |text: &str, line, open| (text.to_string(), line, open);
    // longe de uma mudança, vai até a próxima; Esc e o próprio F6 fecham
    assert_eq!(press(cx, "f6"), is(new, 1, true));
    assert_eq!(press(cx, "escape"), is(new, 1, false));
    assert_eq!(press(cx, "f6 f6"), is(new, 1, false));
    // andar fecha, e o Enter volta a ser só Enter
    assert_eq!(press(cx, "f6 down"), is(new, 2, false));
    // aberto, o F7 leva junto; o Enter desfaz só aquele trecho
    assert_eq!(press(cx, "up f6 f7"), is(new, 3, true));
    let back = "a\nB\nc\nd\ne\nf\ng\n";
    assert_eq!(press(cx, "enter"), is(back, 3, false));
    // nada foi salvo, e dá para se arrepender
    assert_eq!(std::fs::read_to_string(&file).unwrap(), new);
    assert_eq!(press(cx, "cmd-z").0, new);
    // linhas novas: somem. Linha mudada: volta
    for _ in 0..3 {
        press(cx, "f7 f6 enter");
    }
    assert_eq!(editor_text(&w, cx), old);
    // igual ao commit: não há o que abrir
    assert!(!press(cx, "f6").2);
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_marcas() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    repository(&root);
    let file = root.join("conta.rs");
    let old = "fn main() {\n    let nome = \"Ana\";\n    println!(\"oi\");\n    println!(\"{nome}\");\n}\n\nfn soma(a: i32, b: i32) -> i32 {\n    // some os dois\n    a + b\n}\n";
    std::fs::write(&file, old).unwrap();
    lagit::git::run(&root, &["add", "."]).unwrap();
    lagit::git::run(&root, &["commit", "-qm", "conta"]).unwrap();
    let new = old
        .replace("Ana", "Bia")
        .replace("{nome}\");\n", "{nome}\");\n\n    println!(\"tchau\");\n")
        .replace("    // some os dois\n", "");
    std::fs::write(&file, new).unwrap();
    let before = (*latty_base::config::get()).clone();
    for theme in ["mocha", "papel"] {
        let mut c = before.clone();
        c.tema = theme.into();
        latty_base::config::set(c);
        cx.update(latty_base::theme::init);
        let window = cx
            .open_window(size(px(900.0), px(500.0)), |window, cx| {
                let start = Start::File(file.clone());
                let w = cx.new(|cx| new_workspace(root.clone(), start, window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        for _ in 0..40 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("49-marcas-{theme}.png")))
            .unwrap();
        // como era antes: uma linha mudada, e uma apagada
        for (n, keys) in ["f6", "f7 f7"].into_iter().enumerate() {
            for key in keys.split(' ') {
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                })
                .unwrap();
                cx.run_until_parked();
            }
            for _ in 0..3 {
                cx.update_window(window.into(), |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
                cx.run_until_parked();
            }
            cx.capture_screenshot(window.into())
                .unwrap()
                .save(out.join(format!("51-antes-{n}-{theme}.png")))
                .unwrap();
        }
    }
    // muitas linhas apagadas, com a tela lá embaixo: sobe o bastante para mostrar tudo
    let file = root.join("longo.txt");
    let old: String = (1..=120).map(|n| format!("linha {n}\n")).collect();
    std::fs::write(&file, &old).unwrap();
    lagit::git::run(&root, &["add", "."]).unwrap();
    lagit::git::run(&root, &["commit", "-qm", "longo"]).unwrap();
    let gone: String = (41..=48).map(|n| format!("linha {n}\n")).collect();
    std::fs::write(&file, old.replace(&gone, "")).unwrap();
    let window = cx
        .open_window(size(px(900.0), px(500.0)), |window, cx| {
            let w = cx.new(|cx| new_workspace(root.clone(), Start::File(file), window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    for i in 0..60 {
        cx.advance_clock(Duration::from_millis(25));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(25));
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            let key = match i {
                40..=44 => "pagedown",
                50 => "shift-f7",
                52 => "f6",
                _ => return,
            };
            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
        })
        .unwrap();
    }
    cx.capture_screenshot(window.into())
        .unwrap()
        .save(out.join("51-antes-longo.png"))
        .unwrap();
    latty_base::config::set(before);
}

#[gpui::test]
fn arrastar_arquivos(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("um print.png"), "img").unwrap();
    let (w, cx) = open(&root, Start::Folder, cx);
    w.update_in(cx, |w, window, cx| {
        w.new_terminal(Some("sh -c 'echo pronto; exec cat'"), false, window, cx)
    });
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    wait(&t, cx, "o terminal", |s| s.contains("pronto"));
    let drop = |cx: &mut VisualTestContext, x: f32, name: &str| {
        let position = point(px(x), px(300.0));
        let paths = gpui::ExternalPaths([root.join(name)].into_iter().collect());
        cx.simulate_event(gpui::FileDropEvent::Entered { position, paths });
        cx.simulate_event(gpui::FileDropEvent::Pending { position });
        cx.simulate_event(gpui::FileDropEvent::Submit { position });
        cx.run_until_parked();
    };
    cx.simulate_resize(size(px(1400.0), px(800.0)));
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-e");
    // logo depois de digitar (o `cmd-e`), que é quando o GPUI se perdia.
    // no terminal, que nem estava em uso: escreve o caminho e leva o teclado para lá
    drop(cx, 1200.0, "um print.png");
    wait(&t, cx, "o caminho", |s| {
        s.replace('\n', "").contains("um\\ print.png")
    });
    assert!(w.read_with(cx, |w, _| w.focused_terminal().is_some()));
    // no explorador: abre o arquivo
    drop(cx, 60.0, "a.txt");
    assert!(summary(&w, cx).contains("[a.txt]"), "{}", summary(&w, cx));
}

#[gpui::test]
fn main_rs_ja_vem_comecado(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let (w, cx) = open(&root, Start::Folder, cx);
    let begun = "fn main() {\n    \n}\n";
    // pelo explorador: já fica gravado
    cx.simulate_keystrokes("a");
    cx.simulate_input("main.rs");
    cx.simulate_keystrokes("enter");
    assert!(summary(&w, cx).contains("[main.rs]"));
    assert_eq!(
        std::fs::read_to_string(root.join("main.rs")).unwrap(),
        begun
    );
    // o cursor está dentro dele
    cx.simulate_input("x");
    assert_eq!(editor_text(&w, cx), "fn main() {\n    x\n}\n");

    // com `lacode`, ou vazio no disco: vem começado, e só grava ao salvar
    std::fs::create_dir_all(root.join("b")).unwrap();
    std::fs::write(root.join("b/main.rs"), "").unwrap();
    std::fs::create_dir_all(root.join("c")).unwrap();
    for folder in ["b", "c"] {
        let path = root.join(folder).join("main.rs");
        w.update_in(cx, |w, window, cx| w.open_path(&path, window, cx));
        assert!(summary(&w, cx).contains("[main.rs \u{25cf}]"));
        assert_eq!(editor_text(&w, cx), begun);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap_or_default()
                .is_empty()
        );
        cx.simulate_keystrokes("cmd-s");
        cx.run_until_parked();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("fn main() {")
        );
    }
    // um que já tem código não muda, e os outros nomes começam vazios
    std::fs::create_dir_all(root.join("d")).unwrap();
    std::fs::write(root.join("d/main.rs"), "// meu\n").unwrap();
    for (name, text) in [("d/main.rs", "// meu\n"), ("novo.rs", "")] {
        w.update_in(cx, |w, window, cx| {
            w.open_path(&root.join(name), window, cx)
        });
        assert_eq!(editor_text(&w, cx), text);
    }
}

#[gpui::test]
fn buscar_no_terminal(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    cx.simulate_keystrokes("escape");
    w.update_in(cx, |w, window, cx| {
        let command =
            "sh -c 'for i in $(seq 1 300); do echo \"linha $i ação\"; done; echo fim; exec cat'";
        w.new_terminal(Some(command), false, window, cx)
    });
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    wait(&t, cx, "o texto", |s| s.contains("fim"));
    let state = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        t.read_with(cx, |t, _| (t.finding(), t.found().trim_end().to_string()))
    };
    let at = |count: &str, text: &str| (Some(count.to_string()), text.to_string());
    assert_eq!(state(cx).0, None);
    cx.simulate_keystrokes("cmd-shift-f");
    assert_eq!(state(cx), at("", ""));
    // começa pelo mais recente; sem acento também acha
    cx.simulate_input("ACAO");
    assert_eq!(state(cx), at("1 de 300", "ação"));
    cx.simulate_keystrokes("cmd-a");
    // o que passou há muito tempo aparece na tela
    cx.simulate_input("linha 7 ");
    assert_eq!(state(cx), at("1 de 1", "linha 7 ação"));
    assert!(t.read_with(cx, |t, _| t.screen()).contains("linha 7 ação"));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("linha 29");
    assert_eq!(state(cx), at("1 de 11", "linha 299 ação"));
    cx.simulate_keystrokes("enter up");
    assert_eq!(state(cx), at("3 de 11", "linha 297 ação"));
    cx.simulate_keystrokes("shift-enter down down");
    // deu a volta: do mais novo para o mais antigo
    assert_eq!(state(cx), at("11 de 11", "linha 29 ação"));
    cx.simulate_input("x");
    assert_eq!(state(cx), at("nada", ""));
    // nada do que se digitou foi para o programa, e Esc não sai do lugar
    cx.simulate_keystrokes("backspace down escape");
    assert_eq!(state(cx).0, None);
    let screen = t.read_with(cx, |t, _| t.screen());
    assert!(
        !screen.contains("ACAO") && !screen.contains("fim"),
        "{screen}"
    );
    // texto novo chegando com a busca aberta: conta de novo
    cx.simulate_input("linha 29 nova");
    wait(&t, cx, "o que digitei", |s| s.contains("linha 29 nova"));
    cx.simulate_keystrokes("cmd-shift-f");
    cx.simulate_input("linha 29 nova");
    assert_eq!(state(cx).0.as_deref(), Some("1 de 1"));
    // o teclado volta ao terminal: digitar fecha a busca
    cx.simulate_keystrokes("cmd-left cmd-right");
    cx.simulate_keystrokes("enter");
    assert_eq!(state(cx).0, None);
}

/// A busca em fotos: `cargo test -p latty foto_busca -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_busca() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let dir = project();
    let before = (*latty_base::config::get()).clone();
    for theme in ["mocha", "papel"] {
        let mut c = before.clone();
        c.tema = theme.into();
        latty_base::config::set(c);
        cx.update(latty_base::theme::init);
        let window = cx
            .open_window(size(px(1000.0), px(600.0)), |window, cx| {
                let root = dir.path().into();
                let w = cx.new(|cx| {
                    let mut w = new_workspace(root, Start::Folder, window, cx);
                    let command = "sh -c 'for i in $(seq 1 90); do echo \"[$i] compilando: erro na ação $i, erro de novo\"; done; exec cat'";
                    w.new_terminal(Some(command), false, window, cx);
                    w
                });
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        let mut keys = "cmd-shift-f e r r o enter enter enter enter enter".split(' ');
        for i in 0..110 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                if i >= 80
                    && let Some(key) = keys.next()
                {
                    window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                }
            })
            .unwrap();
        }
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("48-busca-terminal-{theme}.png")))
            .unwrap();
    }
    latty_base::config::set(before);
}

#[gpui::test]
fn clicar_no_arquivo_abre_na_linha(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::write(dir.path().join("c.txt"), "1\n2\n3\n4\n").unwrap();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    // sem o explorador, que também abriria o arquivo com um clique
    cx.simulate_keystrokes("escape cmd-e cmd-e");
    w.update_in(cx, |w, window, cx| {
        let command = "sh -c 'echo nada.txt:1 c.txt:3; exec cat'";
        w.new_terminal(Some(command), false, window, cx)
    });
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    wait(&t, cx, "o nome do arquivo", |s| s.contains("c.txt:3"));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let key = Modifiers {
        platform: cfg!(target_os = "macos"),
        alt: cfg!(not(target_os = "macos")),
        ..Default::default()
    };
    // procura com cliques, da esquerda para a direita, até algo abrir: o nome que
    // não existe vem antes, e não abre nada nem avisa erro
    let size = cx.update(|window, _| window.viewport_size());
    let places = (40..f32::from(size.height) as usize - 40)
        .step_by(15)
        .flat_map(|y| {
            (10..f32::from(size.width) as usize)
                .step_by(30)
                .map(move |x| (x, y))
        });
    let mut editor = None;
    for (x, y) in places {
        cx.simulate_click(point(px(x as f32), px(y as f32)), key);
        editor = w.read_with(cx, |w, _| w.focused_editor());
        if editor.is_some() {
            break;
        }
    }
    let editor = editor.expect("o arquivo aberto");
    assert!(summary(&w, cx).ends_with("[c.txt]"));
    let place = editor.read_with(cx, |e, cx| e.place(cx));
    assert!(place.contains("  3:1"), "{place}");
}

/// Clica na tela toda, de pouco em pouco, e diz os links que abriram.
fn click_everywhere(cx: &mut VisualTestContext, held: bool) -> Vec<String> {
    let key = Modifiers {
        platform: held && cfg!(target_os = "macos"),
        alt: held && cfg!(not(target_os = "macos")),
        ..Default::default()
    };
    let size = cx.update(|window, _| window.viewport_size());
    let mut found = Vec::new();
    for y in (40..f32::from(size.height) as usize - 40).step_by(15) {
        for x in (10..f32::from(size.width) as usize).step_by(90) {
            let at = point(px(x as f32), px(y as f32));
            cx.simulate_mouse_move(at, None, key);
            cx.simulate_click(at, key);
            found.extend(cx.opened_url().filter(|u| !found.contains(u)));
        }
    }
    found
}

#[gpui::test]
fn link_no_editor_abre(cx: &mut TestAppContext) {
    // só um arquivo: os cliques também passam pelo explorador
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("b.rs");
    let text = "// é ação: https://a.com/um.\nfn main() {}\n// (http://b.com/dois)\n";
    std::fs::write(&file, text).unwrap();
    let (w, cx) = open(dir.path(), Start::File(file), cx);
    cx.run_until_parked();
    cx.write_to_clipboard(ClipboardItem::new_string("antes".into()));
    assert!(click_everywhere(cx, false).is_empty());
    let found = click_everywhere(cx, true);
    assert_eq!(found, ["https://a.com/um", "http://b.com/dois"]);
    assert_eq!(clipboard(cx).as_deref(), Some("antes"));
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    assert_eq!(e.read_with(cx, |e, cx| e.text(cx)), text);
}

fn notebook_com_links(file: &Path) {
    let text = serde_json::json!({
        "cells": [
            { "cell_type": "markdown", "metadata": {},
              "source": "[uma pagina para abrir](https://a.com/texto)\n\n[um arquivo para nao abrir](file:///etc)" },
            { "cell_type": "code", "metadata": {}, "execution_count": 1,
              "source": "# veja https://a.com/codigo",
              "outputs": [
                { "output_type": "stream", "name": "stdout", "text": "oi\nem https://a.com/saida agora\n" },
                { "output_type": "execute_result", "metadata": {}, "execution_count": 1, "data": {
                    "text/html": "<table><tr><th>onde</th></tr><tr><td>https://a.com/tabela</td></tr></table>" } },
            ] },
        ],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 4,
    });
    std::fs::write(file, text.to_string()).unwrap();
}

#[gpui::test]
fn link_no_notebook_abre(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("n.ipynb");
    notebook_com_links(&file);
    let (_, cx) = open(dir.path(), Start::File(file), cx);
    cx.run_until_parked();
    // no texto formatado basta o clique
    assert_eq!(click_everywhere(cx, false), ["https://a.com/texto"]);
    let found = click_everywhere(cx, true);
    for part in ["texto", "codigo", "saida", "tabela"] {
        assert!(
            found.contains(&format!("https://a.com/{part}")),
            "{part}: {found:?}"
        );
    }
    assert_eq!(found.len(), 4, "{found:?}");
}

/// Links sublinhados no editor e no notebook, com o Cmd segurado.
#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn foto_links_ide() {
    let dir = tempfile::tempdir().unwrap();
    let code = dir.path().join("b.rs");
    let long = format!("// https://a.com/{}fim\n", "comprido/".repeat(20));
    std::fs::write(&code, format!("// veja https://a.com/um, e volte\n{long}")).unwrap();
    let book = dir.path().join("n.ipynb");
    notebook_com_links(&book);
    for (name, file) in [("38-link-editor", code), ("39-link-notebook", book)] {
        let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
        let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
            gpui_platform::current_headless_renderer()
        });
        cx.allow_parking();
        cx.update(crate::init);
        let window = cx
            .open_window(size(px(900.0), px(400.0)), |window, cx| {
                let root = dir.path().into();
                let w = cx.new(|cx| new_workspace(root, Start::File(file), window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        for _ in 0..20 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
        }
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
        std::fs::create_dir_all(&out).unwrap();
        // desce com o mouse e fotografa cada lugar em que aparece a mãozinha
        let ys: &[f32] = if name.starts_with("38") {
            &[88.0, 111.0]
        } else {
            &[165.0, 228.0, 277.0]
        };
        for (i, y) in ys.iter().enumerate() {
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                let event = gpui::MouseMoveEvent {
                    position: point(px(400.0), px(*y)),
                    modifiers: Modifiers {
                        platform: true,
                        ..Default::default()
                    },
                    pressed_button: None,
                };
                window.dispatch_event(gpui::PlatformInput::MouseMove(event), cx);
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
            cx.capture_screenshot(window.into())
                .unwrap()
                .save(out.join(format!("{name}-{i}.png")))
                .unwrap();
        }
    }
}

/// O link sublinhado, com o Cmd segurado.
#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn foto_link() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let command = "sh -c 'echo veja https://a.com/pagina, e depois volte; exec cat'";
    let session = terminal::spawn(Some(command), "/".into()).unwrap();
    let window = cx
        .open_window(size(px(600.0), px(120.0)), |_, cx| {
            cx.new(|cx| Terminal::new("t", session, cx))
        })
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    cx.run_until_parked();
    let modifiers = Modifiers {
        platform: true,
        ..Default::default()
    };
    // a primeira vez só desenha; a segunda já sabe onde está o mouse
    for _ in 0..2 {
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            let event = gpui::MouseMoveEvent {
                position: point(px(120.0), px(10.0)),
                modifiers,
                pressed_button: None,
            };
            window.dispatch_event(gpui::PlatformInput::MouseMove(event), cx);
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    cx.capture_screenshot(window.into())
        .unwrap()
        .save(out.join("36-link.png"))
        .unwrap();
}

/// A marca na barra de quem chamou, com a mensagem.
#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn foto_aviso() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let dir = project();
    let file = dir.path().join("a.txt");
    let window = cx
        .open_window(size(px(1100.0), px(300.0)), |window, cx| {
            let start = Start::File(file.clone());
            let w = cx.new(|cx| new_workspace(dir.path().into(), start, window, cx));
            w.update(cx, |w, cx| {
                let bell = "sh -c 'sleep 1; printf \"\\a\"; exec cat'";
                w.new_terminal(Some(bell), false, window, cx);
                w.open_path(&file, window, cx);
            });
            window.activate_window();
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })
    .unwrap();
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    cx.capture_screenshot(window.into())
        .unwrap()
        .save(out.join("37-aviso.png"))
        .unwrap();
}

#[gpui::test]
fn selecionar_no_editor_copia(cx: &mut TestAppContext) {
    let dir = project();
    let file = dir.path().join("b.rs");
    cx.update(crate::init);
    let mut editor = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let e = lacode::editor::FileEditor::open(file, window, cx).unwrap();
        editor = Some(e.clone());
        Root::new(e, window, cx)
    });
    cx.run_until_parked();
    drag(cx, (120.0, 10.0), 900.0);
    let copied = clipboard(cx).unwrap_or_default();
    assert!(
        !copied.is_empty() && "fn main() {}".ends_with(&copied),
        "{copied:?}"
    );
}

#[gpui::test]
fn git_marca_e_faz_commit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    // isolado das configurações do usuário
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "Teste"]);
    git(&["config", "user.email", "teste@exemplo.com"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    std::fs::write(root.join("a.txt"), "1\n2\n3\n4\n5\n6\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "inicio"]);
    std::fs::write(root.join("a.txt"), "1\n2\n3\n4\nCINCO\n6\n").unwrap();
    std::fs::write(root.join("b.txt"), "novo\n").unwrap();

    let (w, cx) = open(root, Start::Folder, cx);
    cx.simulate_keystrokes("cmd-g");
    assert!(summary(&w, cx).ends_with("[git: main]"));

    // sem nada marcado, não há commit
    cx.simulate_keystrokes("c");
    cx.run_until_parked();
    assert_eq!(git(&["rev-list", "--count", "HEAD"]).trim(), "1");

    // marca só o a.txt; o b.txt fica de fora
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    cx.simulate_keystrokes("c");
    cx.simulate_input("troca o cinco p a b");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        git(&["log", "-1", "--format=%s"]).trim(),
        "troca o cinco p a b"
    );
    assert_eq!(git(&["status", "--porcelain"]).trim(), "?? b.txt");

    // Enter abre o arquivo na linha que mudou
    std::fs::write(root.join("a.txt"), "1\n2\n3\n4\nCINCO\nSEIS\n").unwrap();
    cx.simulate_keystrokes("cmd-g cmd-g");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert!(summary(&w, cx).contains("[a.txt]"));
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    let place = e.read_with(cx, |e, cx| e.place(cx));
    assert!(place.starts_with("text  6:1"), "{place}");
}

#[gpui::test]
fn git_descarta_e_junta(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "Teste"]);
    git(&["config", "user.email", "teste@exemplo.com"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    let a = root.join("a.txt");
    std::fs::write(&a, "um\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "inicio"]);
    git(&["switch", "-qc", "ideia"]);
    git(&["commit", "-q", "--allow-empty", "-m", "da ideia"]);
    git(&["switch", "-q", "main"]);
    // apagado, para o teste não encher a Lixeira de verdade
    std::fs::remove_file(&a).unwrap();

    let (_, cx) = open(root, Start::Folder, cx);
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();
    cx.simulate_keystrokes("d");
    cx.simulate_prompt_answer("Cancelar");
    cx.run_until_parked();
    assert!(!a.exists());
    cx.simulate_keystrokes("d");
    cx.simulate_prompt_answer("Descartar");
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "um\n");

    cx.simulate_keystrokes("2");
    cx.run_until_parked();
    // na própria branch não há o que juntar: nem pergunta
    cx.simulate_keystrokes("m");
    assert!(!cx.has_pending_prompt());
    cx.simulate_keystrokes("down m");
    cx.simulate_prompt_answer("Juntar");
    cx.run_until_parked();
    assert_eq!(
        git(&["log", "-1", "--format=%s", "main"]).trim(),
        "da ideia"
    );
}

/// Repositório isolado das configurações do usuário, com um arquivo de 30 linhas.
fn repository(root: &Path) -> String {
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "Teste"]);
    git(&["config", "user.email", "teste@exemplo.com"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    let text: String = (1..=30).map(|n| format!("linha {n}\n")).collect();
    std::fs::write(root.join("a.txt"), &text).unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "inicio"]);
    text
}

/// Duas branches que mudaram as linhas 5 e 25 do mesmo arquivo.
fn clash(root: &Path) {
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    let text = repository(root);
    let change = |who: &str| {
        let text = text.replace("linha 5\n", &format!("cinco {who}\n"));
        let text = text.replace("linha 25\n", &format!("vinte e cinco {who}\n"));
        std::fs::write(root.join("a.txt"), text).unwrap();
        git(&["commit", "-qam", who]);
    };
    git(&["switch", "-qc", "ideia"]);
    change("da ideia");
    git(&["switch", "-q", "main"]);
    change("da main");
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
    }
}

#[gpui::test]
fn git_resolve_conflito(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    clash(root);
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    let read = || std::fs::read_to_string(root.join("a.txt")).unwrap();
    let before = read();
    let (w, cx) = open(root, Start::Folder, cx);

    // junta, dá conflito, desiste: volta tudo
    press(cx, "cmd-g 2 down m");
    cx.simulate_prompt_answer("Juntar");
    cx.run_until_parked();
    assert!(read().contains("<<<<<<<"));
    press(cx, "x");
    cx.simulate_prompt_answer("Desistir");
    cx.run_until_parked();
    assert_eq!(read(), before);

    // de novo; agora escolhe: o primeiro da outra, o segundo desta
    press(cx, "2 down m");
    cx.simulate_prompt_answer("Juntar");
    cx.run_until_parked();
    // fora dos trechos, e, o e j não fazem nada; c não deixa fazer o commit
    press(cx, "e o j c");
    assert!(read().contains("<<<<<<<"));
    press(cx, "t o e");
    let text = read();
    assert!(!text.contains("<<<<<<<"), "{text}");
    assert!(text.contains("\ncinco da ideia\n") && text.contains("vinte e cinco da main\n"));
    // a mensagem já vem escrita
    press(cx, "c enter");
    assert_eq!(
        git(&["log", "-1", "--format=%s"]).trim(),
        "Merge branch 'ideia'"
    );
    assert_eq!(
        git(&["log", "-1", "--format=%p"])
            .split_whitespace()
            .count(),
        2
    );
    assert!(summary(&w, cx).ends_with("[git: main]"));
}

#[gpui::test]
fn git_trechos_e_guardadas(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let text = repository(root);
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    let read = || std::fs::read_to_string(root.join("a.txt")).unwrap();
    let new = text
        .replace("linha 5\n", "CINCO\n")
        .replace("linha 25\n", "VINTE E CINCO\n");
    std::fs::write(root.join("a.txt"), &new).unwrap();
    let (w, cx) = open(root, Start::Folder, cx);

    // marca só o segundo trecho, e faz o commit dele
    press(cx, "cmd-g t down space escape c o k enter");
    let last = git(&["show", "--format=%s", "HEAD"]);
    assert!(last.starts_with("ok") && last.contains("+VINTE"), "{last}");
    assert!(!last.contains("+CINCO"), "{last}");
    assert_eq!(read(), new);

    // Enter abre na linha do trecho
    press(cx, "t enter");
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    let place = e.read_with(cx, |e, cx| e.place(cx));
    assert!(place.starts_with("text  5:1"), "{place}");

    // guarda o que sobrou, com nome, e traz de volta
    press(cx, "cmd-g g m e u enter");
    assert!(!read().contains("CINCO\nlinha 6"));
    assert!(git(&["stash", "list"]).contains("On main: meu"));
    press(cx, "4 enter");
    assert_eq!(read(), new);
    assert!(git(&["stash", "list"]).is_empty());

    // guarda outra vez e apaga a guardada, perguntando
    press(cx, "1 g enter 4 d");
    cx.simulate_prompt_answer("Cancelar");
    cx.run_until_parked();
    assert!(!git(&["stash", "list"]).is_empty());
    press(cx, "d");
    cx.simulate_prompt_answer("Apagar");
    cx.run_until_parked();
    assert!(git(&["stash", "list"]).is_empty());
}

/// O lagit com conflito, trechos e guardadas.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_git() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    clash(root);
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    std::fs::write(root.join("b.txt"), "guardado\n").unwrap();
    git(&[
        "--no-literal-pathspecs",
        "stash",
        "push",
        "-qu",
        "-m",
        "ideia pela metade",
    ]);
    let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
    std::fs::write(
        root.join("a.txt"),
        text.replace("linha 9\n", "NOVE\n")
            .replace("linha 28\n", ""),
    )
    .unwrap();
    let system = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(system, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let state = tempfile::tempdir().unwrap();
    cx.update(|cx| cx.set_global(lagit::review::Folder(state.path().into())));
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(1440.0), px(700.0)), |window, cx| {
            let w = cx.new(|cx| new_workspace(root.into(), Start::Folder, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    let mut shot = |name: &str, keys: &str| {
        let wait = |cx: &mut gpui::HeadlessAppContext, times| {
            for _ in 0..times {
                cx.advance_clock(Duration::from_millis(25));
                cx.run_until_parked();
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key.to_string().leak()).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            wait(&mut cx, 20);
        }
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    };
    shot("40-git-trechos", "cmd-g cmd-f t down");
    shot("41-git-guardadas", "escape 4");
    git(&["commit", "-qam", "mais"]);
    lagit::git::merge(root, "refs/heads/ideia", "ideia").unwrap_err();
    shot("42-git-conflito", "1 t");
    git(&["merge", "--abort"]);
    asks(root, state.path(), "deixa a mensagem mais simpática");
    let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
    let text = text.replace("linha 12\n", "linha 12, com carinho\n");
    std::fs::write(root.join("a.txt"), text).unwrap();
    std::fs::write(root.join("novo.txt"), "oi\n").unwrap();
    shot("43-claude-mudou", "escape 1 5");
}

/// O que o Claude Code conta quando a pessoa pede alguma coisa.
fn asks(root: &Path, state: &Path, prompt: &str) {
    let told = serde_json::json!({ "hook_event_name": "UserPromptSubmit",
        "session_id": "s1", "cwd": root, "prompt": prompt });
    lagit::review::hook(&told.to_string(), state).unwrap();
    std::thread::sleep(Duration::from_millis(3));
}

#[gpui::test]
fn git_o_que_o_claude_mudou(cx: &mut TestAppContext) {
    let (dir, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let other = tempfile::tempdir().unwrap();
    let (root, state) = (dir.path(), state.path());
    repository(root);
    let text = repository(other.path());
    let file = other.path().join("a.txt");
    let read = || std::fs::read_to_string(&file).unwrap();
    let (w, cx) = open(root, Start::Folder, cx);
    cx.update(|_, cx| cx.set_global(lagit::review::Folder(state.into())));

    // sem pedido nenhum, abre vazio; de novo, fecha
    press(cx, "cmd-r space d a v r t");
    assert!(w.read_with(cx, |w, _| w.has_git()));
    press(cx, "cmd-r");
    assert!(!w.read_with(cx, |w, _| w.has_git()));

    // mexeu em outro repositório: abre nele
    asks(other.path(), state, "muda");
    let new = text
        .replace("linha 5\n", "CINCO\n")
        .replace("linha 25\n", "VINTE E CINCO\n");
    std::fs::write(&file, &new).unwrap();
    // aceita o primeiro trecho, desfaz o segundo
    press(cx, "cmd-r t space d");
    cx.simulate_prompt_answer("Cancelar");
    cx.run_until_parked();
    assert_eq!(read(), new);
    let git = |args: &[&str]| lagit::git::run(other.path(), args).unwrap();
    assert!(
        git(&["diff", "--cached"]).is_empty(),
        "não marca para o commit"
    );

    // um pedido novo começa do zero; v volta a comparar com o anterior
    asks(other.path(), state, "outro");
    press(cx, "escape 1 5 a v a");
    assert_eq!(read(), new);
    asks(other.path(), state, "mais um");
    std::fs::write(other.path().join("b.txt"), "b").unwrap();
    press(cx, "1 5 enter");
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    assert!(e.read_with(cx, |e, _| e.path().ends_with("b.txt")));
}

#[gpui::test]
fn git_branches_e_historico(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "Teste"]);
    git(&["config", "user.email", "teste@exemplo.com"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["commit", "-q", "--allow-empty", "-m", "inicio"]);
    let (w, cx) = open(root, Start::Folder, cx);
    let now = || git(&["branch", "--show-current"]).trim().to_string();
    let mut press = |keys: &str| {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
        }
    };

    // criar: no campo, "n", "d" e os números são texto, e espaço vira traço
    press("cmd-g 2 n n d 1 space x enter");
    assert_eq!(now(), "nd1-x");
    // a atual fica em cima; Enter na outra troca
    press("down enter");
    assert_eq!(now(), "main");
    // escolher pelo menu do tile dá no mesmo que a tecla
    press("down cmd-j t r o c a r enter");
    assert_eq!(now(), "nd1-x");

    // apagar: pergunta, e a branch atual não pode
    press("up d");
    assert!(git(&["branch"]).contains("nd1-x"));
    press("down d");
    cx.simulate_prompt_answer("Apagar");
    cx.run_until_parked();
    assert_eq!(git(&["branch"]).trim(), "* nd1-x");

    // no histórico, c e d não fazem nada, e n cria uma branch a partir do commit
    // a barra de baixo mostra a branch
    assert_eq!(
        w.read_with(cx, |w, _| w.git_branch()).as_deref(),
        Some("nd1-x")
    );
    let mut press = |keys: &str| {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
        }
    };
    press("3 c d n o u t r a enter left right right");
    assert!(summary(&w, cx).ends_with("[git: outra]"));
}

/// Mexer em commits e tags, o filtro e os arquivos de um commit.
#[gpui::test]
fn git_acoes_novas(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let text = repository(root);
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    std::fs::write(root.join("a.txt"), text.replace("linha 5\n", "CINCO\n")).unwrap();
    std::fs::write(root.join("b.txt"), "b\n").unwrap();
    let (w, cx) = open(root, Start::Folder, cx);

    // commit com descrição: duas perguntas
    press(cx, "cmd-g space shift-c u m enter d o i s enter");
    assert_eq!(git(&["log", "-1", "--format=%B"]).trim(), "um\n\ndois");
    // o que faltou entra no mesmo commit
    press(cx, "space shift-a");
    cx.simulate_prompt_answer("Pôr");
    cx.run_until_parked();
    assert!(git(&["show", "--stat", "HEAD"]).contains("b.txt"));
    assert_eq!(git(&["rev-list", "--count", "HEAD"]).trim(), "2");

    // reescrever a mensagem, e uma tag no commit
    press(cx, "3 w x enter shift-t v 1 enter");
    assert_eq!(git(&["log", "-1", "--format=%s"]).trim(), "xum");
    assert_eq!(git(&["tag"]).trim(), "v1");
    // a tag aparece na outra página das branches, e sai de lá
    press(cx, "2 ] d");
    cx.simulate_prompt_answer("Apagar");
    cx.run_until_parked();
    assert!(git(&["tag"]).is_empty());

    // filtro: o que não existe não some com a lista; Esc tira
    press(cx, "[ 3 / i n i c enter y");
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(
        copied.as_deref(),
        Some(git(&["rev-parse", "HEAD~1"]).trim())
    );
    press(cx, "escape up up i");
    cx.simulate_prompt_answer("Inverter");
    cx.run_until_parked();
    assert!(!root.join("b.txt").exists());

    // desfazer o último commit deixa os arquivos como estão
    press(cx, "u");
    cx.simulate_prompt_answer("Desfazer");
    cx.run_until_parked();
    assert_eq!(git(&["rev-list", "--count", "HEAD"]).trim(), "2");
    assert!(!root.join("b.txt").exists());

    // Enter num commit anda pelos arquivos dele, e abre o escolhido
    press(cx, "3 ] ] [ [ enter enter");
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    assert!(e.read_with(cx, |e, _| e.path().ends_with("a.txt")));
}

/// O lagit num projeto com branches, em janela larga e estreita.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_lagit() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("receitas");
    std::fs::create_dir(root).unwrap();
    repository(root);
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    let write = |f: &str, t: &str| {
        let path = root.join(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, t).unwrap();
    };
    let save = |f: &str, t: &str, m: &str| {
        write(f, t);
        git(&["add", "-A"]);
        git(&["commit", "-qm", m]);
    };
    let code = "fn massa(ovos: u32) -> u32 {\n    let farinha = ovos * 100;\n    farinha\n}\n";
    save("src/massa.rs", code, "Receita da massa");
    save("src/molho.rs", "fn molho() {}\n", "Molho de tomate");
    git(&["tag", "v1.0"]);
    git(&["switch", "-qc", "sobremesas"]);
    save("src/pudim.rs", "fn pudim() {}\n", "Pudim de leite");
    save("src/bolo.rs", "fn bolo() {}\n", "Bolo de cenoura");
    git(&["switch", "-q", "main"]);
    save("README.md", "# Receitas\n", "Explica o projeto no README");
    git(&[
        "merge",
        "-q",
        "--no-ff",
        "-m",
        "Junta as sobremesas",
        "sobremesas",
    ]);
    git(&["tag", "v1.1"]);
    git(&["switch", "-qc", "bebidas"]);
    save("src/suco.rs", "fn suco() {}\n", "Suco de laranja");
    git(&["switch", "-q", "main"]);
    save(
        "src/molho.rs",
        "fn molho() {\n    tomate();\n}\n",
        "Molho com tomate de verdade",
    );
    save("src/forno.rs", "fn forno() {}\n", "Liga o forno antes");
    write("src/queijo.rs", "fn queijo() {}\n");
    git(&[
        "--no-literal-pathspecs",
        "stash",
        "push",
        "-qu",
        "-m",
        "queijo pela metade",
    ]);
    let code = code.replace("* 100", "* 120").replace(
        "    farinha\n",
        "    let agua = farinha / 2;\n    farinha + agua\n",
    );
    write("src/massa.rs", &code);
    write("src/forno.rs", "fn forno() {\n    aquece(180);\n}\n");
    write("docs/fotos/pizza.txt", "foto\n");
    git(&["add", "src/forno.rs"]);

    let system = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(system, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    for (size_name, width, height) in [("", 1440.0, 900.0), ("-estreito", 700.0, 620.0)] {
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let w = cx.new(|cx| new_workspace(root.clone(), Start::Folder, window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        let mut shot = |name: &str, keys: &str| {
            for key in keys.split_whitespace() {
                let key = Keystroke::parse(key.to_string().leak()).unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    window.draw(cx).clear(cx);
                    window.dispatch_keystroke(key, cx)
                })
                .unwrap();
                for _ in 0..12 {
                    cx.advance_clock(Duration::from_millis(25));
                    cx.run_until_parked();
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            // o primeiro desenho mede o tile; o segundo já sai no tamanho certo
            for _ in 0..2 {
                cx.update_window(window.into(), |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
                cx.run_until_parked();
            }
            cx.capture_screenshot(window.into())
                .unwrap()
                .save(out.join(format!("70-lagit-{name}{size_name}.png")))
                .unwrap();
        };
        let full = if size_name.is_empty() {
            "cmd-g cmd-f down down"
        } else {
            "cmd-g down down"
        };
        shot("mudancas", full);
        shot("historico", "3 down down down");
        shot("branches", "2 down");
    }
}

#[gpui::test]
fn busca_de_arquivo_e_paleta(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/Ação.md"), "oi\n").unwrap();
    let (w, cx) = open(dir.path(), Start::Folder, cx);
    // acha sem acento, e as letras não viram atalhos do explorador
    cx.simulate_keystrokes("cmd-p");
    cx.run_until_parked();
    cx.simulate_input("acao");
    cx.simulate_keystrokes("enter");
    assert!(summary(&w, cx).ends_with("[Ação.md]"));

    // as setas andam na lista; Esc volta para o arquivo
    cx.simulate_keystrokes("cmd-p");
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    assert!(summary(&w, cx).ends_with("Ação.md [b.rs]"));
    cx.simulate_keystrokes("cmd-p");
    cx.run_until_parked();
    cx.simulate_input("zzz");
    cx.simulate_keystrokes("enter escape");
    cx.simulate_input("x");
    assert!(summary(&w, cx).ends_with("[b.rs \u{25cf}]"));

    // a paleta age no arquivo que estava em uso
    cx.simulate_keystrokes("cmd-shift-p");
    cx.simulate_input("salvar");
    cx.simulate_keystrokes("enter");
    assert!(summary(&w, cx).ends_with("[b.rs]"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("b.rs")).unwrap(),
        "xfn main() {}\n"
    );
    cx.simulate_keystrokes("cmd-shift-p");
    cx.simulate_input("fechar");
    cx.simulate_keystrokes("enter");
    assert!(!summary(&w, cx).contains("b.rs"));
}

#[gpui::test]
fn busca_de_texto_no_projeto(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let text = "nada\n\n  uma Ação aqui\n";
    std::fs::write(dir.path().join("sub/c.md"), text).unwrap();
    let (w, cx) = open(dir.path(), Start::Folder, cx);
    let pause = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("cmd-t");
    // Enter antes do resultado não faz nada; depois abre na linha certa
    cx.simulate_input("acao aq");
    cx.simulate_keystrokes("enter");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "BUSCA");
    pause(cx);
    cx.simulate_keystrokes("enter");
    assert!(summary(&w, cx).ends_with("[c.md]"));
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    let place = e.read_with(cx, |e, cx| e.place(cx));
    assert!(place.starts_with("markdown  3:1"), "{place}");

    // sem resultado, Enter não abre nada e Esc volta para o arquivo
    cx.simulate_keystrokes("cmd-t");
    cx.simulate_input("inexistente");
    pause(cx);
    cx.simulate_keystrokes("enter escape");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "IDE");
}

/// Espera de verdade, fazendo o relógio dos testes andar junto.
fn until(
    cx: &mut VisualTestContext,
    what: &str,
    mut ok: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let start = Instant::now();
    loop {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        if ok(cx) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "esperei demais por: {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn code<'a>(
    dir: &Path,
    file: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(lacode::lsp::enable);
    let (w, cx) = open(dir, Start::File(dir.join(file)), cx);
    until(cx, "ligar", |cx| {
        let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
        e.read_with(cx, |e, _| e.connected())
    });
    (w, cx)
}

fn editor_text(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    w.read_with(cx, |w, cx| {
        w.focused_editor()
            .map_or(String::new(), |e| e.read(cx).text(cx))
    })
}

fn editor_text_of(e: &Entity<lacode::editor::FileEditor>, cx: &mut VisualTestContext) -> String {
    e.read_with(cx, |e, cx| e.text(cx))
}

fn errors(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    w.read_with(cx, |w, cx| {
        let e = w.focused_editor().unwrap();
        e.read(cx).problems().iter().filter(|p| p.error).count()
    })
}

fn place(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    w.read_with(cx, |w, cx| {
        let e = w.focused_editor().unwrap();
        let at = e.read(cx).here(cx);
        let name = at.path.file_name().unwrap().to_string_lossy().into_owned();
        format!("{name}:{}:{}", at.line + 1, at.column + 1)
    })
}

fn menu_open(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    w.read_with(cx, |w, cx| {
        w.focused_editor()
            .is_some_and(|e| e.read(cx).suggesting(cx))
    })
}

/// Com o clangd de verdade, que já vem no Mac com as ferramentas da Apple.
#[gpui::test]
fn ide_em_c(cx: &mut TestAppContext) {
    if !Path::new("/usr/bin/clangd").exists() {
        return eprintln!("sem clangd: pulei");
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("compile_flags.txt"), "-Wall\n").unwrap();
    std::fs::write(root.join("soma.h"), "int somar(int a, int b);\n").unwrap();
    let main = "#include \"soma.h\"\n// 😀 ação\nint main(void) {\n  return somar(1, 2);\n}\n";
    std::fs::write(root.join("main.c"), main).unwrap();
    let (w, cx) = code(root, "main.c", cx);

    // sugestão: escreve o começo, aceita com Enter
    cx.simulate_keystrokes("down down end enter");
    cx.simulate_input("som");
    until(cx, "sugestões", |cx| menu_open(&w, cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let text = editor_text(&w, cx);
    assert!(text.contains("{\n  somar"), "{text}");

    // do jeito que ficou está errado: aparece o erro, e desfazer limpa
    until(cx, "erro", |cx| errors(&w, cx) > 0);
    cx.simulate_keystrokes("f8");
    cx.run_until_parked();
    assert!(place(&w, cx).starts_with("main.c:"));
    while editor_text(&w, cx) != main {
        let before = editor_text(&w, cx);
        cx.simulate_keystrokes("cmd-z");
        assert_ne!(before, editor_text(&w, cx), "desfazer não voltou ao começo");
    }
    until(cx, "sem erro", |cx| errors(&w, cx) == 0);

    // ir para a definição, em outro arquivo, e voltar
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    cx.update(|window, cx| e.update(cx, |e, cx| e.go_to_column(3, 11, window, cx)));
    cx.simulate_keystrokes("f12");
    until(cx, "definição", |cx| place(&w, cx) == "soma.h:1:5");
    cx.simulate_keystrokes("cmd-b");
    cx.run_until_parked();
    assert_eq!(place(&w, cx), "main.c:4:12");

    // renomear muda os dois abertos, depois que o clangd leu o segundo
    for _ in 0..40 {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(25));
    }
    cx.simulate_keystrokes("f2");
    until(cx, "campo de renomear", |cx| {
        e.read_with(cx, |e, cx| e.renaming(cx))
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("juntar");
    cx.simulate_keystrokes("enter");
    until(cx, "renomear", |cx| {
        editor_text(&w, cx).contains("juntar(1, 2)")
    });
    cx.simulate_keystrokes("cmd-left");
    cx.run_until_parked();
    w.read_with(cx, |w, cx| {
        assert!(
            w.summary(cx).contains("soma.h \u{25cf}"),
            "{}",
            w.summary(cx)
        )
    });

    // conserto sugerido: falta um ";"
    std::fs::write(root.join("soma.h"), "int juntar(int a, int b);\n").unwrap();
    let broken = editor_text_of(&e, cx).replace("2);", "2)");
    std::fs::write(root.join("main.c"), &broken).unwrap();
    cx.update(|window, cx| {
        e.update(cx, |e, cx| {
            // o de antes não interessa mais
            e.save(cx).unwrap();
            std::fs::write(e.path(), &broken).unwrap();
            e.check_disk(window, cx);
            e.focus_handle(cx).focus(window, cx);
        })
    });
    w.update_in(cx, |w, window, cx| w.focus_editor(&e, window, cx));
    until(cx, "erro do ;", |cx| errors(&w, cx) == 1);
    cx.simulate_keystrokes("f8 cmd-.");
    until(cx, "consertos", |cx| e.read_with(cx, |e, cx| e.fixing(cx)));
    cx.simulate_keystrokes("enter");
    until(cx, "consertar", |cx| {
        editor_text_of(&e, cx).contains("(1, 2);")
    });

    // comentar
    cx.update(|window, cx| {
        e.update(cx, |e, cx| {
            e.focus_handle(cx).focus(window, cx);
            e.go_to_column(3, 3, window, cx)
        })
    });
    cx.simulate_keystrokes("cmd-/");
    assert!(
        e.read_with(cx, |e, cx| e.text(cx))
            .contains("// return juntar")
    );
}

/// Com o rust-analyzer e o ty de verdade. Demora uns segundos:
/// cargo test -p latty ide_ -- --ignored
#[gpui::test]
#[ignore]
fn ide_em_rust(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("src")).unwrap();
    let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
    write(
        "Cargo.toml",
        "[package]\nname = \"p\"\nedition = \"2024\"\n",
    );
    write(
        "src/conta.rs",
        "pub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    write(
        "src/main.rs",
        "mod conta;\n\nfn main() {\n    let nomes: Vec<String> = Vec::new();\n    println!(\"{}\", conta::dobro(2));\n}\n",
    );
    let (w, cx) = code(root, "src/main.rs", cx);
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    let go = |cx: &mut VisualTestContext, line, column| {
        cx.update(|window, cx| e.update(cx, |e, cx| e.go_to_column(line, column, window, cx)))
    };
    // espera ele entender o projeto
    until(cx, "ficar pronto", |cx| {
        if place(&w, cx).starts_with("main.rs") {
            go(cx, 4, 27);
            cx.simulate_keystrokes("f12");
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(300));
            cx.run_until_parked();
        }
        place(&w, cx).starts_with("conta.rs:1:8")
    });
    cx.simulate_keystrokes("cmd-b");
    cx.run_until_parked();
    assert!(place(&w, cx).starts_with("main.rs"), "{}", place(&w, cx));

    // métodos depois do ponto
    go(cx, 3, 40);
    cx.simulate_keystrokes("end enter");
    cx.simulate_input("nomes.");
    until(cx, "métodos", |cx| menu_open(&w, cx));
    // daqui em diante não espera o rust-analyzer: Enter logo depois vale
    cx.simulate_input("is_em");
    cx.run_until_parked();
    assert!(menu_open(&w, cx), "a lista não pode fechar entre as letras");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(
        editor_text(&w, cx).contains("nomes.is_empty()"),
        "{}",
        editor_text(&w, cx)
    );

    // salvar formata: o recuo torto é consertado
    cx.simulate_keystrokes("home home");
    cx.simulate_input("          let  a=1;");
    cx.simulate_keystrokes("cmd-s");
    cx.run_until_parked();
    until(cx, "salvar", |cx| e.read_with(cx, |e, _| !e.dirty()));
    // onde é usado
    go(cx, 0, 5);
    cx.simulate_keystrokes("shift-f12");
    until(cx, "usos", |cx| {
        w.read_with(cx, |w, _| w.mode_name()) == "LISTA"
    });
    cx.simulate_keystrokes("escape");

    // renomear mexe no arquivo fechado também
    let conta = root.join("src/conta.rs");
    let line = editor_text(&w, cx)
        .lines()
        .position(|l| l.contains("dobro"))
        .unwrap() as u32;
    go(cx, line, 28);
    cx.simulate_keystrokes("f2");
    until(cx, "campo", |cx| e.read_with(cx, |e, cx| e.renaming(cx)));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("vezes2");
    cx.simulate_keystrokes("enter");
    until(cx, "renomear", |cx| {
        editor_text(&w, cx).contains("vezes2(2)")
    });
    until(cx, "o outro arquivo", |cx| {
        w.read_with(cx, |w, cx| w.summary(cx))
            .contains("conta.rs \u{25cf}")
            || std::fs::read_to_string(&conta).unwrap().contains("vezes2")
    });
}

#[gpui::test]
#[ignore]
fn ide_em_python(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let text = "class Pessoa:\n    def falar(self) -> str:\n        return 1\n\np = Pessoa()\n";
    std::fs::write(root.join("a.py"), text).unwrap();
    let (w, cx) = code(root, "a.py", cx);
    until(cx, "erro de tipo", |cx| errors(&w, cx) == 1);
    cx.simulate_keystrokes("f8");
    assert!(place(&w, cx).starts_with("a.py:3:"), "{}", place(&w, cx));
    cx.simulate_keystrokes("cmd-a right");
    cx.simulate_input("p.fal");
    until(cx, "sugestão", |cx| menu_open(&w, cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(
        editor_text(&w, cx).contains("p.falar"),
        "{}",
        editor_text(&w, cx)
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("end enter");
    cx.simulate_input("x   =  1");
    cx.simulate_keystrokes("cmd-s");
    until(cx, "formatar e salvar", |_| {
        std::fs::read_to_string(root.join("a.py"))
            .unwrap()
            .ends_with("x = 1\n")
    });
}

/// O Claude mexe num arquivo fechado e logo depois a pessoa renomeia.
#[gpui::test]
#[ignore]
fn ide_em_python_renomeia_o_que_mudou_por_fora(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("pyproject.toml"), "").unwrap();
    std::fs::write(root.join("a.py"), "def dobro(x):\n    return x * 2\n").unwrap();
    let b = root.join("b.py");
    std::fs::write(&b, "from a import dobro\nprint(dobro(1))\n").unwrap();
    let (w, cx) = code(root, "a.py", cx);
    let e = w.read_with(cx, |w, _| w.focused_editor().unwrap());
    cx.update(|window, cx| e.update(cx, |e, cx| e.go_to_column(0, 5, window, cx)));
    // primeiro ele aprende onde cada coisa está
    cx.simulate_keystrokes("shift-f12");
    until(cx, "usos", |cx| {
        w.read_with(cx, |w, _| w.mode_name()) == "LISTA"
    });
    cx.simulate_keystrokes("escape");
    std::fs::write(
        &b,
        "import os\nimport sys\n\nfrom a import dobro\nprint(dobro(1))\n",
    )
    .unwrap();
    cx.simulate_keystrokes("f2");
    until(cx, "campo", |cx| e.read_with(cx, |e, cx| e.renaming(cx)));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("vezes2");
    cx.simulate_keystrokes("enter");
    until(cx, "renomear", |cx| {
        editor_text_of(&e, cx).contains("def vezes2")
    });
    assert_eq!(
        std::fs::read_to_string(&b).unwrap(),
        "import os\nimport sys\n\nfrom a import vezes2\nprint(vezes2(1))\n"
    );
}

/// Roda num shell de verdade, mas sem passar pelo histórico.
#[gpui::test]
fn roda_o_codigo(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("oi d'água.sh");
    std::fs::write(&file, "echo $((40+2)) fim; exit 3\n").unwrap();
    let (w, cx) = open(dir.path(), Start::File(file), cx);
    cx.simulate_keystrokes("f5");
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    wait(&t, cx, "o resultado", |s| {
        s.contains("42 fim") && s.contains("com erro (3)")
    });
    cx.simulate_keystrokes("enter");
    until(cx, "voltar ao código", |cx| {
        w.read_with(cx, |w, _| w.focused_editor().is_some())
    });
    assert!(!summary(&w, cx).contains("rodar"));
}

#[gpui::test]
fn continua_de_onde_parou(cx: &mut TestAppContext) {
    use crate::session::{Saved, Session, SessionFile};
    let dir = project();
    let state = tempfile::tempdir().unwrap();
    let file = state.path().join("sessao.json");
    let sub = dir.path().join("dentro");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("c.txt"), "oi\n").unwrap();
    let sub = sub.canonicalize().unwrap();
    cx.update(|cx| cx.set_global(SessionFile(file.clone())));
    let before = {
        let (w, cx) = open(dir.path(), Start::File(sub.join("c.txt")), cx);
        // dois terminais empilhados, com a largura mudada, e o foco no arquivo
        cx.simulate_keystrokes("cmd-enter cmd-shift-enter cmd-= cmd-g cmd-left cmd-left");
        let before = summary(&w, cx);
        assert!(before.contains("[c.txt]"), "{before}");
        assert!(w.update_in(cx, |w, window, cx| w.should_close(window, cx)));
        let saved = w.read_with(cx, |w, cx| w.session_now(cx));
        assert_eq!(Session::read(&file), Some(saved));
        before
    };
    let saved = Session::read(&file).unwrap();

    // abre como sempre, sem apagar a guardada; o R do menu traz tudo de volta
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(Session::read(&file).as_ref(), Some(&saved));
    cx.simulate_keystrokes("r");
    assert_eq!(summary(&w, cx), before);
    assert_eq!(w.read_with(cx, |w, cx| w.session_now(cx)), saved);
    let folder = Saved::Terminal(sub.clone());
    assert_eq!(saved.columns[2].tiles, [folder.clone(), folder]);
    assert!(saved.columns[2].sized);
    // já com trabalho aberto, o R do menu não faz nada
    cx.simulate_keystrokes("cmd-, r escape");
    assert_eq!(summary(&w, cx), before);

    // o que sumiu fica de fora, sem criar arquivo vazio; terminal usado não fecha
    std::fs::remove_dir_all(&sub).unwrap();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    cx.simulate_keystrokes("escape");
    cx.simulate_input("x");
    cx.simulate_keystrokes("cmd-, r");
    let now = summary(&w, cx);
    assert!(!now.contains("c.txt") && !sub.exists(), "{now}");
    let kinds = w.read_with(cx, |w, cx| w.session_now(cx)).columns;
    let terminals = kinds.iter().flat_map(|c| &c.tiles);
    let terminals = terminals.filter(|t| matches!(t, Saved::Terminal(_)));
    assert_eq!(terminals.count(), 3);
}

/// `lacode .` e `lacode arquivo`, digitados no terminal, abrem na mesma janela.
#[gpui::test]
fn comando_lacode(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let sub = root.join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("c.txt"), "três\n").unwrap();
    let socket = root.join("s");
    let asked = crate::remote::listen(&socket).unwrap();
    let (w, cx) = open(&root, Start::Terminal, cx);
    w.update_in(cx, |w, window, cx| w.listen(asked, window, cx));
    cx.simulate_keystrokes("escape");
    let alone = summary(&w, cx);

    // sem explorador: abre na pasta pedida, com o teclado nele
    crate::remote::ask(&socket, &sub).unwrap();
    until(cx, "o explorador", |cx| summary(&w, cx) != alone);
    let with = summary(&w, cx);
    assert!(with.starts_with('['), "{with}");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "EXPLORADOR");
    // a pasta já vem aberta e escolhida: o arquivo é a linha de baixo
    cx.simulate_keystrokes("down enter");
    assert!(summary(&w, cx).contains("[c.txt]"));

    // um arquivo, mesmo que ainda não exista
    crate::remote::ask(&socket, &sub.join("novo.txt")).unwrap();
    until(cx, "o arquivo novo", |cx| {
        summary(&w, cx).contains("[novo.txt")
    });

    // pedir a mesma pasta de novo volta a escolhê-la
    crate::remote::ask(&socket, &sub).unwrap();
    until(cx, "a mesma pasta", |cx| {
        summary(&w, cx).starts_with("[sub]")
    });
    cx.simulate_keystrokes("down enter");
    assert!(summary(&w, cx).contains("[c.txt]"));

    // com o explorador aberto: troca a pasta, e pedir de novo não o fecha
    crate::remote::ask(&socket, &root).unwrap();
    until(cx, "a outra pasta", |cx| summary(&w, cx).starts_with('['));
    crate::remote::ask(&socket, &root).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(summary(&w, cx).starts_with('['), "continua aberto");
    // a pasta de antes fica aberta e escolhida: sub, c.txt, a.txt
    cx.simulate_keystrokes("down down enter");
    let end = summary(&w, cx);
    assert!(end.contains("[a.txt]"), "{end}");

    // janela que já fechou
    assert!(crate::remote::ask(&root.join("nada"), &root).is_err());
}

/// Abrir numa pasta leva até ela, mas as outras continuam na árvore.
#[gpui::test]
fn lacode_foca_sem_esconder_as_outras(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    for (folder, file) in [("um", "a.txt"), ("dois", "b.txt")] {
        std::fs::create_dir(home.join(folder)).unwrap();
        std::fs::write(home.join(folder).join(file), "").unwrap();
    }
    cx.update(|cx| cx.set_global(Home(home.clone())));
    let (w, cx) = open(&home.join("dois"), Start::Folder, cx);
    let title = |p: &Path| format!("[{}]", p.file_name().unwrap().to_string_lossy());

    // a árvore: dois (aberta e escolhida), b.txt, um
    assert!(summary(&w, cx).starts_with("[dois]"));
    cx.simulate_keystrokes("down enter");
    assert!(summary(&w, cx).contains("[b.txt]"));

    // a pasta vizinha está logo ali, e abri-la não troca a do projeto
    cx.simulate_keystrokes("cmd-e down enter down enter");
    let now = summary(&w, cx);
    assert!(now.contains("[a.txt]") && now.starts_with("dois "), "{now}");

    // subir: a mãe vira a do projeto, e a escolhida é a pasta de onde se veio
    cx.simulate_keystrokes("cmd-e -");
    assert!(summary(&w, cx).starts_with(&title(&home)));
    cx.simulate_keystrokes("shift-c");
    assert!(summary(&w, cx).starts_with("[dois]"));

    // renomear a pasta do projeto: o título e os arquivos abertos acompanham
    cx.simulate_keystrokes("r cmd-a");
    cx.simulate_input("tres");
    cx.simulate_keystrokes("enter");
    assert!(home.join("tres/b.txt").is_file() && !home.join("dois").exists());
    assert!(summary(&w, cx).starts_with("[tres]"));

    // apagada (aqui, por fora, para não encher a Lixeira), vale a de cima
    cx.simulate_keystrokes("d");
    std::fs::remove_dir_all(home.join("tres")).unwrap();
    cx.simulate_prompt_answer("Mandar para a Lixeira");
    until(cx, "a pasta de cima", |cx| {
        summary(&w, cx).starts_with(&title(&home))
    });

    // dá para subir além da pasta pessoal
    cx.simulate_keystrokes("-");
    let now = summary(&w, cx);
    assert!(now.starts_with(&title(home.parent().unwrap())), "{now}");
}

/// `lagit` e `lagit pasta`, digitados no terminal, abrem o Git na mesma janela.
#[gpui::test]
fn comando_lagit(cx: &mut TestAppContext) {
    let (one, two) = (project(), project());
    let one = one.path().canonicalize().unwrap();
    let two = two.path().canonicalize().unwrap();
    repository(&one);
    repository(&two);
    lagit::git::run(&two, &["switch", "-qc", "outra"]).unwrap();
    let place = tempfile::tempdir().unwrap();
    let socket = place.path().join("s");
    let asked = crate::remote::listen(&socket).unwrap();
    let (w, cx) = open(&one, Start::Terminal, cx);
    w.update_in(cx, |w, window, cx| w.listen(asked, window, cx));
    cx.simulate_keystrokes("escape");
    let tiles = |cx: &mut VisualTestContext| summary(&w, cx).matches("git: ").count();
    let shown = |cx: &mut VisualTestContext| w.read_with(cx, |w, cx| w.git_shown(cx));
    assert_eq!(tiles(cx), 0);

    for folder in [&one, &two, &two] {
        assert!(crate::remote::ask_git(&socket, folder).unwrap());
        until(cx, "o Git da pasta", |cx| {
            shown(cx).as_ref() == Some(folder)
        });
        // um tile só, com o teclado nele; pedir de novo não o fecha
        cx.run_until_parked();
        assert_eq!(tiles(cx), 1, "{}", summary(&w, cx));
        assert!(w.read_with(cx, |w, _| w.git_focused()));
        assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GIT");
    }

    // janela que já fechou, e latty antigo, que fecha a conversa sem responder
    assert!(crate::remote::ask_git(&place.path().join("nada"), &one).is_err());
    let old = place.path().join("antigo");
    let listener = std::os::unix::net::UnixListener::bind(&old).unwrap();
    std::thread::spawn(move || {
        std::io::read_to_string(listener.accept().unwrap().0).unwrap();
    });
    assert!(!crate::remote::ask_git(&old, &one).unwrap());
}

/// `lagit` fora do latty abre uma janela já no Git.
#[gpui::test]
fn comeca_no_git(cx: &mut TestAppContext) {
    let dir = project();
    repository(dir.path());
    let (w, cx) = open(dir.path(), Start::Git, cx);
    assert!(w.read_with(cx, |w, _| w.git_focused()));
}

/// A barra de baixo diz o que está rodando no terminal, e volta quando termina.
#[gpui::test]
fn barra_mostra_o_programa(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let dir = project();
    for name in ["claude", "agy", "codex", "git"] {
        let path = dir.path().join(name);
        std::fs::write(&path, "#!/bin/sh\ncat\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (w, cx) = open(dir.path(), Start::File(dir.path().join("a.txt")), cx);
    let shell = format!("env HISTFILE='{}/h' /bin/sh -i", dir.path().display());
    w.update_in(cx, |w, window, cx| {
        w.new_terminal(Some(&shell), false, window, cx).unwrap()
    });
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    wait(&t, cx, "o shell", |s| s.contains('$'));
    let mode = |cx: &mut VisualTestContext| w.read_with(cx, |w, _| w.mode_name());
    let tick = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    };
    assert_eq!(mode(cx), "TERMINAL");

    for (command, name, page) in [
        ("./claude", "CLAUDE", "Claude"),
        ("./agy", "GEMINI", "Gemini"),
        ("./codex", "GPT", "GPT"),
        ("./git", "GIT", "Terminal"),
        ("cat", "CAT", "Terminal"),
    ] {
        cx.simulate_input(command);
        cx.simulate_keystrokes("enter");
        until(cx, name, |cx| {
            tick(cx);
            mode(cx) == name
        });
        cx.simulate_keystrokes("cmd-k");
        assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some(page));
        // em outro tile, a barra é a dele
        cx.simulate_keystrokes("escape cmd-left");
        assert_eq!(mode(cx), "IDE");
        cx.simulate_keystrokes("cmd-right");
        assert_eq!(mode(cx), name);
        cx.simulate_keystrokes("ctrl-d");
        until(cx, "voltar ao shell", |cx| {
            tick(cx);
            mode(cx) == "TERMINAL"
        });
    }
}

/// Comando demorado e sino: marca na barra com o latty na frente, aviso do sistema
/// fora dele, e nada no tile que a pessoa está olhando.
#[gpui::test]
fn avisa_quando_termina(cx: &mut TestAppContext) {
    let dir = project();
    cx.update(|cx| cx.set_app_identity("teste", "latty"));
    let (w, cx) = open(dir.path(), Start::File(dir.path().join("a.txt")), cx);
    // um shell de verdade, mas com o histórico dele na pasta do teste
    let shell = format!("env HISTFILE='{}/h' /bin/sh -i", dir.path().display());
    let id = w.update_in(cx, |w, window, cx| {
        w.new_terminal(Some(&shell), false, window, cx).unwrap()
    });
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    let program = |cx: &mut VisualTestContext| t.read_with(cx, |t, _| t.program());
    wait(&t, cx, "o shell", |s| s.contains('$'));
    assert_eq!(program(cx), None, "shell livre");

    // roda o `cat`, deixa o relógio do teste andar e termina com Ctrl+D
    let run = |cx: &mut VisualTestContext, secs: u64, leave: &str| {
        cx.simulate_input("cat");
        cx.simulate_keystrokes("enter");
        until(cx, "o cat rodar", |cx| {
            program(cx).as_deref() == Some("cat")
        });
        for _ in 0..secs {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        }
        cx.simulate_keystrokes("ctrl-d");
        // sai do terminal antes de o latty perceber que acabou
        cx.simulate_keystrokes(leave);
        until(cx, "o cat sair", |cx| program(cx).is_none());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    };
    let calling = |cx: &mut VisualTestContext| w.read_with(cx, |w, cx| w.calling(cx)).len();

    // a janela de teste nasce sem estar na frente
    cx.update(|w, _| w.activate_window());
    cx.run_until_parked();
    run(cx, 15, "");
    assert_eq!(calling(cx), 0, "a pessoa está olhando");
    run(cx, 3, "cmd-left");
    assert_eq!(calling(cx), 0, "rápido demais");
    cx.simulate_keystrokes("cmd-right");
    run(cx, 15, "cmd-left");
    assert_eq!(calling(cx), 1);
    assert!(
        cx.shown_system_notifications().is_empty(),
        "latty na frente"
    );
    cx.simulate_keystrokes("cmd-right");
    assert_eq!(calling(cx), 0, "foi ver");

    // fora do latty: o sino vira um aviso do sistema, uma vez só
    cx.deactivate_window();
    for _ in 0..2 {
        t.update(cx, |_, cx| cx.emit(terminal::TerminalEvent::Bell));
        cx.run_until_parked();
    }
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].title.ends_with("chamou você"), "{:?}", shown[0]);
    // clicar nele leva ao terminal
    w.update_in(cx, |w, window, cx| {
        w.open_path(&dir.path().join("a.txt"), window, cx)
    });
    assert!(w.read_with(cx, |w, _| w.focused_terminal().is_none()));
    cx.simulate_system_notification_response(gpui::SystemNotificationResponse {
        tag: shown[0].tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
    assert!(w.read_with(cx, |w, _| w.focused_terminal().is_some()));
    assert_eq!(calling(cx), 0);
    assert!(cx.delivered_system_notifications().is_empty());

    // o sino de verdade, pelo terminal
    cx.simulate_input("sleep 1; printf '\\a'");
    cx.simulate_keystrokes("enter cmd-left");
    until(cx, "o sino", |cx| calling(cx) == 1);
    w.update_in(cx, |w, window, cx| w.close(id, window, cx));
    assert_eq!(calling(cx), 0);
}

#[gpui::test]
fn terminal_novo_abre_onde_estou(cx: &mut TestAppContext) {
    let dir = project();
    let sub = dir.path().join("dentro");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("c.txt"), "oi\n").unwrap();
    let sub = sub.canonicalize().unwrap();
    let (w, cx) = open(dir.path(), Start::File(sub.join("c.txt")), cx);
    let folder = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
        t.read_with(cx, |t, _| t.folder())
    };
    // a partir do arquivo, e depois a partir do próprio terminal
    for keys in ["cmd-enter", "cmd-enter", "cmd-shift-enter"] {
        cx.simulate_keystrokes(keys);
        assert_eq!(folder(cx).as_ref(), Some(&sub), "{keys}");
    }
    assert_eq!(summary(&w, cx).matches("terminal").count(), 3);
    // o Claude também (aqui, o `cat` no lugar dele)
    w.update_in(cx, |w, window, cx| {
        w.new_terminal(Some("cat"), false, window, cx)
    });
    assert_eq!(folder(cx).as_ref(), Some(&sub));
    // a pasta foi apagada: abre na do projeto
    std::fs::remove_dir_all(&sub).unwrap();
    cx.simulate_keystrokes("cmd-enter");
    assert_eq!(folder(cx), dir.path().canonicalize().ok());
}

#[gpui::test]
fn notebook(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("n.ipynb");
    std::fs::write(&file, "").unwrap();
    let (w, cx) = open(dir.path(), Start::File(file.clone()), cx);
    let n = w.read_with(cx, |w, _| w.focused_notebook().unwrap());
    let cells = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        n.read_with(cx, |n, cx| n.summary(cx))
    };
    let out = |i: usize, cx: &mut VisualTestContext| cells(cx)[i].1.clone();

    // escreve e roda; a última célula cria a próxima, já dentro dela
    cx.simulate_keystrokes("enter");
    cx.simulate_input("x = 20");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("print('oi')");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("x + 1");
    cx.simulate_keystrokes("ctrl-enter");
    until(cx, "a conta com a variável", |cx| out(1, cx) == "21");
    assert_eq!(cells(cx)[0], ("x = 20\nprint('oi')".into(), "oi".into()));
    assert!(!w.read_with(cx, |w, _| w.focused_terminal().is_some()));
    assert!(summary(&w, cx).contains("[n.ipynb \u{25cf}]"));

    // fora das células as letras são comandos; dentro, escrevem
    cx.simulate_keystrokes("b");
    assert_eq!(cells(cx).len(), 3);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("ab");
    assert_eq!(cells(cx)[2].0, "ab");
    // seta na ponta passa para a célula vizinha
    cx.simulate_keystrokes("up");
    assert_eq!(n.read_with(cx, |n, _| (n.at(), n.editing())), (1, true));
    // o Shift anda, sem escrever
    cx.simulate_keystrokes("shift-d");
    assert_eq!(cells(cx)[1].0, "x + 1");
    cx.simulate_keystrokes("escape down d d");
    assert_eq!(cells(cx).len(), 2);
    cx.simulate_keystrokes("z");
    assert_eq!(cells(cx)[2].0, "ab");
    cx.simulate_keystrokes("alt-up");
    assert_eq!(cells(cx)[1].0, "ab");
    cx.simulate_keystrokes("x v");
    assert_eq!(cells(cx)[2].0, "ab");

    // um erro para a fila
    cx.simulate_keystrokes("f5");
    until(cx, "o erro", |cx| {
        out(2, cx).contains("NameError") && !n.read_with(cx, |n, _| n.busy())
    });
    assert_eq!(out(1, cx), "21");

    // parar no meio
    cx.simulate_keystrokes("enter cmd-a");
    cx.simulate_input("print('foi')");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("while 1: pass");
    cx.simulate_keystrokes("ctrl-enter");
    until(cx, "começar", |cx| out(2, cx) == "foi");
    cx.simulate_keystrokes("i i");
    until(cx, "parar", |cx| {
        out(2, cx).contains("KeyboardInterrupt") && !n.read_with(cx, |n, _| n.busy())
    });

    // vira texto, salva, e o arquivo tem tudo
    cx.simulate_keystrokes("m cmd-s");
    assert!(summary(&w, cx).contains("[n.ipynb]"));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"cell_type\": \"markdown\"") && text.contains("\"21\""));
    // mudou por fora: recarrega
    std::fs::write(&file, text.replace("x = 20", "x = 99")).unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(later)
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(cells(cx)[0].0.starts_with("x = 99"));

    // reiniciar apaga as variáveis; falta de biblioteca vem com conselho
    cx.simulate_keystrokes("end 0 0 b enter");
    cx.simulate_input("import nao_existe_isso");
    cx.simulate_keystrokes("ctrl-enter");
    until(cx, "o conselho", |cx| {
        n.read_with(cx, |n, _| n.hint().is_some())
    });
    // não salvo: pergunta antes de fechar
    cx.simulate_keystrokes("cmd-w");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Não salvar");
    assert!(!summary(&w, cx).contains("n.ipynb"));
}

#[gpui::test]
fn notebook_comprido_rola(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("n.ipynb");
    let cell = r#"{"cell_type":"code","metadata":{},"outputs":[],"source":"a\nb\nc"}"#;
    let all = vec![cell; 200].join(",");
    let text = format!(r#"{{"cells":[{all}],"metadata":{{}},"nbformat":4,"nbformat_minor":4}}"#);
    std::fs::write(&file, text).unwrap();
    let (w, cx) = open(dir.path(), Start::File(file), cx);
    let n = w.read_with(cx, |w, _| w.focused_notebook().unwrap());
    let scrolled = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        n.read_with(cx, |n, _| n.scrolled())
    };
    // com o mouse em cima do código
    let size = cx.update(|window, _| window.viewport_size());
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(size.width * 0.7, size.height * 0.4),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-300.0))),
        ..Default::default()
    });
    assert_eq!(scrolled(cx), 300.0);
    cx.simulate_keystrokes("end");
    let end = scrolled(cx);
    assert!(end > 10000.0, "{end}");
    cx.simulate_keystrokes("up up");
    assert_eq!(scrolled(cx), end);
    let start = Instant::now();
    cx.simulate_keystrokes("home");
    assert_eq!(scrolled(cx), 0.0);
    eprintln!("200 células: {:?} por tecla", start.elapsed());
}

#[gpui::test]
fn notebook_com_defeito_abre_como_texto(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("n.ipynb");
    std::fs::write(&file, "{ \"cells\": ").unwrap();
    let (w, cx) = open(dir.path(), Start::File(file), cx);
    cx.run_until_parked();
    assert!(w.read_with(cx, |w, _| w.focused_editor().is_some()));
}

/// Aperta as letras com o Shift segurado; "+" na frente seleciona.
fn walk(cx: &mut VisualTestContext, keys: &str) {
    let select = if cfg!(target_os = "macos") {
        "alt-shift-"
    } else {
        "ctrl-shift-"
    };
    cx.simulate_modifiers_change(gpui::Modifiers::shift());
    for k in keys.split_whitespace() {
        match k.strip_prefix('+') {
            Some(k) => cx.simulate_keystrokes(&format!("{select}{k}")),
            None => cx.simulate_keystrokes(&format!("shift-{k}")),
        }
    }
    cx.simulate_modifiers_change(gpui::Modifiers::none());
}

#[gpui::test]
fn shift_segurado(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    std::fs::write(root.join("c.txt"), "um dois\ntres\num fim\n").unwrap();
    let (w, cx) = open(root, Start::File(root.join("c.txt")), cx);
    let text = |cx: &mut VisualTestContext| editor_text(&w, cx);

    // andar e escrever logo depois de soltar
    walk(cx, "s d d");
    assert_eq!(place(&w, cx), "c.txt:2:3");
    walk(cx, "w a a e d");
    assert_eq!(place(&w, cx), "c.txt:1:4");
    cx.simulate_input("x");
    assert_eq!(text(cx), "um xdois\ntres\num fim\n");
    // selecionar com Shift e trocar
    walk(cx, "a +e");
    cx.simulate_input("y");
    assert_eq!(text(cx), "um y\ntres\num fim\n");

    // as setas dos lados valem como Q e E, e com a tecla de selecionar selecionam a palavra
    cx.simulate_keystrokes("cmd-a left");
    walk(cx, "e");
    let word = place(&w, cx);
    walk(cx, "q");
    assert_eq!(place(&w, cx), "c.txt:1:1");
    walk(cx, "right");
    assert_eq!(place(&w, cx), word);
    walk(cx, "left");
    assert_eq!(place(&w, cx), "c.txt:1:1");
    // para cima e para baixo: começo e fim da mesma linha, sem selecionar
    walk(cx, "s down");
    assert_eq!(place(&w, cx), "c.txt:2:5");
    walk(cx, "up");
    assert_eq!(place(&w, cx), "c.txt:2:1");
    walk(cx, "w");
    walk(cx, "+right");
    cx.simulate_input("um");
    assert_eq!(text(cx), "um y\ntres\num fim\n");

    // linhas: descer, duplicar, apagar
    walk(cx, "f");
    assert_eq!(text(cx), "tres\num y\num fim\n");
    walk(cx, "r c");
    assert_eq!(text(cx), "um y\num y\ntres\num fim\n");
    walk(cx, "x");
    assert_eq!(text(cx), "um y\ntres\num fim\n");
    // letra sem função não escreve
    walk(cx, "h");
    assert_eq!(text(cx), "um y\ntres\num fim\n");

    // mudar os iguais de uma vez; o toque desfaz os cursores extras
    cx.simulate_keystrokes("cmd-a left");
    walk(cx, "v v");
    cx.simulate_input("ola");
    assert_eq!(text(cx), "ola y\ntres\nola fim\n");
    cx.simulate_keystrokes("escape");
    cx.simulate_input("!");
    assert_eq!(text(cx).matches('!').count(), 1);

    // pular: as letras, depois a marca do lugar
    let mode = |cx: &mut VisualTestContext| w.read_with(cx, |w, cx| w.edit_mode_name(cx));
    walk(cx, "g");
    assert_eq!(mode(cx), "PULAR");
    cx.simulate_input("fi");
    cx.simulate_input("a");
    assert_eq!(mode(cx), "NORMAL");
    assert!(
        place(&w, cx).starts_with("c.txt:3:"),
        "{} {}",
        place(&w, cx),
        text(cx)
    );
    cx.simulate_input("-");
    assert!(text(cx).ends_with(" -fim\n"), "{}", text(cx));
    // desistir não escreve nem mexe
    let before = text(cx);
    walk(cx, "g");
    cx.simulate_input("tr");
    cx.simulate_keystrokes("escape");
    assert_eq!((mode(cx), text(cx)), ("NORMAL", before));

    // o menu de atalhos tem a aba dele
    cx.simulate_keystrokes("escape cmd-k");
    assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some("Código"));
    cx.simulate_keystrokes("right");
    assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some("Andar"));
    cx.simulate_keystrokes("left left escape");
    assert_eq!(mode(cx), "NORMAL");
    cx.simulate_input("w");
    assert!(text(cx).ends_with(" -wfim\n"), "{}", text(cx));

    // o modo, ao lado de IDE: escrevendo, com o Shift, e depois de soltar
    assert_eq!(mode(cx), "INSERÇÃO");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "IDE");
    cx.simulate_keystrokes("left");
    assert_eq!(mode(cx), "INSERÇÃO");
    cx.simulate_modifiers_change(gpui::Modifiers::shift());
    assert_eq!(mode(cx), "ANDAR");
    // só segurar e soltar, como num símbolo, não muda o modo
    cx.simulate_modifiers_change(gpui::Modifiers::none());
    assert_eq!(mode(cx), "INSERÇÃO");
    walk(cx, "a");
    assert_eq!(mode(cx), "NORMAL");
    // símbolo e espaço com o Shift ainda apertado escrevem: "( {"
    cx.simulate_keystrokes("cmd-a right ( shift-space {");
    assert!(text(cx).contains("( {"), "{}", text(cx));
    assert_eq!(mode(cx), "INSERÇÃO");
    // maiúscula com o Caps Lock: chega sem o Shift
    let mut key = Keystroke::parse("b").unwrap();
    key.key_char = Some("B".into());
    cx.update(|window, cx| window.dispatch_keystroke(key, cx));
    assert!(text(cx).contains("( {B"), "{}", text(cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(mode(cx), "NORMAL");
    // fora do editor não aparece
    cx.simulate_keystrokes("cmd-e");
    assert_eq!(mode(cx), "");
}

#[gpui::test]
fn menu_iniciar(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::File(dir.path().join("a.txt")), cx);
    let before = latty_base::config::get().cantos;
    // na segunda aba: tema, transparência, desfoque e cantos
    cx.simulate_keystrokes("cmd-, tab");
    // troca de tema e volta para o padrão
    cx.simulate_keystrokes("right");
    assert_eq!(latty_base::config::get().tema, "tokyo");
    cx.simulate_keystrokes("right right");
    assert_eq!(latty_base::config::get().tema, "latte");
    cx.simulate_keystrokes("left left left");
    assert_eq!(latty_base::config::get().tema, "mocha");
    // desfoque: de 10 em 10 no Mac, e para nas pontas
    #[cfg(target_os = "macos")]
    {
        let blur = || latty_base::config::get().desfoque;
        cx.simulate_keystrokes("down down right");
        assert_eq!(blur(), 60.0);
        cx.simulate_keystrokes("left left left left left left left");
        assert_eq!(blur(), 0.0);
        cx.simulate_keystrokes("right right right right right up up");
        assert_eq!(blur(), 50.0);
    }
    cx.simulate_keystrokes("down down down right");
    assert_eq!(latty_base::config::get().cantos, before + 2.0);
    cx.simulate_keystrokes("left");
    assert_eq!(latty_base::config::get().cantos, before);

    // o Tab dá a volta nas três abas; com o Shift, ao contrário
    cx.simulate_keystrokes("escape cmd-, tab tab tab tab shift-tab right right");
    assert_eq!(latty_base::config::get().tema, "tokyo");
    cx.simulate_keystrokes("left");
    assert_eq!(latty_base::config::get().tema, "mocha");

    // Gemini (aqui, o `cat` no lugar dele): abre, volta para ele e não abre outro.
    let original = (*latty_base::config::get()).clone();
    let mut fake = original.clone();
    fake.gemini = "cat".into();
    fake.gpt = "cat".into();
    latty_base::config::set(fake);
    cx.simulate_keystrokes("escape cmd-shift-g");
    cx.run_until_parked();
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GEMINI");
    cx.simulate_keystrokes("cmd-k");
    assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some("Gemini"));
    cx.simulate_keystrokes("escape cmd-left");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "IDE");
    cx.simulate_keystrokes("cmd-, m");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GEMINI");
    assert_eq!(summary(&w, cx).matches("cat").count(), 1);
    // fechado, o atalho abre outro
    cx.simulate_keystrokes("cmd-w cmd-shift-g");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GEMINI");
    // o GPT é outro tile, ao lado do Gemini, com o mesmo esquema
    cx.simulate_keystrokes("cmd-shift-o");
    cx.run_until_parked();
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GPT");
    cx.simulate_keystrokes("cmd-k");
    assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some("GPT"));
    cx.simulate_keystrokes("escape cmd-shift-g");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GEMINI");
    cx.simulate_keystrokes("cmd-, o");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "GPT");
    assert_eq!(summary(&w, cx).matches("cat").count(), 2);
    cx.simulate_keystrokes("cmd-w cmd-shift-g cmd-w cmd-,");
    latty_base::config::set(original);

    // "e" leva ao explorador mesmo se ele já estiver em uso, sem fechá-lo
    cx.simulate_keystrokes("e");
    assert!(summary(&w, cx).starts_with('['));
    cx.simulate_keystrokes("cmd-, e");
    assert!(summary(&w, cx).starts_with('['));

    // a barra de baixo diz onde o teclado está
    let mut mode = |keys: &str| {
        cx.simulate_keystrokes(keys);
        w.read_with(cx, |w, _| w.mode_name())
    };
    assert_eq!(mode("cmd-right"), "IDE");
    assert_eq!(mode("cmd-g"), "GIT");
    assert_eq!(mode("cmd-g"), "IDE");
    assert_eq!(mode("cmd-e"), "EXPLORADOR");
    assert_eq!(mode("cmd-p"), "BUSCA");
    assert_eq!(mode("cmd-,"), "MENU");

    // Esc devolve o teclado ao arquivo
    cx.simulate_keystrokes("escape cmd-right cmd-, escape");
    cx.simulate_input("x");
    assert!(summary(&w, cx).ends_with("[a.txt \u{25cf}]"));
}

/// Os auxílios do zsh do usuário precisam funcionar dentro do latty.
/// Só digita e aperta Tab, nunca Enter, para não sujar o histórico.
#[gpui::test]
fn auxilios_do_zsh(cx: &mut TestAppContext) {
    if !Path::new("/opt/homebrew/share/fzf-tab/fzf-tab.zsh").exists() {
        eprintln!("pulado: fzf-tab não instalado");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for f in ["banana-um.txt", "banana-dois.txt", "banana-tres.txt"] {
        std::fs::write(dir.path().join(f), "").unwrap();
    }
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    let t = w.read_with(cx, |w, _| w.focused_terminal().unwrap());
    // o menu iniciar abre por cima, e o Esc devolve o teclado ao terminal
    cx.simulate_keystrokes("escape");
    wait(&t, cx, "o prompt do starship", |s| s.contains('❯'));
    cx.simulate_input("ls banana-");
    wait(&t, cx, "o texto digitado", |s| s.contains("ls banana-"));
    cx.simulate_keystrokes("tab");
    wait(&t, cx, "o menu do Tab", |s| {
        ["um", "dois", "tres"]
            .iter()
            .all(|n| s.contains(&format!("banana-{n}.txt")))
    });
    // Esc fecha o menu e devolve a linha como estava
    cx.simulate_keystrokes("escape");
    wait(&t, cx, "o menu fechar", |s| {
        !s.contains("banana-um.txt") && s.contains("ls banana-")
    });
    // o menu do terminal só escreve o comando; o Enter fica com a pessoa
    cx.simulate_keystrokes("ctrl-u cmd-j");
    cx.simulate_input("mkdir");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("nova");
    wait(&t, cx, "o comando escrito", |s| s.contains("❯ mkdir nova"));
    assert!(!dir.path().join("nova").exists());
}

/// O menu de atalhos cabe em qualquer janela, em todas as abas, e rola até a última linha.
#[gpui::test]
fn atalhos_cabem(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    cx.simulate_keystrokes("escape cmd-k");
    for (width, height) in [
        (480.0, 320.0),
        (900.0, 500.0),
        (1280.0, 720.0),
        (1600.0, 1400.0),
    ] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        for _ in 0..16 {
            let menu = cx.debug_bounds("atalhos").unwrap();
            let rows = cx.debug_bounds("atalhos-linhas").unwrap();
            assert!(
                menu.top() >= px(0.0) && menu.bottom() <= px(height),
                "{menu:?}"
            );
            assert!(
                menu.left() >= px(0.0) && menu.right() <= px(width),
                "{menu:?}"
            );
            assert!(rows.bottom() < menu.bottom(), "{rows:?} {menu:?}");
            assert!(rows.size.height >= px(54.0), "{rows:?}");
            let rolled = |cx: &mut VisualTestContext| {
                cx.run_until_parked();
                w.read_with(cx, |w, cx| w.help_rolled(cx)).unwrap()
            };
            let (at, most) = rolled(cx);
            assert_eq!(at, 0.0);
            for _ in 0..80 {
                cx.simulate_keystrokes("down");
            }
            assert_eq!(rolled(cx).0, most);
            cx.simulate_keystrokes("up");
            assert_eq!(rolled(cx).0, (most - 27.0).max(0.0));
            cx.simulate_keystrokes("right");
            cx.run_until_parked();
        }
    }
    // na menor janela, a aba maior não cabe inteira: tem de rolar
    cx.simulate_resize(size(px(480.0), px(320.0)));
    cx.simulate_keystrokes("escape cmd-k");
    cx.run_until_parked();
    assert!(w.read_with(cx, |w, cx| w.help_rolled(cx)).unwrap().1 > 0.0);
}

/// O menu iniciar cabe em qualquer janela, e a linha escolhida está sempre à vista.
#[gpui::test]
fn menu_iniciar_cabe(cx: &mut TestAppContext) {
    let dir = project();
    let (_w, cx) = open(dir.path(), Start::File(dir.path().join("a.txt")), cx);
    for (width, height) in [(1440.0, 900.0), (1000.0, 500.0), (700.0, 400.0)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.simulate_keystrokes("cmd-,");
        for i in 0..24 {
            cx.simulate_keystrokes(if i % 8 == 7 { "tab" } else { "down" });
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let menu = cx.debug_bounds("menu").unwrap();
            let line = cx.debug_bounds("menu-linha").unwrap();
            assert!(menu.top() >= px(0.0) && menu.bottom() <= px(height));
            assert!(menu.left() >= px(0.0) && menu.right() <= px(width));
            assert!(
                line.top() >= menu.top() && line.bottom() <= menu.bottom(),
                "linha escondida em {width}x{height}: {line:?} fora de {menu:?}"
            );
        }
        cx.simulate_keystrokes("escape");
    }
}

/// O fundo da janela precisa deixar passar o que está atrás dela.
#[cfg(target_os = "macos")]
#[test]
fn janela_transparente() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let dir = tempfile::tempdir().unwrap();
    let window = cx
        .open_window(size(px(800.0), px(600.0)), |window, cx| {
            let root = dir.path().into();
            let w = cx.new(|cx| new_workspace(root, Start::Terminal, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        // o menu iniciar escurece o que está atrás dele
        window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })
    .unwrap();
    let image = cx.capture_screenshot(window.into()).unwrap();
    // nos testes, atrás da janela é tudo preto: se ele passa, o fundo escurece
    let red = image.get_pixel(2, image.height() / 2).0[0];
    let solid = (latty_base::theme::palette().base >> 16) as u8;
    assert!(red < solid, "o fundo está sólido: {red} de {solid}");
}

/// O menu iniciar como aparece ao abrir, com uma sessão para continuar.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_menu() {
    use crate::session::{Column, Saved, Session, SessionFile};
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sessao.json");
    let tiles = vec![Saved::Explorer, Saved::Notes];
    let column = Column {
        tiles,
        width: 0.3,
        sized: false,
    };
    let session = Session {
        root: "/".into(),
        columns: vec![column],
        focus: (0, 0),
    };
    session.write(&file).unwrap();
    cx.update(|cx| cx.set_global(SessionFile(file)));
    for (name, width, height, keys) in [
        ("35-menu-continuar", 1440.0, 900.0, ""),
        ("35-menu-baixo", 1000.0, 450.0, ""),
        ("35-menu-estreito", 700.0, 600.0, ""),
        ("36-atalhos", 1440.0, 900.0, "cmd-k"),
        ("36-atalhos-baixo", 1000.0, 450.0, "cmd-k"),
        ("36-atalhos-estreito", 480.0, 320.0, "cmd-k"),
    ] {
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let root = dir.path().into();
                let w = cx.new(|cx| new_workspace(root, Start::Terminal, window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
        std::fs::create_dir_all(&out).unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
}

/// Um notebook de verdade em fotos: `NOTEBOOK=arquivo cargo test foto_notebook -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; precisa de um notebook com pandas e matplotlib"]
fn foto_notebook() {
    let Some(file) = std::env::var_os("NOTEBOOK").map(std::path::PathBuf::from) else {
        return;
    };
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(1440.0), px(900.0)), |window, cx| {
            let root = file.parent().unwrap().into();
            let w = cx.new(|cx| new_workspace(root, Start::File(file), window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    let shots = [
        ("30-notebook", "", 20),
        ("31-notebook-rodando", "f5", 320),
        ("32-notebook-fim", "end", 20),
        ("33-notebook-escrevendo", "home down enter", 20),
        ("34-notebook-atalhos", "escape cmd-k", 20),
    ];
    for (name, keys, waits) in shots {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key.to_string().leak()).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        let start = Instant::now();
        for _ in 0..waits {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
            std::thread::sleep(Duration::from_millis(25));
        }
        let each = start.elapsed() / waits;
        eprintln!("{name}: {each:?} por quadro, com 25 ms de espera");
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
}

/// Gera fotos do latty em target/fotos, para conferir o visual sem abrir nada:
/// `cargo test foto -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = repo.join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(1440.0), px(900.0)), |window, cx| {
            let start = Start::File(repo.join("src/strip.rs"));
            let w = cx.new(|cx| new_workspace(repo.into(), start, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    let mut shot = |name: &str, keys: &str| {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key.to_string().leak()).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        // dá tempo para o shell responder e os tiles pararem de deslizar
        // (só as primeiras fotos esperam o shell; as outras, só a animação)
        let shell = name.starts_with(['1', '2', '3', '4']) && name.as_bytes()[1] == b'-'
            || name == "15-gemini"
            || name == "16-gpt";
        for _ in 0..if shell { 60 } else { 16 } {
            // o relógio dos testes só anda quando mandam
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
        }
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    };
    shot("1-editor", "");
    shot("2-terminal", "cmd-enter");
    shot("3-tab", "l s space tab");
    shot("4-menu-fechado", "escape");
    shot("4-erro", "ctrl-u c o m a n d o e r r a d o space \" o i \"");
    shot("5-ajuda", "cmd-shift-enter cmd-k");
    shot("6-git", "escape cmd-g");
    shot("6-git-branches", "2");
    shot("6-git-historico", "3");
    shot("6-git-menu", "cmd-j");
    shot("7-explorador", "escape cmd-e");
    shot("8-novo", "a");
    shot("9-busca", "escape cmd-p");
    shot("9-busca-texto", "w r k");
    shot("9-texto", "escape cmd-t t e r m i n a l");
    shot("10-paleta", "escape cmd-shift-p");
    shot("11-menu", "escape cmd-,");
    shot("11-menu-aparencia", "tab");
    shot(
        "12-cantos",
        "down down down right right right right right right",
    );
    shot("13-fontes", "down enter");
    shot("14-fonte-outra", "down down");
    // o Gemini de verdade; sem conta ligada, mostra a tela de entrada
    shot("15-gemini", "escape escape cmd-shift-g");
    shot("16-gpt", "cmd-shift-o");
}

/// Os temas novos em fotos, para conferir o visual de cada um:
/// `cargo test -p latty foto_temas -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_temas() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = repo.join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(1440.0), px(900.0)), |window, cx| {
            let start = Start::File(repo.join("src/strip.rs"));
            let w = cx.new(|cx| new_workspace(repo.into(), start, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    let send = |cx: &mut gpui::HeadlessAppContext, keys: &str| {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key.to_string().leak()).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        for _ in 0..16 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    send(&mut cx, "cmd-g cmd-,");
    let before = (*latty_base::config::get()).clone();
    for theme in latty_base::theme::THEMES {
        let mut c = before.clone();
        c.tema = theme.id.into();
        latty_base::config::set(c);
        cx.update(latty_base::theme::init);
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("tema-{}.png", theme.id)))
            .unwrap();
    }
    latty_base::config::set(before);
    cx.update(latty_base::theme::init);
}

/// As pastas versionadas no explorador, em cada tema:
/// `cargo test -p latty foto_repos -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_repos() {
    let dir = tempfile::tempdir().unwrap();
    for d in [
        "fotos",
        "fechado/.git",
        "latty/.git",
        "latty/docs/imagens",
        "latty/src",
        "rascunhos",
        "site/.git",
    ] {
        std::fs::create_dir_all(dir.path().join(d)).unwrap();
    }
    for f in [
        "docs/ARQUITETURA.md",
        "docs/ROTEIRO.md",
        "docs/imagens/a.png",
        "src/main.rs",
        "src/menu.rs",
        "Cargo.toml",
        "README.md",
    ] {
        std::fs::write(dir.path().join("latty").join(f), "").unwrap();
    }
    // pastas antes dela, para ver que a lista rola até o projeto
    for i in 0..20 {
        std::fs::create_dir(dir.path().join(format!("antes-{i:02}"))).unwrap();
    }
    std::fs::write(dir.path().join("notas.txt"), "").unwrap();
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    cx.update(|cx| cx.set_global(Home(dir.path().to_path_buf())));
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(460.0), px(520.0)), |window, cx| {
            let root = dir.path().join("latty");
            let w = cx.new(|cx| new_workspace(root, Start::Folder, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    // abre a docs, para ver também uma subpasta aberta
    for key in [
        "down", "enter", "down", "enter", "down", "down", "down", "down", "enter",
    ] {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
        .unwrap();
        cx.run_until_parked();
    }
    let before = (*latty_base::config::get()).clone();
    for theme in latty_base::theme::THEMES {
        let mut c = before.clone();
        c.tema = theme.id.into();
        latty_base::config::set(c);
        cx.update(latty_base::theme::init);
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("repos-{}.png", theme.id)))
            .unwrap();
    }
    latty_base::config::set(before);
    cx.update(latty_base::theme::init);
}

/// Fotos do editor com o ty ligado.
#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn foto_codigo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let text = "class Conta:\n    \"\"\"Uma conta no banco.\"\"\"\n\n    def __init__(self, dono: str):\n        self.dono = dono\n        self.saldo = 0.0\n\n    def depositar(self, valor: float) -> float:\n        \"\"\"Soma o valor ao saldo.\"\"\"\n        self.saldo += valor\n        return self.saldo\n\n\nconta = Conta(\"Ana\")\nprint(conta.depositar(\"dez\"))\n";
    std::fs::write(root.join("conta.py"), text).unwrap();
    let system = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(system, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    cx.update(lacode::lsp::enable);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(1440.0), px(900.0)), |window, cx| {
            let start = Start::File(root.join("conta.py"));
            let w = cx.new(|cx| new_workspace(root.clone(), start, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    let mut shot = |name: &str, keys: &str| {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key.to_string().leak()).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        for _ in 0..50 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
        }
        // duas vezes: as janelinhas se posicionam pelo desenho anterior
        for _ in 0..2 {
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    };
    shot("20-abriu", "");
    shot("21-erro", "f8");
    shot("22-explica", "left left left left f1");
    shot("23-renomear", "escape f2");
    shot("24-sugestoes", "escape cmd-a right c o n t a .");
    shot("25-assinatura", "d e p enter");
    shot("27-andar", "escape shift-a");
    shot("28-pular", "shift-g");
    shot("29-letras", "s a");
    shot("30-atalhos", "cmd-k");
    shot("31-menu-andar", "right");
    shot("32-geral", "right");
    shot("26-rodar", "escape cmd-z cmd-z cmd-z cmd-z f5");
}

/// A tela de início e o que cada linha abre. As outras partes abrem direto.
#[gpui::test]
fn tela_de_inicio(cx: &mut TestAppContext) {
    use crate::session::Saved;
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let mode = |w: &Entity<Workspace>, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        w.read_with(cx, |w, _| w.mode_name())
    };
    let tiles = |w: &Entity<Workspace>, cx: &mut VisualTestContext| {
        let now = w.read_with(cx, |w, cx| w.session_now(cx));
        now.columns
            .into_iter()
            .flat_map(|c| c.tiles)
            .collect::<Vec<_>>()
    };
    let fresh = [Saved::Explorer, Saved::Terminal(root.clone())];
    // a primeira linha já vem escolhida; a letra e o Esc fazem o mesmo
    for key in ["enter", "t", "escape"] {
        let (w, cx) = open(dir.path(), Start::Terminal, cx);
        assert_eq!(mode(&w, cx), "INÍCIO");
        cx.simulate_keystrokes(key);
        assert_eq!(mode(&w, cx), "TERMINAL", "{key}");
        assert_eq!(tiles(&w, cx), fresh, "{key}");
    }
    {
        // a vírgula abre as preferências, já na aparência
        let (w, cx) = open(dir.path(), Start::Terminal, cx);
        cx.simulate_keystrokes(",");
        assert_eq!(mode(&w, cx), "MENU");
        assert_eq!(w.read_with(cx, |w, cx| w.menu_tab(cx)), Some(1));
        cx.simulate_keystrokes("escape");
        assert_eq!(mode(&w, cx), "TERMINAL");
    }
    {
        // sem sessão guardada, continuar está apagado: a letra não faz nada, e a seta o pula
        let (w, cx) = open(dir.path(), Start::Terminal, cx);
        cx.simulate_keystrokes("r");
        assert_eq!(mode(&w, cx), "INÍCIO");
        cx.simulate_keystrokes("down enter");
        assert_eq!(mode(&w, cx), "EXPLORADOR");
        assert_eq!(tiles(&w, cx), [Saved::Explorer], "lacode é só o explorador");
    }
    {
        // sem a tela de início, abre direto no mesmo lugar
        let before = (*latty_base::config::get()).clone();
        let mut c = before.clone();
        c.menu_ao_abrir = false;
        latty_base::config::set(c);
        let (w, cx) = open(dir.path(), Start::Terminal, cx);
        latty_base::config::set(before);
        assert_eq!(mode(&w, cx), "TERMINAL");
        assert_eq!(tiles(&w, cx), fresh);
    }
}

/// Um terminal na pasta escolhida no explorador: `t`, `Cmd+Enter` e o ícone da linha.
#[gpui::test]
fn terminal_pelo_explorador(cx: &mut TestAppContext) {
    use crate::session::Saved;
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let sub = root.join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("c.txt"), "").unwrap();
    // a lista: sub, a.txt, b.rs
    let (w, cx) = open(&root, Start::Folder, cx);
    let opened = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let now = w.read_with(cx, |w, cx| (w.mode_name(), w.session_now(cx)));
        assert_eq!(now.0, "TERMINAL");
        let (column, tile) = now.1.focus;
        now.1.columns[column].tiles[tile].clone()
    };
    for keys in ["home t", "home cmd-enter", "home cmd-shift-enter"] {
        cx.simulate_keystrokes(keys);
        assert_eq!(opened(cx), Saved::Terminal(sub.clone()), "{keys}");
        cx.simulate_keystrokes("cmd-e");
    }
    // num arquivo, a pasta onde ele está
    cx.simulate_keystrokes("home enter down t");
    assert_eq!(opened(cx), Saved::Terminal(sub.clone()));
    cx.simulate_keystrokes("cmd-e end cmd-enter");
    assert_eq!(opened(cx), Saved::Terminal(root.clone()));
    // o ícone vale para a linha em que está, e não para a escolhida, e não fecha a pasta
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let icon = cx.debug_bounds("terminal-aqui-0").unwrap();
    // ele só aparece com o mouse na linha
    cx.simulate_mouse_move(icon.center(), None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_click(icon.center(), Modifiers::default());
    assert_eq!(opened(cx), Saved::Terminal(sub.clone()));
    cx.simulate_keystrokes("cmd-e down t");
    assert_eq!(opened(cx), Saved::Terminal(sub), "a pasta continua aberta");
}

/// As notas, só pelo teclado: escrever, tarefas, lista, busca e o que fica no disco.
#[gpui::test]
fn notas(cx: &mut TestAppContext) {
    let dir = project();
    let folder = dir.path().canonicalize().unwrap().join(".notas");
    let (w, cx) = open(dir.path(), Start::File(dir.path().join("a.txt")), cx);
    let files = || {
        let all = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let mut all: Vec<_> = all
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    };
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    let text = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let n = w.read_with(cx, |w, _| w.notes_view().unwrap());
        n.read_with(cx, |n, cx| n.text(cx))
    };
    let mode = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        w.read_with(cx, |w, cx| {
            (w.mode_name().to_string(), w.edit_mode_name(cx))
        })
    };
    let pause = |cx: &mut VisualTestContext, ms: u64| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };

    cx.simulate_keystrokes("cmd-n");
    assert_eq!(mode(cx), ("NOTAS".into(), "LISTA"));
    cx.simulate_keystrokes("n");
    assert_eq!(mode(cx), ("NOTAS".into(), "ESCREVENDO"));
    assert!(files().is_empty(), "nota vazia não vira arquivo");

    // escreve, com maiúscula e letras que na lista são comandos; salva sozinho
    cx.simulate_input("Plano d/n");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("fazer login");
    cx.simulate_keystrokes("cmd-d enter");
    cx.simulate_input("testar");
    assert_eq!(text(cx), "Plano d/n\n- [ ] fazer login\n- [ ] testar");
    pause(cx, 600);
    assert_eq!(read("Plano d-n.md"), text(cx));
    cx.simulate_keystrokes("cmd-d");
    assert!(text(cx).ends_with("- [x] testar"));
    // Enter num item vazio acaba a lista, e Shift+Enter não roda código
    cx.simulate_keystrokes("enter enter shift-enter");
    assert!(text(cx).ends_with("- [x] testar\n\n"), "{:?}", text(cx));
    cx.simulate_keystrokes("cmd-z");
    assert!(text(cx).ends_with("- [x] testar\n"), "{:?}", text(cx));

    // esconder salva na hora; voltar continua na mesma nota, escrevendo
    cx.simulate_keystrokes("cmd-n");
    assert!(read("Plano d-n.md").contains("- [x] testar"));
    assert_eq!(mode(cx).0, "IDE");
    cx.simulate_keystrokes("cmd-n");
    assert_eq!(mode(cx).1, "ESCREVENDO");

    // outra nota, direto de outro tile; o título muda, e o arquivo vai junto
    cx.simulate_keystrokes("cmd-left cmd-shift-n");
    cx.simulate_input("Com");
    pause(cx, 600);
    assert_eq!(files(), ["Com.md", "Plano d-n.md"]);
    cx.simulate_input("pras: pão");
    cx.simulate_keystrokes("escape");
    assert_eq!(files(), ["Compras- pão.md", "Plano d-n.md"]);
    assert_eq!(mode(cx).1, "LISTA");

    // a lista: setas, busca sem acento e Enter
    cx.simulate_keystrokes("down");
    assert!(text(cx).starts_with("Plano"));
    cx.simulate_keystrokes("/");
    cx.simulate_input("PAO");
    assert!(text(cx).starts_with("Compras"));
    cx.simulate_input(" nada disso");
    cx.simulate_keystrokes("enter");
    assert_eq!(mode(cx).1, "LISTA", "sem resultado, não começa uma nota");
    cx.simulate_keystrokes("escape / ");
    cx.simulate_input("login");
    cx.simulate_keystrokes("enter");
    assert_eq!(mode(cx).1, "ESCREVENDO");
    assert!(text(cx).starts_with("Plano"));

    // o Claude mexeu na nota: aparece sozinho, e sem perder o que estava sendo escrito
    cx.update(|w, _| w.activate_window());
    std::fs::write(folder.join("Plano d-n.md"), "Plano\ndo claude").unwrap();
    pause(cx, 1100);
    assert_eq!(text(cx), "Plano\ndo claude");
    cx.simulate_input("meu ");
    std::fs::write(folder.join("Plano d-n.md"), "Plano\nde novo").unwrap();
    pause(cx, 1100);
    assert_eq!(read("Plano d-n.md"), "Plano\nde novo");
    assert!(
        files()
            .iter()
            .any(|f| f != "Plano d-n.md" && read(f) == text(cx))
    );
    assert!(text(cx).contains("meu "));

    // apagada por fora: o teclado volta para a lista
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");
    let n = w.read_with(cx, |w, _| w.notes_view().unwrap());
    let open = n.read_with(cx, |n, _| n.path().to_path_buf());
    std::fs::remove_file(open).unwrap();
    pause(cx, 1100);
    assert_eq!(mode(cx).1, "LISTA");

    // apagar pergunta, e cancelar não apaga
    let before = files();
    cx.simulate_keystrokes("d");
    cx.simulate_prompt_answer("Cancelar");
    cx.run_until_parked();
    assert_eq!(files(), before);

    // nota nova abandonada vazia some, e sair salva
    cx.simulate_keystrokes("n escape n");
    assert_eq!(files(), before);
    cx.simulate_input("antes de sair");
    let close = w.update_in(cx, |w, window, cx| w.should_close(window, cx));
    assert!(close && files().contains(&"antes de sair.md".to_string()));
}

/// Sem conseguir salvar, a nota não fecha nem some.
#[gpui::test]
fn nota_que_nao_salva(cx: &mut TestAppContext) {
    let dir = project();
    // um arquivo no lugar da pasta
    let folder = dir.path().canonicalize().unwrap().join(".notas");
    let (w, cx) = open(dir.path(), Start::Folder, cx);
    cx.simulate_keystrokes("cmd-shift-n");
    std::fs::write(&folder, "").unwrap();
    cx.simulate_input("importante");
    cx.simulate_keystrokes("cmd-w");
    assert!(summary(&w, cx).contains("[importante]"));
    let close = w.update_in(cx, |w, window, cx| w.should_close(window, cx));
    assert!(!close, "pergunta antes de sair");
    cx.simulate_prompt_answer("Cancelar");
    // voltou a dar: salva sozinho, sem a pessoa fazer nada
    std::fs::remove_file(&folder).unwrap();
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert!(folder.join("importante.md").is_file());
}

/// O comando `lanotes`, o menu iniciar e a sessão guardada.
#[gpui::test]
fn notas_por_outros_caminhos(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    let mode = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        w.read_with(cx, |w, _| w.mode_name().to_string())
    };
    cx.simulate_keystrokes("n");
    assert_eq!(mode(cx), "NOTAS");
    cx.simulate_keystrokes("cmd-n");
    assert_eq!(mode(cx), "TERMINAL");
    cx.simulate_keystrokes("cmd-, n");
    assert_eq!(mode(cx), "NOTAS");
    let saved = w.read_with(cx, |w, cx| w.session_now(cx));
    let tiles: Vec<_> = saved.columns.iter().flat_map(|c| &c.tiles).collect();
    assert!(tiles.contains(&&crate::session::Saved::Notes));
    cx.simulate_keystrokes("cmd-k");
    assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some("Notas"));
    cx.simulate_keystrokes("escape cmd-n");

    let socket = dir.path().join("s");
    let asked = crate::remote::listen(&socket).unwrap();
    w.update_in(cx, |w, window, cx| w.listen(asked, window, cx));
    let ask = std::thread::spawn(move || crate::remote::ask_notes(&socket));
    until(cx, "as notas abrirem", |cx| mode(cx) == "NOTAS");
    assert!(ask.join().unwrap().unwrap());
}

/// O tutorial inteiro, fazendo o que ele pede.
#[gpui::test]
fn tutorial(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    let at = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        w.read_with(cx, |w, _| w.lesson())
    };
    assert_eq!(at(cx, "u"), Some(0));
    // outra coisa não conta
    assert_eq!(at(cx, "cmd-left"), Some(0));
    assert_eq!(at(cx, "cmd-enter"), Some(1));
    // não há nada à direita: nada mudou, então não avança
    assert_eq!(at(cx, "cmd-right"), Some(1));
    assert_eq!(at(cx, "cmd-left"), Some(2));
    assert_eq!(at(cx, "cmd-shift-right"), Some(3));
    assert_eq!(at(cx, "cmd-shift-enter"), Some(4));
    assert_eq!(at(cx, "cmd-="), Some(5));
    assert_eq!(at(cx, "cmd-f"), Some(5));
    assert_eq!(at(cx, "cmd-f"), Some(6));
    assert_eq!(at(cx, "cmd-w"), Some(7));
    assert_eq!(at(cx, "cmd-e"), Some(8));
    assert_eq!(at(cx, "cmd-p"), Some(8));
    assert_eq!(at(cx, "escape"), Some(9));
    assert_eq!(at(cx, "cmd-g"), Some(10));
    assert_eq!(at(cx, "cmd-k"), Some(10));
    assert_eq!(at(cx, "escape"), Some(11));
    assert_eq!(at(cx, "cmd-l"), None);

    // de novo, pelo menu iniciar: pular e sair
    assert_eq!(at(cx, "cmd-, u"), Some(0));
    assert_eq!(at(cx, "cmd-l"), Some(1));
    // o cartão cabe na menor janela, acima da barra de baixo
    cx.simulate_resize(size(px(480.0), px(320.0)));
    cx.run_until_parked();
    let card = cx.debug_bounds("tutorial").unwrap();
    assert!(card.top() > px(0.0) && card.bottom() <= px(320.0 - 36.0));
    assert!(card.left() >= px(0.0) && card.right() <= px(480.0));
    assert_eq!(at(cx, "cmd-shift-l"), None);
}

/// O guia abre para ler, com a pasta do latty no explorador ao lado.
#[gpui::test]
fn por_dentro_do_latty(cx: &mut TestAppContext) {
    let dir = project();
    let (w, cx) = open(dir.path(), Start::Terminal, cx);
    cx.simulate_keystrokes("d");
    cx.run_until_parked();
    let names = summary(&w, cx);
    assert!(names.contains("[POR_DENTRO.md]"), "{names}");
    // para ler, e não para escrever
    cx.simulate_keystrokes("cmd-k");
    assert_eq!(w.read_with(cx, |w, cx| w.help_page(cx)), Some("Leitura"));
}

/// Os arquivos que o guia cita existem, e os links internos levam a um título.
#[test]
fn guia_sem_link_quebrado() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    let text = std::fs::read_to_string(docs.join("POR_DENTRO.md")).unwrap();
    let links: Vec<_> = text
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .collect();
    assert!(links.len() > 20);
    for link in links {
        match link.strip_prefix('#') {
            Some(title) => assert!(lacode::reading::title(&text, title).is_some(), "{link}"),
            None => assert!(docs.join(link).is_file(), "{link}"),
        }
    }
}

/// O guia fala de todos os arquivos de código, menos os que só têm testes e os do overkill, que é
/// de uso próprio e não aparece para quem abre o latty.
#[test]
fn guia_completo() {
    fn files(dir: &Path, found: &mut Vec<PathBuf>) {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                files(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(root.join("docs/POR_DENTRO.md")).unwrap();
    assert!(!text.to_lowercase().contains("overkill"));
    let own = |name: &str| {
        name.starts_with("overkill") || ["board.rs", "copies.rs", "helpers.rs"].contains(&name)
    };
    for part in [
        "../src",
        "../base/src",
        "../lacode/src",
        "../lagit/src",
        "../lanotes/src",
        "../lapdf/src",
        "../ladata/src",
    ] {
        let dir = root.join("docs").join(part);
        let mut found = Vec::new();
        files(&dir, &mut found);
        assert!(!found.is_empty(), "{part}");
        for file in found {
            let name = file.strip_prefix(&dir).unwrap().display().to_string();
            let link = format!("]({part}/{name})");
            assert!(
                name.ends_with("tests.rs") || own(&name) || text.contains(&link),
                "falta no guia: {part}/{name}"
            );
        }
    }
}

/// A tela de início cabe na menor janela, com a linha escolhida à vista.
#[gpui::test]
fn tela_de_inicio_cabe(cx: &mut TestAppContext) {
    let dir = project();
    let (_w, cx) = open(dir.path(), Start::Terminal, cx);
    for (width, height) in [(1440.0, 900.0), (480.0, 320.0)] {
        cx.simulate_resize(size(px(width), px(height)));
        for _ in 0..10 {
            cx.simulate_keystrokes("down");
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let line = cx.debug_bounds("inicio-linha").unwrap();
            assert!(line.top() >= px(0.0) && line.bottom() <= px(height));
            assert!(line.left() >= px(0.0) && line.right() <= px(width));
        }
    }
}

/// Os z ao lado do nome sobem na tela de início, só com a janela em uso, e o relógio
/// para quando não há nenhum à vista.
#[gpui::test]
fn os_z_da_tela_de_inicio(cx: &mut TestAppContext) {
    let dir = project();
    repository(dir.path());
    let moves = |cx: &mut VisualTestContext| {
        let mut wait = || {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            cx.update(|_, cx| latty_base::welcome::sleep_phase(cx))
        };
        wait();
        wait() != wait()
    };
    {
        let (_w, cx) = open(dir.path(), Start::Terminal, cx);
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert!(moves(cx), "parados");
        // uma tecla acorda o latty, e ele volta a dormir sozinho
        let mood = |cx: &mut VisualTestContext| cx.update(|_, cx| latty_base::welcome::mood(cx).0);
        assert_eq!(mood(cx), Mood::Asleep);
        cx.simulate_keystrokes("down");
        assert_eq!(mood(cx), Mood::Startled);
        for _ in 0..100 {
            cx.executor().advance_clock(Duration::from_millis(34));
            cx.run_until_parked();
        }
        assert_eq!(mood(cx), Mood::Asleep);
        // passear pela lista não o irrita; insistir, sim, e depois ele dorme
        cx.simulate_keystrokes(&["down"; 12].join(" "));
        assert_ne!(mood(cx), Mood::Angry);
        cx.simulate_keystrokes("down");
        assert_eq!(mood(cx), Mood::Angry);
        for _ in 0..100 {
            cx.executor().advance_clock(Duration::from_millis(34));
            cx.run_until_parked();
        }
        assert_eq!(mood(cx), Mood::Asleep);
        cx.deactivate_window();
        assert!(!moves(cx), "andam sem a janela em uso");
    }
    let (_w, cx) = open(dir.path(), Start::Terminal, cx);
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes("escape");
    assert!(!moves(cx), "andam sem tela de início");
}

/// O filme do README, quadro a quadro, num projeto de mentira: `cargo test -p latty filme -- --ignored`.
/// Deixa os quadros em `target/filme`, e o `assets/logo/filme.sh` os junta.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera o filme do README"]
fn filme() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/filme");
    std::fs::remove_dir_all(&out).ok();
    std::fs::create_dir_all(&out).unwrap();
    // uma pasta de nome curto, que aparece na barra de baixo
    let dir = tempfile::Builder::new()
        .prefix("latty-filme")
        .rand_bytes(0)
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path().canonicalize().unwrap().join("pulse");
    film_project(&root);
    let mut workspace = None;
    let window = cx
        .open_window(size(px(1600.0), px(900.0)), |window, cx| {
            let w = cx.new(|cx| new_workspace(root.clone(), Start::Terminal, window, cx));
            workspace = Some(w.clone());
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    // em uso: senão o latty e os z ficam parados
    cx.update_window(window.into(), |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    const TERMINAL: &str = "terminal";
    // teclas, ou um texto digitado letra por letra, e quanto tempo olhar depois
    let scenes = [
        ("", "", 900),
        ("down", "", 700),
        ("e", "", 400),
        // explorador: abre as pastas, o Python e o Rust
        ("down enter", "", 250),
        ("down enter", "", 500),
        ("cmd-e down", "", 100),
        ("enter", "", 250),
        ("down enter", "", 600),
        // o Git ao lado, e cada tela na sua largura
        ("cmd-g", "", 500),
        ("cmd-- cmd-- cmd-- cmd-- cmd-- cmd-- cmd--", "", 250),
        ("cmd-left cmd-left cmd-left", "", 150),
        ("cmd-- cmd--", "", 150),
        ("cmd-right", "", 150),
        ("cmd-- cmd-- cmd-- cmd-- cmd--", "", 200),
        ("cmd-right", "", 150),
        ("cmd-- cmd-- cmd--", "", 400),
        // escreve em Rust e salva: o Git mostra na hora
        (
            "down down down down down down down down down down down down down down down down down down down down down end enter",
            "",
            100,
        ),
        (
            "",
            "println!(\"p99  {:>6.1} ms\", s.percentile(0.99));",
            300,
        ),
        ("cmd-s", "", 900),
        // um terminal embaixo
        (TERMINAL, "", 500),
        ("", "cargo run -q", 200),
        ("enter", "", 1500),
        ("", "python3 scripts/plot.py", 200),
        ("enter", "", 1300),
        // redimensiona, e troca de lugar
        ("cmd-= cmd-= cmd-= cmd-=", "", 400),
        ("cmd-- cmd-- cmd-- cmd--", "", 400),
        ("cmd-left", "", 200),
        ("cmd-shift-right", "", 700),
        ("cmd-shift-left", "", 500),
        // o Git em tela cheia, o commit, e de volta
        ("cmd-right cmd-right", "", 200),
        ("cmd-f", "", 700),
        ("space", "", 300),
        ("c", "", 250),
        ("", "mostra o p99", 300),
        ("enter", "", 900),
        ("cmd-f", "", 2200),
    ];
    let start = Instant::now();
    let mut last = start;
    // grava aos poucos, em poucas mãos: todos os quadros não cabem na memória
    let first = Arc::new(cx.capture_screenshot(window.into()).unwrap());
    let (send, receive) = queue(&first);
    let receive = Arc::new(std::sync::Mutex::new(receive));
    let hands: Vec<_> = (0..5)
        .map(|_| {
            let (receive, out) = (receive.clone(), out.clone());
            std::thread::spawn(move || {
                loop {
                    let next = receive.lock().unwrap().recv();
                    let Ok((at, image)) = next else { break };
                    image.save(out.join(format!("{at:06}.png"))).unwrap();
                }
            })
        })
        .collect();
    let mut before = None;
    let mut count = 0;
    let mut roll = |cx: &mut gpui::HeadlessAppContext, time: u64| {
        let end = Instant::now() + Duration::from_millis(time);
        loop {
            // o relógio dos testes acompanha o de verdade, que é o dos tiles que deslizam
            let now = Instant::now();
            cx.advance_clock(now - last);
            last = now;
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
            let image = Arc::new(cx.capture_screenshot(window.into()).unwrap());
            // o nome é o instante, em milissegundos; iguais ao anterior não contam
            if before.as_ref() != Some(&image) {
                send.send(((now - start).as_millis(), image.clone()))
                    .unwrap();
                before = Some(image);
                count += 1;
            }
            if Instant::now() >= end {
                break;
            }
            std::thread::sleep(Duration::from_millis(33).saturating_sub(now.elapsed()));
        }
    };
    for (keys, typed, time) in scenes {
        if keys == TERMINAL {
            // um shell limpo: sem o histórico, as configurações nem os caminhos de quem grava
            let var = |name: &str| std::env::var(name).unwrap();
            let (path, mine, home) = (var("PATH"), var("HOME"), dir.path().display());
            let script = format!(
                "printf '\\033]0;terminal\\007'; cd '{}'; exec env -i HOME={home} PATH='{path}' \
                 RUSTUP_HOME='{mine}/.rustup' CARGO_HOME='{mine}/.cargo' TERM=xterm-256color \
                 LANG=pt_BR.UTF-8 PS1='❯ ' BASH_SILENCE_DEPRECATION_WARNING=1 sh",
                root.display()
            );
            std::fs::write(dir.path().join("sh"), script).unwrap();
            let command = format!("sh {home}/sh");
            let w = workspace.clone().unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                w.update(cx, |w, cx| w.new_terminal(Some(&command), true, window, cx))
            })
            .unwrap();
            roll(&mut cx, time);
            continue;
        }
        let keys = keys
            .split_whitespace()
            .map(|k| Keystroke::parse(k).unwrap())
            .chain(typed.chars().map(|c| Keystroke {
                key: if c == ' ' {
                    "space".into()
                } else {
                    c.to_lowercase().collect()
                },
                key_char: Some(c.into()),
                ..Default::default()
            }));
        for key in keys {
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            roll(&mut cx, 60);
        }
        roll(&mut cx, time);
    }
    drop(send);
    for hand in hands {
        hand.join().unwrap();
    }
    std::fs::write(out.join("fim.txt"), start.elapsed().as_millis().to_string()).unwrap();
    println!("{count} quadros em {:?}", start.elapsed());
}

#[cfg(target_os = "macos")]
type Sent<T> = (u128, T);

/// Uma fila curta para levar coisas como `_like`, cujo tipo é de outra biblioteca.
#[cfg(target_os = "macos")]
fn queue<T>(
    _like: &T,
) -> (
    std::sync::mpsc::SyncSender<Sent<T>>,
    std::sync::mpsc::Receiver<Sent<T>>,
) {
    std::sync::mpsc::sync_channel(4)
}

/// O projeto do filme, de `assets/filme`, com uma história no Git.
#[cfg(target_os = "macos")]
fn film_project(root: &Path) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/filme");
    let git = |args: &[&str]| lagit::git::run(root, args).unwrap();
    std::fs::create_dir(root).unwrap();
    git(&["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "latty"),
        ("user.email", "latty@exemplo.com"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git(&["config", key, value]);
    }
    let commit = |files: &[&str], message: &str| {
        for file in files {
            let to = root.join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(from.join(file), to).unwrap();
        }
        git(&["add", "."]);
        git(&["commit", "-qm", message, "--allow-empty"]);
    };
    std::fs::write(root.join(".gitignore"), "target\nCargo.lock\n").unwrap();
    commit(&["README.md", "Cargo.toml"], "começo");
    commit(&["data/latency.csv"], "tempos de uma semana");
    git(&["switch", "-qc", "grafico"]);
    commit(&["scripts/plot.py"], "gráfico no terminal");
    git(&["switch", "-q", "main"]);
    commit(&["src/stats.rs"], "percentis");
    commit(&["src/main.rs"], "resumo com p50 e p95");
    git(&["merge", "-q", "--no-ff", "-m", "junta o gráfico", "grafico"]);
}

/// As telas de início em fotos: `cargo test -p latty foto_inicio -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_inicio() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let dir = project();
    repository(dir.path());
    std::fs::write(dir.path().join("a.txt"), "dois\n").unwrap();
    std::fs::create_dir(dir.path().join(".notas")).unwrap();
    for (name, text) in [
        ("Ideias", "Ideias\n\nUm tema só para a noite.\n"),
        ("Compras", "# Compras\n- [ ] pão\n- [x] café\n"),
        (
            "Login",
            "# Tela de login\n\n- [x] campo de email\n- [x] campo de senha\n- [ ] avisar quando a senha estiver errada, sem apagar o que a pessoa escreveu\n- [ ] testar no celular\n\nPerguntar: o **botão** fica embaixo?\n",
        ),
    ] {
        std::fs::write(dir.path().join(format!(".notas/{name}.md")), text).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    let before = (*latty_base::config::get()).clone();
    let wide = (1440.0, 900.0);
    for (name, start, (width, height), keys, theme) in [
        ("44-inicio-latty", Start::Terminal, wide, "", "mocha"),
        ("44-inicio-claro", Start::Terminal, wide, "", "papel"),
        (
            "44-inicio-bravo",
            Start::Terminal,
            wide,
            "down down down down down down down down down down down down down",
            "mocha",
        ),
        ("44-inicio-acordado", Start::Terminal, wide, "down", "mocha"),
        (
            "44-inicio-menor",
            Start::Terminal,
            (480.0, 320.0),
            "",
            "mocha",
        ),
        ("47-tutorial", Start::Terminal, wide, "u", "mocha"),
        (
            "47-tutorial-claro",
            Start::Terminal,
            wide,
            "u cmd-enter cmd-left",
            "papel",
        ),
        (
            "47-tutorial-menor",
            Start::Terminal,
            (480.0, 320.0),
            "u cmd-l cmd-l cmd-l",
            "mocha",
        ),
        (
            "47-tutorial-fim",
            Start::Terminal,
            wide,
            "u cmd-l cmd-l cmd-l cmd-l cmd-l cmd-l cmd-l cmd-l cmd-l cmd-l cmd-l",
            "mocha",
        ),
        ("71-por-dentro", Start::Terminal, wide, "d", "mocha"),
        (
            "71-por-dentro-claro",
            Start::Terminal,
            wide,
            "d space",
            "papel",
        ),
        (
            "71-por-dentro-meio",
            Start::Terminal,
            wide,
            "d space space space space",
            "mocha",
        ),
        (
            "71-por-dentro-tabela",
            Start::Terminal,
            wide,
            "d space space space space space space space",
            "mocha",
        ),
        (
            "71-por-dentro-receitas",
            Start::Terminal,
            wide,
            "d space space space space space space space space space space space space space space space space space space space space space",
            "mocha",
        ),
        ("44-terminal-novo", Start::Terminal, wide, "enter", "mocha"),
        ("45-lacode", Start::Terminal, wide, "e", "mocha"),
        ("46-lagit", Start::Terminal, wide, "g", "mocha"),
        ("50-lanotes", Start::Terminal, wide, "n", "mocha"),
        (
            "50-notas-ao-lado",
            Start::File(dir.path().join("b.rs")),
            wide,
            "cmd-n enter",
            "mocha",
        ),
        (
            "50-notas-lista",
            Start::File(dir.path().join("b.rs")),
            wide,
            "cmd-n down",
            "papel",
        ),
        (
            "50-notas-larga",
            Start::File(dir.path().join("b.rs")),
            wide,
            "cmd-n down cmd-= cmd-= cmd-= cmd-= cmd-= enter",
            "mocha",
        ),
    ] {
        let mut c = before.clone();
        c.tema = theme.into();
        latty_base::config::set(c);
        cx.update(latty_base::theme::init);
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let w = cx.new(|cx| new_workspace(dir.path().into(), start, window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            // o texto formatado só fica pronto depois, em segundo plano
            cx.run_until_parked();
        }
        for _ in 0..16 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
        }
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
    latty_base::config::set(before);
}

/// O modo leitura do Markdown: nada escreve, o disco continua valendo, e um link leva a outro texto.
#[gpui::test]
fn ler_markdown(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (a, b) = (root.join("a.md"), root.join("b.md"));
    std::fs::write(&a, "# Um\n\ntexto [outro](b.md)\n").unwrap();
    std::fs::write(&b, "# Dois\n").unwrap();
    let (w, cx) = open(&root, Start::File(a.clone()), cx);
    let see = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let text = editor_text(&w, cx);
        (text, w.read_with(cx, |w, cx| w.edit_mode_name(cx)))
    };
    let first = std::fs::read_to_string(&a).unwrap();
    assert_eq!(see(cx), (first.clone(), "NORMAL"));
    cx.simulate_keystrokes("f5");
    assert_eq!(see(cx), (first.clone(), "LENDO"));
    // nenhuma tecla muda o arquivo
    cx.simulate_keystrokes("x enter backspace down space shift-space end home tab delete");
    assert_eq!(see(cx), (first, "LENDO"));
    // mudou no disco enquanto lia
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&a, "novo\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    assert_eq!(see(cx), ("novo\n".into(), "LENDO"));
    // sair pelo Esc ou pelo F5, e escrever de novo
    cx.simulate_keystrokes("escape");
    assert_eq!(see(cx).1, "NORMAL");
    cx.simulate_keystrokes("f5 f5 x");
    assert_eq!(see(cx), ("xnovo\n".into(), "INSERÇÃO"));
    // um link leva a outro arquivo, que também abre para ler; o voltar traz de volta
    cx.simulate_keystrokes("f5");
    let editor = w.read_with(cx, |w, _| w.focused_editor()).unwrap();
    editor.update(cx, |_, cx| cx.emit(lacode::editor::Follow(b.clone())));
    assert_eq!(see(cx), ("# Dois\n".into(), "LENDO"));
    cx.simulate_keystrokes("cmd-b");
    assert_eq!(see(cx), ("xnovo\n".into(), "LENDO"));
    // código não tem o que formatar: o F5 dele continua sendo rodar
    let other = root.join("c.txt");
    std::fs::write(&other, "oi").unwrap();
    w.update_in(cx, |w, window, cx| w.open_path(&other, window, cx));
    cx.simulate_keystrokes("f5");
    assert_eq!(see(cx), ("oi".into(), "NORMAL"));
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_leitura() {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let before = (*latty_base::config::get()).clone();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    for theme in ["mocha", "papel"] {
        let mut c = before.clone();
        c.tema = theme.into();
        latty_base::config::set(c);
        cx.update(latty_base::theme::init);
        let window = cx
            .open_window(size(px(1100.0), px(750.0)), |window, cx| {
                let start = Start::File(root.join("README.md"));
                let w = cx.new(|cx| new_workspace(root.clone(), start, window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        for (name, keys) in [("topo", "f5"), ("meio", "space space"), ("fim", "end")] {
            for key in keys.split(' ') {
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                })
                .unwrap();
                cx.run_until_parked();
            }
            for _ in 0..12 {
                cx.advance_clock(Duration::from_millis(25));
                cx.run_until_parked();
                std::thread::sleep(Duration::from_millis(20));
                cx.update_window(window.into(), |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            cx.capture_screenshot(window.into())
                .unwrap()
                .save(out.join(format!("52-leitura-{name}-{theme}.png")))
                .unwrap();
        }
    }
    latty_base::config::set(before);
}

/// O PDF do começo ao fim, pelo teclado: ler, marcar, ver só as marcadas, fechar e voltar.
#[gpui::test]
fn pdf_pelo_teclado(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let kept = tempfile::tempdir().unwrap();
    cx.update(|cx| cx.set_global(lapdf::Folder(kept.path().into())));
    let path = dir.path().join("livro.pdf");
    std::fs::write(&path, lapdf::doc::sample(30)).unwrap();
    let (w, cx) = open(dir.path(), Start::File(path.clone()), cx);
    assert!(summary(&w, cx).ends_with("[livro.pdf]"));
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "PDF");
    let see = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let pdf = w.read_with(cx, |w, _| w.focused_pdf()).unwrap();
        pdf.read_with(cx, |v, _| (v.status(), v.only_marked()))
    };
    let at = |status: &str, only| (status.to_string(), only);
    assert_eq!(see(cx), at("página 1 de 30", false));

    // sem marcas, não há o que mostrar
    cx.simulate_keystrokes("v");
    assert_eq!(see(cx), at("página 1 de 30", false));

    cx.simulate_keystrokes("right right m");
    assert_eq!(see(cx), at("\u{f02e} página 3 de 30 · 1 marcada", false));
    // errar o número não fecha a pergunta
    cx.simulate_keystrokes("g");
    cx.simulate_input("99");
    cx.simulate_keystrokes("enter cmd-a");
    cx.simulate_input("20");
    cx.simulate_keystrokes("enter m end m g");
    cx.simulate_input("10");
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx), at("página 10 de 30 · 3 marcadas", false));

    // só as marcadas: começa na próxima, e o lugar no livro não se perde
    cx.simulate_keystrokes("v");
    assert_eq!(see(cx), at("\u{f02e} página 20 de 30 · 3 marcadas", true));
    assert_eq!(w.read_with(cx, |w, cx| w.edit_mode_name(cx)), "MARCADAS");
    cx.simulate_keystrokes("right right right");
    assert_eq!(see(cx), at("\u{f02e} página 30 de 30 · 3 marcadas", true));
    cx.simulate_keystrokes("home");
    assert_eq!(see(cx), at("\u{f02e} página 3 de 30 · 3 marcadas", true));
    cx.simulate_keystrokes("escape");
    assert_eq!(see(cx), at("página 10 de 30 · 3 marcadas", false));
    cx.simulate_keystrokes("n");
    assert_eq!(see(cx).0, "\u{f02e} página 20 de 30 · 3 marcadas");
    cx.simulate_keystrokes("b v enter");
    assert_eq!(see(cx), at("\u{f02e} página 3 de 30 · 3 marcadas", false));
    // desmarcar nas marcadas tira da lista
    cx.simulate_keystrokes("v m");
    assert_eq!(see(cx), at("\u{f02e} página 20 de 30 · 2 marcadas", true));
    cx.simulate_keystrokes("escape right");
    assert_eq!(see(cx).0, "página 4 de 30 · 2 marcadas");

    // fecha logo depois de andar, muda o nome do arquivo e abre de novo: volta onde parou
    let saved = w.read_with(cx, |w, cx| w.session_now(cx));
    assert!(format!("{saved:?}").contains("livro.pdf"));
    cx.simulate_keystrokes("cmd-w");
    cx.run_until_parked();
    let new = dir.path().join("outro nome.pdf");
    std::fs::rename(&path, &new).unwrap();
    w.update_in(cx, |w, window, cx| w.open_path(&new, window, cx));
    assert_eq!(see(cx), at("página 4 de 30 · 2 marcadas", false));

    // refeito no disco, mais curto: não cai, e as marcas que sobram continuam
    cx.simulate_keystrokes("end");
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&new, lapdf::doc::sample(25)).unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(see(cx), at("página 25 de 25 · 1 marcada", false));
}

/// A barra de cima do PDF: a página escrita à mão, pelo número direto e pelo mouse.
#[gpui::test]
fn pdf_pagina_na_mao(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("livro.pdf");
    std::fs::write(&path, lapdf::doc::sample(30)).unwrap();
    let (w, cx) = open(dir.path(), Start::File(path), cx);
    let see = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let pdf = w.read_with(cx, |w, _| w.focused_pdf()).unwrap();
        pdf.read_with(cx, |v, _| v.status())
    };
    see(cx);

    // o número apertado já é o começo da página
    cx.simulate_keystrokes("1");
    cx.simulate_input("2");
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx), "página 12 de 30");
    // e o teclado volta para o livro
    cx.simulate_keystrokes("right");
    assert_eq!(see(cx), "página 13 de 30");
    // desistir não muda nada, e letras não entram
    cx.simulate_keystrokes("2 escape right");
    assert_eq!(see(cx), "página 14 de 30");
    cx.simulate_keystrokes("2");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx), "página 2 de 30");
    // página que não existe: o campo continua, e o próximo número entra no lugar
    cx.simulate_keystrokes("9");
    cx.simulate_input("9");
    let wrong = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let pdf = w.read_with(cx, |w, _| w.focused_pdf()).unwrap();
        pdf.read_with(cx, |v, cx| v.wrong_page(cx))
    };
    assert!(!wrong(cx));
    cx.simulate_keystrokes("enter");
    assert!(wrong(cx));
    cx.simulate_input("7");
    assert!(!wrong(cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx), "página 7 de 30");

    // com o mouse
    let click = |name: &'static str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let at = cx.debug_bounds(name).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    click("pdf-proxima", cx);
    assert_eq!(see(cx), "página 8 de 30");
    click("pdf-pagina", cx);
    cx.simulate_input("21");
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx), "página 21 de 30");
    // clicar nas páginas com o campo aberto fecha o campo, e as teclas voltam a valer
    click("pdf-pagina", cx);
    click("pdf-paginas", cx);
    cx.simulate_keystrokes("right m");
    assert_eq!(see(cx), "\u{f02e} página 22 de 30 · 1 marcada");
    click("pdf-marcadas", cx);
    assert_eq!(w.read_with(cx, |w, cx| w.edit_mode_name(cx)), "MARCADAS");
    click("pdf-livro", cx);
    assert_ne!(w.read_with(cx, |w, cx| w.edit_mode_name(cx)), "MARCADAS");
}

/// Um arquivo que não é PDF, com nome de PDF, só dá o aviso.
#[gpui::test]
fn pdf_com_defeito(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ruim.pdf");
    std::fs::write(&path, "oi").unwrap();
    let (w, cx) = open(dir.path(), Start::File(path), cx);
    cx.simulate_keystrokes("right m v n g space = end");
    assert!(summary(&w, cx).ends_with("[ruim.pdf]"));
}

/// `LIVRO=arquivo.pdf cargo test -p latty foto_pdf -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; precisa de um PDF"]
fn foto_pdf() {
    let book = PathBuf::from(std::env::var("LIVRO").unwrap());
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let window = cx
        .open_window(size(px(1300.0), px(850.0)), |window, cx| {
            let start = Start::File(book.clone());
            let w = cx.new(|cx| new_workspace(folder.path().into(), start, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    for (name, keys) in [
        ("livro", ""),
        ("marcada", "g 6 0 enter m g 1 2 0 enter m g 3 0 0 enter m"),
        ("marcadas", "home v down down"),
        ("duas", "- - - -"),
        ("zoom", "escape 0 = = = ="),
        ("pergunta", "0 g"),
        ("errada", "9 9 9 9 9 enter"),
        ("atalhos", "escape cmd-k"),
    ] {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key.to_string().leak()).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        for _ in 0..12 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
        let image = cx.capture_screenshot(window.into()).unwrap();
        image.save(out.join(format!("pdf-{name}.png"))).unwrap();
    }
}

/// As imagens do começo ao fim, pelo teclado: abrir, passar, aumentar, copiar, refazer.
#[gpui::test]
fn imagem_pelo_teclado(cx: &mut TestAppContext) {
    use lapdf::picture::sample;
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| dir.path().join(name);
    std::fs::write(file("foto 2.png"), sample(40, 20, [255, 0, 0, 255])).unwrap();
    std::fs::write(file("foto 10.png"), sample(4000, 2000, [0, 0, 255, 255])).unwrap();
    std::fs::write(file("ruim.png"), "oi").unwrap();
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'/>";
    std::fs::write(file("z.svg"), svg).unwrap();
    let (w, cx) = open(dir.path(), Start::File(file("foto 2.png")), cx);
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "IMAGEM");
    // abrir é em segundo plano, e o tile só se mede ao ser desenhado
    let see = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        let view = w.read_with(cx, |w, _| w.focused_picture()).unwrap();
        view.read_with(cx, |v, _| (v.name(), v.status()))
    };
    let (name, status) = see(cx);
    assert_eq!(name, "foto 2.png");
    assert!(status.starts_with("40 × 20 · 100% · 1 de 4"), "{status}");

    // a próxima é grande: aparece inteira; o 1 mostra o tamanho real
    cx.simulate_keystrokes("right");
    let (name, whole) = see(cx);
    assert_eq!(name, "foto 10.png");
    assert!(
        whole.starts_with("4000 × 2000") && !whole.contains("100%"),
        "{whole}"
    );
    cx.simulate_keystrokes("1 down shift-right");
    assert_eq!(see(cx).1, "4000 × 2000 · 100% · 2 de 4");
    cx.simulate_keystrokes("= - 0");
    assert_eq!(see(cx).1, whole);
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.read_from_clipboard().unwrap();
    assert!(matches!(
        copied.entries()[0],
        gpui::ClipboardEntry::Image(_)
    ));

    // uma com defeito não atrapalha as outras
    cx.simulate_keystrokes("right");
    assert_eq!(see(cx), ("ruim.png".into(), "3 de 4".into()));
    cx.simulate_keystrokes("= 1 down cmd-c right right right");
    assert_eq!(see(cx).0, "z.svg");

    // o SVG também abre como texto, sem fechar a imagem
    cx.simulate_keystrokes("t");
    cx.run_until_parked();
    assert!(
        summary(&w, cx).ends_with("z.svg [z.svg]"),
        "{}",
        summary(&w, cx)
    );
    assert_eq!(editor_text(&w, cx), svg);
    cx.simulate_keystrokes("cmd-w");
    cx.run_until_parked();

    // refeita no disco: aparece a nova; e abrir de novo só leva até ela
    w.update_in(cx, |w, window, cx| {
        w.open_path(&file("foto 2.png"), window, cx)
    });
    see(cx);
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(file("foto 2.png"), sample(10, 10, [0; 4])).unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    assert!(see(cx).1.starts_with("10 × 10"));
    let before = summary(&w, cx);
    w.update_in(cx, |w, window, cx| {
        w.open_path(&file("foto 2.png"), window, cx)
    });
    assert_eq!(summary(&w, cx), before);
    let saved = w.read_with(cx, |w, cx| w.session_now(cx));
    assert!(format!("{saved:?}").contains("foto 2.png"));
}

/// `IMAGENS=pasta cargo test -p latty foto_imagem -- --ignored`: a primeira, e as das setas.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; precisa de uma pasta com imagens"]
fn foto_imagem() {
    let folder = PathBuf::from(std::env::var("IMAGENS").unwrap());
    let first = lapdf::picture::around(&folder.join("x"))[0].clone();
    let shots = [
        ("1", ""),
        ("2", "right"),
        ("3", "right"),
        ("4", "right"),
        ("zoom", "= = = ="),
        ("atalhos", "0 cmd-k"),
    ];
    tile_photos("imagem", &folder, first, &shots);
}

/// Abre um arquivo, aperta as teclas e fotografa a janela depois de cada grupo delas.
#[cfg(target_os = "macos")]
fn tile_photos(prefix: &str, root: &Path, file: PathBuf, shots: &[(&str, &'static str)]) {
    start_photos(prefix, root, Start::File(file), shots);
}

#[cfg(target_os = "macos")]
fn start_photos(prefix: &str, root: &Path, start: Start, shots: &[(&str, &'static str)]) {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let window = cx
        .open_window(size(px(1300.0), px(850.0)), |window, cx| {
            let w = cx.new(|cx| new_workspace(root.into(), start, window, cx));
            cx.new(|cx| crate::frame(w, window, cx))
        })
        .unwrap();
    for (name, keys) in shots {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key).unwrap();
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
            cx.run_until_parked();
        }
        for _ in 0..15 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
        let image = cx.capture_screenshot(window.into()).unwrap();
        image
            .save(out.join(format!("{prefix}-{name}.png")))
            .unwrap();
    }
}

/// A tabela do começo ao fim, pelo teclado: abrir, ordenar, filtrar, ver o texto.
#[gpui::test]
fn tabela_pelo_teclado(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.csv");
    std::fs::write(&path, "nome,idade\nAna,30\nBia,9\nCaio,100\n").unwrap();
    let (w, cx) = open(dir.path(), Start::File(path.clone()), cx);
    assert!(summary(&w, cx).ends_with("[p.csv]"));
    let table = w.read_with(cx, |w, _| w.focused_table()).unwrap();
    let see = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        table.read_with(cx, |t, _| {
            (t.cell().unwrap_or_default().to_string(), t.place())
        })
    };
    let at = |cell: &str, place: &str| (cell.to_string(), place.to_string());
    assert_eq!(see(cx), at("Ana", "linha 1 de 3"));
    cx.simulate_keystrokes("right o");
    assert_eq!(see(cx), at("9", "linha 1 de 3"));
    cx.simulate_keystrokes("o");
    assert_eq!(see(cx), at("100", "linha 1 de 3"));
    // errar o nome da coluna não fecha a pergunta
    cx.simulate_keystrokes("/");
    cx.simulate_input("altura > 9");
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx).1, "linha 1 de 3");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("idade > 9");
    cx.simulate_keystrokes("enter");
    assert_eq!(see(cx), at("100", "linha 1 de 2"));
    cx.simulate_keystrokes("down space");
    assert_eq!(see(cx), at("30", "linha 1 de 1"));
    cx.simulate_keystrokes("escape g enter");
    assert_eq!(see(cx).1, "linha 1 de 3");
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("100"));

    // mudou no disco: a ordem continua
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&path, "nome,idade\nAna,30\nDavi,200\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(see(cx), at("200", "linha 1 de 2"));

    // o mesmo arquivo no editor, e de volta
    cx.simulate_keystrokes("t");
    assert!(summary(&w, cx).ends_with("p.csv [p.csv]"));
    assert!(w.read_with(cx, |w, _| w.focused_editor()).is_some());
    let saved = w.read_with(cx, |w, cx| w.session_now(cx));
    assert_eq!(saved.columns.len(), 3);
}

/// `TABELAS=pasta cargo test -p latty foto_tabelas -- --ignored`, com os `vendas.*` nela.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; precisa de uma pasta com tabelas"]
fn foto_tabelas() {
    let folder = PathBuf::from(std::env::var("TABELAS").unwrap());
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    for (file, shots) in [
        (
            "vendas.csv",
            vec![
                ("csv", ""),
                ("grafico-data", "right g"),
                ("grafico-texto", "right right"),
                ("grafico-numero", "right right right"),
                ("filtro", "left left left space right right right o"),
                ("linha", "enter"),
                ("pergunta", "/"),
            ],
        ),
        ("vendas-br.csv", vec![("br", "")]),
        ("vendas.xlsx", vec![("excel", ""), ("excel-aba", "a")]),
        ("vendas.parquet", vec![("parquet", "")]),
    ] {
        let window = cx
            .open_window(size(px(1300.0), px(800.0)), |window, cx| {
                let start = Start::File(folder.join(file));
                let w = cx.new(|cx| new_workspace(folder.clone(), start, window, cx));
                cx.new(|cx| crate::frame(w, window, cx))
            })
            .unwrap();
        for (name, keys) in shots {
            for key in keys.split_whitespace() {
                let key = Keystroke::parse(key.to_string().leak()).unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_keystroke(key, cx)
                })
                .unwrap();
                cx.run_until_parked();
            }
            for _ in 0..12 {
                cx.advance_clock(Duration::from_millis(25));
                cx.run_until_parked();
                std::thread::sleep(Duration::from_millis(20));
                cx.update_window(window.into(), |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            let image = cx.capture_screenshot(window.into()).unwrap();
            image.save(out.join(format!("tabela-{name}.png"))).unwrap();
        }
    }
}

/// O SQL do começo ao fim, pelo teclado: da planilha ao banco, sem saber SQL.
#[gpui::test]
fn sql_pelo_teclado(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    cx.update(|cx| cx.set_global(ladata::console::Copies(root.join("copias"))));
    let file = |name: &str| root.join(name);
    std::fs::write(
        file("vendas.csv"),
        "cidade,valor\nRecife,10\nNatal,5\nRecife,7\n",
    )
    .unwrap();
    let (w, cx) = open(&root, Start::File(file("vendas.csv")), cx);
    let wait = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
    };
    let see = |cx: &mut VisualTestContext| {
        wait(cx);
        let view = w.read_with(cx, |w, _| w.focused_sql()).unwrap();
        view.read_with(cx, |v, cx| {
            let result = v.result().map(|r| r.read(cx));
            let cell = result.and_then(|r| r.cell()).unwrap_or_default();
            (v.note().to_string(), cell.to_string())
        })
    };
    let text = |cx: &mut VisualTestContext| {
        let view = w.read_with(cx, |w, _| w.focused_sql()).unwrap();
        view.read_with(cx, |v, cx| v.text(cx))
    };

    // da tabela: o comando já vem escrito, e rodou. O arquivo só nasce ao salvar
    wait(cx);
    cx.simulate_keystrokes("s");
    let (note, cell) = see(cx);
    assert!(note.starts_with("3 linhas"), "{note}");
    assert_eq!(cell, "Recife");
    assert_eq!(text(cx), "SELECT *\nFROM vendas\nLIMIT 100;\n");
    assert_eq!(w.read_with(cx, |w, _| w.mode_name()), "SQL");
    assert!(!file("vendas.sql").exists());

    // um exemplo entra no fim, e roda
    cx.simulate_keystrokes("f4");
    wait(cx);
    cx.simulate_input("soma e media");
    cx.simulate_keystrokes("enter");
    let (note, cell) = see(cx);
    assert!(note.starts_with("2 linhas"), "{note}");
    assert_eq!(cell, "Recife");
    assert!(text(cx).contains("sum(valor) AS total"));

    // Esc desce para o resultado, que é uma tabela como as outras; s volta
    cx.simulate_keystrokes("escape right");
    assert_eq!(see(cx).1, "17");
    cx.simulate_keystrokes("o");
    assert_eq!(see(cx).1, "5");
    cx.simulate_keystrokes("s cmd-a");
    cx.simulate_input("select cidad from vendas");
    cx.simulate_keystrokes("f5");
    let (note, cell) = see(cx);
    assert!(note.contains("Não existe a coluna \"cidad\""), "{note}");
    assert_eq!(cell, "5", "o resultado de antes continua");

    // as colunas da lista entram no texto
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("select max() from vendas");
    for _ in 0.." from vendas".len() + 1 {
        cx.simulate_keystrokes("left");
    }
    cx.simulate_keystrokes("f3");
    wait(cx);
    cx.simulate_input("valor");
    cx.simulate_keystrokes("enter shift-enter");
    assert_eq!(see(cx).1, "10");
    assert!(text(cx).contains("max(valor)"));
    cx.simulate_keystrokes("f6");
    assert!(see(cx).0.contains("vendas-resultado.csv"));
    assert!(file("vendas-resultado.csv").exists());

    // salvar, e o que o Claude escreve aparece
    cx.simulate_keystrokes("cmd-s");
    wait(cx);
    assert!(file("vendas.sql").exists());
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(file("vendas.sql"), "select 1 as a;\nselect 2 as b;\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.simulate_keystrokes("shift-f5");
    assert_eq!(see(cx).1, "2");

    // um banco novo, já liberado; ao proteger, nada mais muda
    cx.simulate_keystrokes("f2");
    wait(cx);
    cx.simulate_input("criar");
    cx.simulate_keystrokes("enter");
    assert!(see(cx).0.contains("Criei vendas.duckdb"));
    assert!(text(cx).starts_with("-- banco: vendas.duckdb\n"));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("-- banco: vendas.duckdb\ncreate table t as select 1 as n; update t set n = 8; select n from t");
    cx.simulate_keystrokes("shift-f5");
    assert_eq!(see(cx).1, "8", "{}", see(cx).0);
    cx.simulate_keystrokes("f9");
    assert!(see(cx).0.starts_with("Protegido"), "{}", see(cx).0);
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("-- banco: vendas.duckdb\nupdate t set n = 9; select n from t");
    cx.simulate_keystrokes("shift-f5");
    assert!(see(cx).0.contains("F9"));
    cx.simulate_keystrokes("f9");
    assert!(see(cx).0.contains("Guardei uma cópia"), "{}", see(cx).0);
    cx.simulate_keystrokes("shift-f5");
    assert_eq!(see(cx).1, "9");

    // o banco abre como tabela, e volta ao mesmo arquivo de comandos
    cx.simulate_keystrokes("cmd-s");
    let tiles = summary(&w, cx);
    assert!(tiles.ends_with("vendas.csv [vendas.sql]"), "{tiles}");
    let saved = w.read_with(cx, |w, cx| w.session_now(cx));
    assert!(format!("{saved:?}").contains("vendas.sql"));
    w.update_in(cx, |w, window, cx| {
        w.open_path(&file("vendas.sql"), window, cx)
    });
    assert_eq!(summary(&w, cx), tiles);
}

/// `TABELAS=pasta cargo test -p latty foto_sql -- --ignored`, com um `vendas.csv` nela.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; precisa de uma pasta com tabelas"]
fn foto_sql() {
    let folder = PathBuf::from(std::env::var("TABELAS").unwrap());
    let shots = [
        ("tabela", ""),
        ("comeco", "s"),
        ("exemplos", "f4"),
        (
            "exemplo",
            "down down down down down down down down down enter",
        ),
        ("resultado", "escape down g"),
        ("tabelas", "s f3"),
        ("erro", "escape cmd-a s e l e c t space x f5"),
        ("banco", "f2"),
        ("atalhos", "escape cmd-k"),
    ];
    tile_photos("sql", &folder, folder.join("vendas.csv"), &shots);
}

// ---------------------------------------------------------------- overkill

/// Abre o overkill com programas de mentira no lugar dos agentes.
fn open_overkill<'a>(
    root: &Path,
    command: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Overkill>, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(crate::init);
    let root = root.canonicalize().unwrap();
    let mut view = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let v = cx.new(|cx| {
            let mut o = Overkill::new(root.clone(), Some(root.join(".anotacoes")), window, cx);
            o.pretend(command);
            o
        });
        view = Some(v.clone());
        crate::frame(v, window, cx)
    });
    cx.simulate_resize(size(px(1400.0), px(840.0)));
    cx.run_until_parked();
    (view.unwrap(), cx)
}

#[gpui::test]
fn overkill_anda_e_da_zoom(cx: &mut TestAppContext) {
    let dir = project();
    let (o, cx) = open_overkill(dir.path(), "sh -c 'echo sou NOME; stty size; exec cat'", cx);
    let names = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        o.read_with(cx, |o, _| o.names())
    };
    // o GPT começa desmarcado
    cx.simulate_keystrokes("enter");
    assert_eq!(names(cx), ["[Claude 1]", "Gemini 1"]);
    let (claude, gemini) = o.read_with(cx, |o, _| (o.terminal(0), o.terminal(1)));
    wait(&claude, cx, "o Claude", |s| s.contains("sou Claude"));
    wait(&gemini, cx, "o Gemini", |s| s.contains("sou Gemini"));

    // o que se digita vai só para o terminal em uso
    cx.simulate_input("para um");
    cx.simulate_keystrokes("cmd-right");
    assert_eq!(names(cx), ["Claude 1", "[Gemini 1]"]);
    cx.simulate_input("para dois");
    wait(&claude, cx, "o texto", |s| {
        s.contains("para um") && !s.contains("dois")
    });
    wait(&gemini, cx, "o texto", |s| {
        s.contains("para dois") && !s.contains("um")
    });

    // o zoom muda o desenho, mas não o tamanho que o programa vê
    let grid = claude.read_with(cx, |t, _| t.grid());
    assert_eq!(grid, (100, 30));
    let before = o.read_with(cx, |o, _| o.camera());
    cx.simulate_keystrokes("cmd-= cmd-=");
    assert!(o.read_with(cx, |o, _| o.camera()).zoom > before.zoom);
    cx.simulate_keystrokes("cmd-- cmd-- cmd-- cmd-- cmd-- cmd-- cmd--");
    assert!(o.read_with(cx, |o, _| o.camera()).zoom < before.zoom);
    for t in [&claude, &gemini] {
        assert_eq!(t.read_with(cx, |t, _| t.grid()), grid);
    }
    cx.simulate_keystrokes("cmd-0");
    assert_eq!(o.read_with(cx, |o, _| o.camera()), before);
    // chega perto, e volta a mostrar tudo
    cx.simulate_keystrokes("cmd-f");
    assert!(o.read_with(cx, |o, _| o.camera()).zoom > before.zoom);
    cx.simulate_keystrokes("cmd-f");
    assert_eq!(o.read_with(cx, |o, _| o.camera()), before);

    // mais um do mesmo ganha outro número; fechar leva o teclado ao mais perto
    cx.simulate_keystrokes("cmd-shift-c");
    assert_eq!(names(cx), ["Claude 1", "Gemini 1", "[Claude 2]"]);
    cx.simulate_keystrokes("cmd-w");
    assert_eq!(names(cx), ["Claude 1", "[Gemini 1]"]);
    // os atalhos abrem e fecham sem perder o teclado
    cx.simulate_keystrokes("cmd-k escape");
    cx.simulate_input("!");
    wait(&gemini, cx, "o texto depois da ajuda", |s| {
        s.contains("para dois!")
    });
    // sem nenhum, volta ao menu
    cx.simulate_keystrokes("cmd-w cmd-w");
    assert!(names(cx).is_empty() && o.read_with(cx, |o, _| o.in_menu()));
}

#[gpui::test]
fn overkill_com_o_mouse(cx: &mut TestAppContext) {
    let dir = project();
    let (o, cx) = open_overkill(dir.path(), "sh -c 'echo sou NOME; exec cat'", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let none = Modifiers::none();
    let at = |cx: &mut VisualTestContext, name: &'static str| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.debug_bounds(name).unwrap()
    };
    let drag = |cx: &mut VisualTestContext, from: gpui::Point<gpui::Pixels>, x: f32, y: f32| {
        let to = from + point(px(x), px(y));
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        // soltou: mexer de novo não arrasta mais nada
        cx.simulate_mouse_move(from, None, none);
    };
    let near = |a: gpui::Pixels, b: gpui::Pixels| (a - b).abs() < px(1.5);

    // clicar num terminal leva o teclado para ele
    let (one, two) = (at(cx, "no-1"), at(cx, "no-2"));
    cx.simulate_click(two.center(), none);
    assert_eq!(
        o.read_with(cx, |o, _| o.names()),
        ["Claude 1", "[Gemini 1]"]
    );

    // pelo título, só aquele muda de lugar
    drag(cx, two.origin + point(px(60.0), px(8.0)), 30.0, 50.0);
    let moved = at(cx, "no-2");
    assert!(near(moved.left(), two.left() + px(30.0)) && near(moved.top(), two.top() + px(50.0)));
    assert!(near(at(cx, "no-1").left(), one.left()));

    // pelo fundo, o mapa todo anda
    drag(cx, point(px(700.0), px(60.0)), -40.0, 20.0);
    assert!(near(at(cx, "no-1").left(), one.left() - px(40.0)));
    assert!(near(at(cx, "no-2").top(), moved.top() + px(20.0)));

    // a rolagem com a tecla aproxima, e o canto embaixo do mouse não sai do lugar
    let corner = at(cx, "no-1").origin;
    cx.simulate_event(gpui::ScrollEvent {
        position: corner,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(60.0))),
        modifiers: Modifiers::command(),
        ..Default::default()
    });
    let closer = at(cx, "no-1");
    assert!(near(closer.left(), corner.x) && near(closer.top(), corner.y));
    assert!(closer.size.width > one.size.width * 1.2);

    // no fundo, a rolagem anda pelo mapa; parada, volta a ser do terminal em uso
    cx.simulate_keystrokes("cmd-0");
    std::thread::sleep(Duration::from_millis(250));
    let roll = |cx: &mut VisualTestContext, position: gpui::Point<gpui::Pixels>| {
        cx.simulate_event(gpui::ScrollEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-30.0))),
            ..Default::default()
        });
    };
    let still = at(cx, "no-2");
    roll(cx, point(px(5.0), px(60.0)));
    let rolled = at(cx, "no-2");
    assert!(near(rolled.top(), still.top() - px(30.0)));
    std::thread::sleep(Duration::from_millis(250));
    roll(cx, rolled.center());
    assert!(near(at(cx, "no-2").top(), rolled.top()));
}

#[gpui::test]
fn overkill_agente_que_nao_abre(cx: &mut TestAppContext) {
    let dir = project();
    let (o, cx) = open_overkill(dir.path(), "sh -c 'echo nao achei NOME; exit 1'", cx);
    // tudo desmarcado: não começa
    cx.simulate_keystrokes("space down space enter");
    assert!(o.read_with(cx, |o, _| o.in_menu()));
    cx.simulate_keystrokes("space up space enter");
    let t = o.read_with(cx, |o, _| o.terminal(0));
    // o erro continua na tela, para a pessoa ler
    wait(&t, cx, "o erro", |s| s.contains("nao achei Claude"));
    std::thread::sleep(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(o.read_with(cx, |o, _| o.names()).len(), 2);
    cx.simulate_keystrokes("cmd-w cmd-w");
    assert!(o.read_with(cx, |o, _| o.in_menu()));
}

/// Finge o que o Claude grava: a anotação da conversa e um subagente com estas falas.
fn fake_helper(notes: &Path, root: &Path, id: &str, name: &str, said: &[&str], done: bool) {
    use std::io::Write;
    let talk = root.join("conversa.jsonl");
    std::fs::create_dir_all(notes.parent().unwrap()).unwrap();
    std::fs::write(notes, format!("{}\n", talk.display())).unwrap();
    let sub = root.join("conversa/subagents");
    std::fs::create_dir_all(&sub).unwrap();
    let file = sub.join(format!("agent-{id}.jsonl"));
    let card = serde_json::json!({ "description": name, "finished": done });
    std::fs::write(file.with_extension("meta.json"), card.to_string()).unwrap();
    let mut file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    for text in said {
        let block = match text.strip_prefix('$') {
            Some(c) => {
                serde_json::json!({ "type": "tool_use", "id": c, "name": "Bash", "input": { "command": c } })
            }
            None => serde_json::json!({ "type": "text", "text": text }),
        };
        let line = serde_json::json!({ "type": "assistant", "message": { "content": [block] } });
        writeln!(file, "{line}").unwrap();
    }
}

#[gpui::test]
fn overkill_mostra_subagentes(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let (o, cx) = open_overkill(&root, "sh -c 'echo sou NOME; exec cat'", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let names = |cx: &mut VisualTestContext| {
        // um subagente só está pronto na segunda olhada
        for _ in 0..2 {
            cx.executor().advance_clock(Duration::from_millis(600));
            cx.run_until_parked();
        }
        o.read_with(cx, |o, _| o.names())
    };
    let notes = o.read_with(cx, |o, _| o.notes_of(0));
    let terminal = o.read_with(cx, |o, _| o.terminal(0));
    wait(&terminal, cx, "o Claude", |s| s.contains("sou Claude"));
    assert_eq!(names(cx), ["[Claude 1]", "Gemini 1"]);

    // chega um, embaixo do Claude; o teclado não sai do lugar, e continua tudo à vista
    fake_helper(&notes, &root, "1", "contar", &["$ls", "são dois"], false);
    assert_eq!(names(cx), ["[Claude 1]", "Gemini 1", "contar"]);
    let place = |cx: &mut VisualTestContext, i| o.read_with(cx, |o, _| o.place(i));
    let (main, one) = (place(cx, 0), place(cx, 2));
    assert!(one.y > main.y + main.h && one.x == main.x && one.w < main.w / 2.0);
    assert!(o.read_with(cx, |o, _| o.sees_all()));
    // o segundo vai para a outra coluna
    fake_helper(&notes, &root, "2", "testar", &["oi"], false);
    assert_eq!(names(cx).len(), 4);
    assert!(place(cx, 3).x > one.x + one.w && place(cx, 3).y == one.y);

    // as setas chegam nele, e o que se digita ali não vai para terminal nenhum
    cx.simulate_keystrokes("cmd-down");
    assert_eq!(names(cx)[2], "[contar]");
    cx.simulate_input("nada");
    cx.simulate_keystrokes("cmd-up");
    assert_eq!(names(cx)[0], "[Claude 1]");
    cx.simulate_input("aqui");
    let screen = wait(&terminal, cx, "o texto", |s| s.contains("aqui"));
    assert!(!screen.contains("nada"));

    // terminou: encolhe. Enter abre de novo
    fake_helper(&notes, &root, "1", "contar", &[], true);
    names(cx);
    assert!(place(cx, 2).h < one.h / 2.0);
    cx.simulate_keystrokes("cmd-down enter");
    assert_eq!(place(cx, 2).h, one.h);
    // empurrado pela pessoa, fica onde ela pôs
    cx.simulate_keystrokes("cmd-shift-down");
    let pushed = place(cx, 2).y;
    fake_helper(&notes, &root, "2", "testar", &["fim"], true);
    names(cx);
    assert!(pushed > one.y && place(cx, 2).y == pushed);

    // fechado, não volta, mesmo com novidade; os prontos saem todos juntos
    cx.simulate_keystrokes("cmd-w");
    fake_helper(&notes, &root, "1", "contar", &["mais"], true);
    assert_eq!(names(cx), ["[Claude 1]", "Gemini 1", "testar"]);
    cx.simulate_keystrokes("cmd-shift-w");
    assert_eq!(names(cx), ["[Claude 1]", "Gemini 1"]);
    // fechar o agente leva os dele, e a anotação
    fake_helper(&notes, &root, "3", "outro", &["oi"], false);
    assert_eq!(names(cx).len(), 3);
    cx.simulate_keystrokes("cmd-w");
    assert_eq!(names(cx), ["[Gemini 1]"]);
    assert!(!notes.exists());
}

#[gpui::test]
fn overkill_fechar_vai_para_um_terminal(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let (o, cx) = open_overkill(&root, "sh -c 'echo sou NOME; exec cat'", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let notes = o.read_with(cx, |o, _| o.notes_of(0));
    fake_helper(&notes, &root, "1", "longe", &["oi"], false);
    fake_helper(&notes, &root, "2", "perto", &["oi"], false);
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    // o painel está mais perto do Gemini do que o Claude
    let far = |i| {
        o.read_with(cx, |o, _| {
            let ((ax, ay), (bx, by)) = (o.place(1).center(), o.place(i).center());
            (ax - bx).hypot(ay - by)
        })
    };
    assert!(far(2).min(far(3)) < far(0));
    cx.simulate_keystrokes("cmd-right cmd-w");
    let names = o.read_with(cx, |o, _| o.names());
    assert_eq!(names[0], "[Claude 1]");
    assert_eq!(names.len(), 3);
}

/// Finge uma conversa do Claude: um pedido, e a resposta final se houver.
fn fake_turn(notes: &Path, talk: &Path, said: Option<&str>) {
    use std::io::Write;
    std::fs::create_dir_all(notes.parent().unwrap()).unwrap();
    std::fs::write(notes, format!("{}\n", talk.display())).unwrap();
    let mut file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(talk)
        .unwrap();
    let line = match said {
        None => serde_json::json!({ "type": "user", "message": { "content": "faça" } }),
        Some(text) => serde_json::json!({ "type": "assistant", "message": {
            "stop_reason": "end_turn", "content": [{ "type": "text", "text": text }] } }),
    };
    writeln!(file, "{line}").unwrap();
}

/// Um agente de mentira que aceita texto colado, como os de verdade.
const PASTES: &str = "sh -c 'printf \"\\033[?2004h\"; echo sou NOME; exec cat'";

#[gpui::test]
fn overkill_liga_agentes(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path().canonicalize().unwrap();
    let (o, cx) = open_overkill(&root, PASTES, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let wired = |cx: &mut VisualTestContext| {
        // um subagente só está pronto na segunda olhada
        for _ in 0..2 {
            cx.executor().advance_clock(Duration::from_millis(600));
            cx.run_until_parked();
        }
        o.read_with(cx, |o, _| o.wired())
    };
    let (one, two) = o.read_with(cx, |o, _| (o.terminal(0), o.terminal(1)));
    wait(&one, cx, "o Claude", |s| s.contains("sou Claude"));
    wait(&two, cx, "o Gemini", |s| s.contains("sou Gemini"));
    let notes = o.read_with(cx, |o, _| o.notes_of(0));
    let talk = root.join("um.jsonl");

    // abrir o painel e apertar Enter já liga; ligar não escreve nada
    cx.simulate_keystrokes("cmd-l enter");
    assert_eq!(wired(cx), ["Claude 1 > Gemini 1 0"]);
    assert!(!o.read_with(cx, |o, _| o.has_panel()));
    fake_turn(&notes, &talk, None);
    wired(cx);
    assert!(!two.read_with(cx, |t, _| t.screen()).contains("respondeu"));
    // terminou: chega escrito, e o Enter é da pessoa
    fake_turn(&notes, &talk, Some("use azul"));
    wired(cx);
    // aparece escrito, e de novo porque o `cat` repete a linha: sem esperar
    // pelos dois, a repetição pareceria uma segunda resposta
    wait(&two, cx, "a resposta", |s| {
        s.matches("O Claude 1 respondeu:").count() == 2 && s.contains("use azul^[[201~")
    });
    assert_eq!(two.read_with(cx, |t, _| (t.draft(), t.enters())), (true, 0));
    // uma vez só
    let screen = two.read_with(cx, |t, _| t.screen());
    wired(cx);
    std::thread::sleep(Duration::from_millis(100));
    wired(cx);
    assert_eq!(two.read_with(cx, |t, _| t.screen()), screen);

    // sozinho: com algo já escrito no outro, o Enter continua sendo da pessoa
    cx.simulate_keystrokes("cmd-l right escape");
    assert_eq!(wired(cx), ["Claude 1 > Gemini 1 5"]);
    fake_turn(&notes, &talk, Some("ou verde"));
    assert_eq!(wired(cx), ["Claude 1 > Gemini 1 5"]);
    assert_eq!(two.read_with(cx, |t, _| t.enters()), 0);
    cx.simulate_keystrokes("cmd-right enter cmd-left");
    fake_turn(&notes, &talk, Some("ou roxo"));
    assert_eq!(wired(cx), ["Claude 1 > Gemini 1 4"]);
    wired(cx);
    assert_eq!(
        two.read_with(cx, |t, _| (t.draft(), t.enters())),
        (false, 2)
    );

    // o Gemini não tem o que mandar ainda; e a volta é outra ligação
    cx.simulate_keystrokes("cmd-right cmd-l enter cmd-shift-l");
    assert!(
        o.read_with(cx, |o, _| o.notice())
            .contains("ainda não respondeu")
    );
    assert_eq!(wired(cx).len(), 2);
    // mudando até "não mandar", desliga
    cx.simulate_keystrokes("cmd-l left enter");
    assert_eq!(wired(cx), ["Claude 1 > Gemini 1 4"]);

    // quem está trabalhando só recebe quando termina
    cx.simulate_keystrokes("cmd-shift-c");
    cx.run_until_parked();
    let three = o.read_with(cx, |o, _| o.terminal(2));
    wait(&three, cx, "o outro Claude", |s| s.contains("sou Claude"));
    let (notes3, talk3) = (
        o.read_with(cx, |o, _| o.notes_of(2)),
        root.join("dois.jsonl"),
    );
    fake_turn(&notes3, &talk3, None);
    cx.simulate_keystrokes("cmd-left cmd-left cmd-l down enter");
    fake_turn(&notes, &talk, Some("agora vai"));
    assert!(wired(cx).contains(&"Claude 1 > Claude 2 0 espera".to_string()));
    assert!(!three.read_with(cx, |t, _| t.screen()).contains("agora"));
    fake_turn(&notes3, &talk3, Some("livre"));
    wired(cx);
    wait(&three, cx, "a resposta", |s| s.contains("agora vai"));

    // um subagente que já terminou manda a resposta assim que é ligado
    fake_helper(&notes, &root, "9", "contar", &["são nove"], true);
    std::fs::rename(root.join("conversa"), root.join("um")).unwrap();
    fake_turn(&notes, &talk, None);
    wired(cx);
    cx.simulate_keystrokes("cmd-down cmd-l down enter");
    wired(cx);
    wait(&three, cx, "o subagente", |s| {
        s.contains("\"contar\" do Claude 1") && s.contains("são nove")
    });
    // fechar um agente leva as ligações dele
    cx.simulate_keystrokes("cmd-up cmd-w");
    assert!(wired(cx).is_empty());
}

#[gpui::test]
fn overkill_liga_com_o_mouse(cx: &mut TestAppContext) {
    let dir = project();
    let (o, cx) = open_overkill(dir.path(), PASTES, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let port = cx.debug_bounds("elo-1").unwrap().center();
    let other = cx.debug_bounds("no-2").unwrap().center();
    // um clique abre o painel
    cx.simulate_click(port, Modifiers::none());
    assert!(o.read_with(cx, |o, _| o.has_panel() && o.wired().is_empty()));
    cx.simulate_keystrokes("escape");
    // arrastando até o outro, liga
    cx.simulate_mouse_down(port, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(other, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(other, MouseButton::Left, Modifiers::none());
    assert_eq!(o.read_with(cx, |o, _| o.wired()), ["Claude 1 > Gemini 1 0"]);
    // a etiqueta no meio da linha abre o painel
    cx.run_until_parked();
    let tag = cx.debug_bounds("etiqueta-0").unwrap().center();
    cx.simulate_click(tag, Modifiers::none());
    assert!(o.read_with(cx, |o, _| o.has_panel()));
}

/// Um projeto com Git e um commit, com lugar ao lado para as cópias.
fn git_project(dir: &Path) -> PathBuf {
    let root = dir.canonicalize().unwrap().join("loja");
    std::fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| lagit::git::run(&root, args).unwrap();
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "Teste"]);
    git(&["config", "user.email", "teste@example.com"]);
    std::fs::write(root.join("a.txt"), "um\n").unwrap();
    std::fs::write(root.join(".gitignore"), ".anotacoes\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "começo"]);
    root
}

#[gpui::test]
fn overkill_com_copias(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = git_project(dir.path());
    let (o, cx) = open_overkill(
        &root,
        "sh -c 'echo estou em $(basename $PWD); exec cat'",
        cx,
    );
    // a linha das cópias é a última: subir da primeira chega nela
    cx.simulate_keystrokes("up space enter");
    let until = |cx: &mut VisualTestContext, what: &str, done: &dyn Fn(&Overkill) -> bool| {
        for _ in 0..200 {
            cx.run_until_parked();
            if o.read_with(cx, |o, _| done(o)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("esperava {what}");
    };
    until(cx, "os agentes", &|o| o.names().len() == 2);
    let (one, two) = o.read_with(cx, |o, _| (o.terminal(0), o.terminal(1)));
    wait(&one, cx, "a pasta", |s| s.contains("loja-claude-1"));
    wait(&two, cx, "a pasta", |s| s.contains("loja-gemini-1"));
    let side = |n: &str| root.with_file_name(n);

    // sem trabalho, não há o que trazer
    cx.simulate_keystrokes("cmd-j");
    until(cx, "o aviso", &|o| o.notice().contains("não mudou nada"));
    // o que ele fez só chega ao projeto depois do Enter
    std::fs::write(side("loja-claude-1").join("novo.txt"), "oi\n").unwrap();
    cx.simulate_keystrokes("cmd-j");
    until(cx, "o painel", &|o| o.has_panel());
    std::thread::sleep(Duration::from_millis(300));
    cx.run_until_parked();
    assert!(!root.join("novo.txt").exists());
    cx.simulate_keystrokes("enter");
    until(cx, "a junção", &|o| {
        o.notice().contains("já está no projeto")
    });
    assert!(root.join("novo.txt").exists());

    // fechado, a cópia já trazida some
    cx.simulate_keystrokes("cmd-w");
    until(cx, "a cópia sumir", &|_| !side("loja-claude-1").exists());
    assert!(side("loja-gemini-1").exists());
}

/// O overkill com o Claude e o Gemini de verdade. Gasta a cota dos dois.
struct Real {
    o: Entity<Overkill>,
    one: Entity<Terminal>,
    two: Entity<Terminal>,
}

impl Real {
    /// Abre, responde se confia na pasta (ela é nossa, e só para isto) e espera os dois ficarem
    /// prontos.
    fn open<'a>(
        root: &Path,
        state: &Path,
        start: &str,
        cx: &'a mut TestAppContext,
    ) -> (Self, &'a mut VisualTestContext) {
        cx.update(|cx| cx.set_global(lagit::review::Folder(state.into())));
        let (o, cx) = open_overkill(root, "", cx);
        o.update(cx, |o, _| o.real());
        cx.simulate_keystrokes(start);
        // com cópias, eles só abrem depois de elas ficarem prontas
        let begin = Instant::now();
        while o.read_with(cx, |o, _| o.names().len()) < 2 {
            assert!(begin.elapsed().as_secs() < 20, "os agentes não abriram");
            std::thread::sleep(Duration::from_millis(50));
            cx.run_until_parked();
        }
        let (one, two) = o.read_with(cx, |o, _| (o.terminal(0), o.terminal(1)));
        let real = Self { o, one, two };
        real.until(cx, "abrir", 40, |a, b, _| a.len() > 40 && b.len() > 40);
        std::thread::sleep(Duration::from_secs(4));
        cx.run_until_parked();
        for (t, key) in [(&real.one, "cmd-left"), (&real.two, "cmd-right")] {
            cx.simulate_keystrokes(key);
            let screen = Self::show(cx, t);
            if screen.to_lowercase().contains("trust") {
                // num deles, o "não" vem marcado
                let no = screen.contains("❯ No");
                cx.simulate_keystrokes(if no { "down enter" } else { "enter" });
            }
        }
        real.until(cx, "prontos", 40, |a, b, _| {
            let asks = |s: &str| s.contains("Trust this") || s.contains("Do you trust");
            !asks(a) && !asks(b)
        });
        std::thread::sleep(Duration::from_secs(3));
        (real, cx)
    }

    fn show(cx: &mut VisualTestContext, t: &Entity<Terminal>) -> String {
        let screen = t.read_with(cx, |t, _| t.screen());
        let lines = screen.lines().map(str::trim_end).filter(|l| !l.is_empty());
        lines.collect::<Vec<_>>().join("\n")
    }

    fn until(
        &self,
        cx: &mut VisualTestContext,
        what: &str,
        secs: u64,
        done: impl Fn(&str, &str, &Overkill) -> bool,
    ) {
        let start = Instant::now();
        loop {
            cx.executor().advance_clock(Duration::from_millis(600));
            cx.run_until_parked();
            let (a, b) = (Self::show(cx, &self.one), Self::show(cx, &self.two));
            let ok = self.o.read_with(cx, |o, _| done(&a, &b, o));
            if ok || start.elapsed().as_secs() > secs {
                let time = start.elapsed();
                println!("=== {what}: {ok}, {time:?}\n--- Claude\n{a}\n--- Gemini\n{b}");
                let all = self
                    .o
                    .read_with(cx, |o, _| (o.names(), o.wired(), o.notice()));
                println!("--- {all:?}");
                assert!(ok, "não aconteceu: {what}");
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Escreve no que está em uso e envia.
    fn ask(cx: &mut VisualTestContext, text: &str) {
        cx.simulate_input(text);
        std::thread::sleep(Duration::from_millis(500));
        cx.simulate_keystrokes("enter");
    }
}

/// As ligações, com uns três pedidos curtos. `PASTA` é uma pasta vazia, e `LATTY` o programa
/// instalado, que atende os ganchos:
/// `PASTA=… LATTY=… cargo test -p latty overkill_de_verdade -- --ignored --nocapture`
#[gpui::test]
#[ignore = "usa os agentes de verdade, e gasta a cota"]
fn overkill_de_verdade_ligacoes(cx: &mut TestAppContext) {
    let root = PathBuf::from(std::env::var("PASTA").unwrap());
    let state = tempfile::tempdir().unwrap();
    let (real, cx) = Real::open(&root, state.path(), "enter", cx);
    // Claude > Gemini, com o Enter da pessoa; Gemini > Claude, sozinho
    cx.simulate_keystrokes("cmd-right cmd-l right right escape cmd-left cmd-l enter");
    Real::ask(
        cx,
        "Responda só com uma palavra, sem usar ferramentas: uma cor.",
    );
    real.until(
        cx,
        "a resposta do Claude escrita no Gemini",
        90,
        |_, b, _| b.contains("O Claude 1 respondeu") || b.to_lowercase().contains("pasted"),
    );
    assert_eq!(real.two.read_with(cx, |t, _| t.enters()), 0);
    cx.simulate_keystrokes("cmd-right");
    let before = real.one.read_with(cx, |t, _| t.enters());
    Real::ask(
        cx,
        " -- Responda só com uma palavra, sem usar ferramentas: uma fruta dessa cor.",
    );
    real.until(
        cx,
        "a do Gemini enviada sozinha no Claude",
        120,
        |_, _, o| {
            let wired = o.wired();
            wired.iter().any(|l| l.starts_with("Gemini 1 > Claude 1 4"))
        },
    );
    real.until(
        cx,
        "a nova resposta do Claude de volta no Gemini",
        120,
        |_, _, o| o.held(1) == Some(1),
    );
    assert_eq!(real.one.read_with(cx, |t, _| t.enters()), before + 1);
}

/// As cópias e os subagentes: cada um, na cópia dele, pede um arquivo a um subagente. Dois
/// pedidos, mais o que os subagentes gastarem. Roda como o de cima.
#[gpui::test]
#[ignore = "usa os agentes de verdade, e gasta a cota"]
fn overkill_de_verdade_copias(cx: &mut TestAppContext) {
    let folder = PathBuf::from(std::env::var("PASTA").unwrap());
    let folder = folder.join(format!("copias-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let root = git_project(&folder);
    let state = tempfile::tempdir().unwrap();
    let (real, cx) = Real::open(&root, state.path(), "up space enter", cx);
    let side = |n: &str| root.with_file_name(n);
    assert!(side("loja-claude-1").is_dir() && side("loja-gemini-1").is_dir());
    let helper = |o: &Overkill, i: usize| o.helper_state(i);

    // o subagente do Claude aparece, trabalha na cópia e termina
    cx.simulate_keystrokes("cmd-left");
    Real::ask(
        cx,
        "Chame um único subagente (ferramenta Agent). Ele deve criar o arquivo cor.txt na pasta atual com a palavra azul, e responder só: criei o cor.txt. Depois responda só: pronto.",
    );
    real.until(cx, "o subagente do Claude", 120, |_, _, o| {
        helper(o, 2).is_some()
    });
    real.until(cx, "o subagente do Claude terminar", 180, |_, _, o| {
        helper(o, 2).is_some_and(|(done, _)| done)
    });
    println!("--- {:?}", real.o.read_with(cx, |o, _| helper(o, 2)));
    assert!(side("loja-claude-1/cor.txt").exists() && !root.join("cor.txt").exists());

    // ligado ao Gemini, a resposta dele chega lá
    cx.simulate_keystrokes("cmd-down cmd-l enter");
    real.until(
        cx,
        "a resposta do subagente escrita no Gemini",
        60,
        |_, b, _| b.contains("subagente \"") || b.to_lowercase().contains("pasted"),
    );
    cx.simulate_keystrokes("cmd-up cmd-right");
    Real::ask(
        cx,
        " -- Agora use invoke_subagent uma única vez: o subagente deve criar o arquivo fruta.txt na pasta atual com a palavra mirtilo. Depois responda só: pronto.",
    );
    real.until(cx, "o subagente do Gemini", 180, |_, _, o| {
        helper(o, 3).is_some()
    });
    real.until(cx, "o subagente do Gemini terminar", 180, |_, _, o| {
        helper(o, 3).is_some_and(|(done, _)| done)
    });
    println!("--- {:?}", real.o.read_with(cx, |o, _| helper(o, 3)));
    let fruit = side("loja-gemini-1/fruta.txt");
    real.until(cx, "o arquivo do Gemini", 60, |_, _, _| fruit.exists());
    assert!(!root.join("fruta.txt").exists());

    // o trabalho dos dois vem para o projeto
    for (key, file) in [("cmd-right", "fruta.txt"), ("cmd-left", "cor.txt")] {
        cx.simulate_keystrokes(key);
        cx.simulate_keystrokes("cmd-j");
        real.until(cx, "a lista do que mudou", 20, |_, _, o| o.can_bring());
        cx.simulate_keystrokes("enter");
        real.until(cx, file, 20, |_, _, o| {
            o.notice().contains("já está no projeto")
        });
        assert!(root.join(file).exists());
    }
    let log = lagit::git::run(&root, &["log", "--oneline", "--all"]).unwrap();
    println!("--- commits\n{log}");

    // ao fechar, as cópias já trazidas somem
    cx.simulate_keystrokes("cmd-w cmd-w");
    for _ in 0..100 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(50));
    }
    for name in ["loja-claude-1", "loja-gemini-1"] {
        assert!(!side(name).exists(), "{name} ficou");
    }
}

/// O conflito: os dois mudam a mesma linha, cada um na sua cópia. O primeiro entra no projeto, e o
/// segundo abre o lagit **na tela**. Dois pedidos. Deixa o projeto em conflito em `PASTA/conflito`,
/// para `foto_conflito_do_overkill`. Roda como os de cima.
#[gpui::test]
#[ignore = "usa os agentes de verdade, gasta a cota e abre uma janela"]
fn overkill_de_verdade_conflito(cx: &mut TestAppContext) {
    let folder = PathBuf::from(std::env::var("PASTA").unwrap()).join("conflito");
    // sempre uma pasta nova: apagar a de antes fica com quem roda
    std::fs::create_dir(&folder).unwrap();
    let root = git_project(&folder);
    std::fs::write(
        root.join("a.txt"),
        "Lista de compras\nfruta: nenhuma\nfim\n",
    )
    .unwrap();
    lagit::git::run(&root, &["commit", "-qam", "lista"]).unwrap();
    let state = tempfile::tempdir().unwrap();
    let (real, cx) = Real::open(&root, state.path(), "up space enter", cx);
    let side = |n: &str| std::fs::read_to_string(root.with_file_name(n).join("a.txt")).unwrap();
    for (key, fruit) in [("cmd-left", "mirtilo"), ("cmd-right", "banana")] {
        cx.simulate_keystrokes(key);
        let ask = format!(
            "No arquivo a.txt desta pasta, troque a linha 'fruta: nenhuma' por 'fruta: {fruit}'. Não faça commit. Depois responda só: pronto."
        );
        Real::ask(cx, &ask);
    }
    real.until(cx, "os dois mudarem a linha", 180, |_, _, _| {
        side("loja-claude-1").contains("mirtilo") && side("loja-gemini-1").contains("banana")
    });
    std::thread::sleep(Duration::from_secs(5));

    let mut said = Vec::new();
    for key in ["cmd-left", "cmd-right"] {
        cx.simulate_keystrokes(key);
        cx.simulate_keystrokes("cmd-j");
        real.until(cx, "a lista do que mudou", 20, |_, _, o| o.can_bring());
        cx.simulate_keystrokes("enter");
        real.until(cx, "o aviso", 20, |_, _, o| !o.notice().is_empty());
        said.push(real.o.read_with(cx, |o, _| o.notice()));
    }
    println!("--- avisos {said:?}");
    assert!(said[0].contains("já está no projeto"));
    assert!(said[1].contains("abriu"));
    let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
    println!("--- a.txt\n{text}");
    assert!(text.contains("<<<<<<<") && text.contains("mirtilo") && text.contains("banana"));
    // o trabalho do segundo continua inteiro na cópia dele
    assert!(side("loja-gemini-1").contains("banana"));
}

/// A tela do conflito de `overkill_de_verdade_conflito`, e a pessoa resolvendo.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "precisa do projeto que o teste de verdade deixa"]
fn foto_conflito_do_overkill() {
    let root = PathBuf::from(std::env::var("PASTA").unwrap()).join("conflito/loja");
    let shots = [
        ("aberto", ""),
        ("trecho", "t"),
        ("escolhido", "o"),
        ("terminado", "c enter"),
    ];
    start_photos("64-conflito", &root, Start::Git, &shots);
    let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
    assert_eq!(text, "Lista de compras\nfruta: banana\nfim\n");
    let status = lagit::git::status(&root).unwrap();
    assert!(status.merging.is_none(), "a junção não terminou");
}

/// Fotografa o overkill depois de cada grupo de teclas. `before` prepara o que os agentes de
/// mentira fizeram até ali.
#[cfg(target_os = "macos")]
fn overkill_photos(
    root: &Path,
    command: &str,
    shots: &[(&str, &'static str)],
    before: impl Fn(&str, &Path),
) {
    let text = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let mut cx = gpui::HeadlessAppContext::with_platform(text, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(crate::init);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fotos");
    std::fs::create_dir_all(&out).unwrap();
    let mut overkill = None;
    let window = cx
        .open_window(size(px(1440.0), px(900.0)), |window, cx| {
            let view = cx.new(|cx| {
                let mut o = Overkill::new(
                    root.to_path_buf(),
                    Some(root.join(".anotacoes")),
                    window,
                    cx,
                );
                o.pretend(command);
                o
            });
            overkill = Some(view.clone());
            cx.new(|cx| crate::frame(view, window, cx))
        })
        .unwrap();
    for (name, keys) in shots {
        // no menu ainda não há ninguém
        let notes = cx.update(|cx| {
            let o = overkill.as_ref().unwrap().read(cx);
            (!o.names().is_empty()).then(|| o.notes_of(0))
        });
        before(name, &notes.unwrap_or_default());
        for key in keys.split_whitespace() {
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        for _ in 0..30 {
            cx.advance_clock(Duration::from_millis(25));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
}

/// Um agente de mentira que fala bastante.
#[cfg(target_os = "macos")]
fn talker(root: &Path) -> String {
    let script = root.join("agente.sh");
    let lines = "printf '\\033[?2004h\\033[35m╭──────────────────────────────╮\\n│ Oi, eu sou o %-15s │\\n╰──────────────────────────────╯\\033[0m\\n' \"$1\"\nprintf '\\033[42m  feito  \\033[0m src/main.rs\\n\\n'\nseq -f 'linha %g do que ele contou' 1 18\nprintf '\\n❯ '\nexec cat\n";
    std::fs::write(&script, lines).unwrap();
    format!("sh {} NOME", script.display())
}

/// O overkill em fotos: `cargo test -p latty foto_overkill -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_overkill() {
    let dir = project();
    let folder = dir.path().canonicalize().unwrap();
    let shots = [
        ("60-overkill-menu", ""),
        ("60-overkill-mapa", "enter"),
        ("61-subagentes", ""),
        ("61-subagentes-perto", "cmd-down cmd-f"),
        ("61-subagentes-prontos", "cmd-0"),
        ("60-overkill-perto", "cmd-shift-w cmd-left cmd-f"),
        (
            "60-overkill-mais",
            "cmd-f cmd-shift-c cmd-shift-g cmd-shift-down",
        ),
        ("60-overkill-tudo", "cmd-0"),
        ("60-overkill-longe", "cmd-- cmd-- cmd--"),
        ("60-overkill-atalhos", "cmd-0 cmd-k"),
        (
            "62-ligar",
            "escape cmd-0 cmd-left cmd-left cmd-left cmd-l right right",
        ),
        ("62-ligados", "enter cmd-right cmd-l enter"),
        ("62-chegou", "cmd-left"),
        ("62-chegou-perto", "cmd-right cmd-f"),
    ];
    overkill_photos(&folder, &talker(&folder), &shots, |name, notes| {
        if name.starts_with("61") {
            let done = name.ends_with("prontos");
            let long = "Olhei as três pastas. A tela de login já existe, mas falta avisar quando a senha está errada.";
            let work = [
                "Vou olhar as pastas primeiro.",
                "$ls -la src",
                "$grep -rn senha src",
                long,
            ];
            let work = if done { &[] } else { &work[..] };
            fake_helper(notes, &folder, "1", "Procurar a tela de login", work, done);
            fake_helper(notes, &folder, "2", "Rodar os testes", work, false);
            fake_helper(notes, &folder, "3", "Ler a documentação", work, done);
        }
        if name == "62-chegou" {
            // com um subagente trabalhando, a resposta ainda não seria a final
            fake_helper(notes, &folder, "2", "Rodar os testes", &[], true);
            let talk = folder.join("conversa.jsonl");
            fake_turn(notes, &talk, None);
            fake_turn(notes, &talk, Some("A tela de login fica melhor em azul."));
        }
    });
}

/// As cópias do projeto em fotos.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "gera imagens; rode quando mexer no visual"]
fn foto_copias_do_overkill() {
    let dir = tempfile::tempdir().unwrap();
    let root = git_project(dir.path());
    let command = talker(&root);
    let shots = [
        ("63-copias-menu", "up space"),
        ("63-copias", "enter"),
        ("63-copias-trazer", "cmd-j"),
    ];
    overkill_photos(&root, &command, &shots, |name, _| {
        if name == "63-copias-trazer" {
            let copy = root.with_file_name("loja-claude-1");
            std::fs::write(copy.join("a.txt"), "dois\n").unwrap();
            std::fs::write(copy.join("login.html"), "oi\n").unwrap();
        }
    });
}
