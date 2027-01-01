//! Os principais comandos e atalhos de cada tile, para os menus de atalhos.

use gpui_component::input;
use latty_base::{Act, Tip, config};

/// Nos terminais, o clique abre também arquivos.
fn open_it() -> Tip {
    Tip {
        what: "abrir link ou arquivo",
        ..latty_base::links::tip()
    }
}

/// O nome do atalho com a tecla principal que está nas preferências.
fn main(cmd: &'static str, alt: &'static str, ctrl: &'static str) -> &'static str {
    match config::get().tecla.as_str() {
        "cmd" => cmd,
        "ctrl" => ctrl,
        _ => alt,
    }
}

fn search() -> Tip {
    Tip::run(
        main("Cmd Shift F", "Alt Shift F", "Ctrl Shift F"),
        "buscar no que já passou",
        input::Search,
    )
}

/// Comandos do terminal. Escolher um só escreve; quem aperta Enter é a pessoa.
pub fn terminal() -> Vec<Tip> {
    let cmd = |key: &'static str, what, text| Tip {
        key,
        what,
        act: Act::Type(text),
    };
    vec![
        cmd("ls", "listar arquivos", "ls "),
        cmd("cd", "entrar na pasta", "cd "),
        cmd("cd ..", "voltar uma pasta", "cd .."),
        cmd("lacode .", "abrir a pasta no explorador", "lacode ."),
        cmd("pwd", "onde estou", "pwd"),
        cmd("mkdir", "criar pasta", "mkdir "),
        cmd("touch", "criar arquivo", "touch "),
        cmd("cat", "ver arquivo", "cat "),
        cmd("echo", "escrever texto", "echo "),
        cmd("cp", "copiar", "cp "),
        cmd("mv", "mover ou renomear", "mv "),
        cmd("rm", "apagar de vez", "rm "),
        cmd("clear", "limpar a tela", "clear"),
        Tip::show("Tab", "completar"),
        Tip::show("↑", "comando anterior"),
        search(),
        Tip::show("Ctrl R", "buscar no histórico"),
        Tip::show("Ctrl C", "parar o programa"),
        open_it(),
    ]
}

pub fn claude() -> Vec<Tip> {
    let cmd = |key: &'static str, what| Tip {
        key,
        what,
        act: Act::Type(key),
    };
    vec![
        Tip::show("Shift Enter", "pular linha"),
        Tip::show("Esc", "interromper"),
        Tip::show("Cmd R", "ver o que ele mudou"),
        search(),
        open_it(),
        cmd("/clear", "conversa nova"),
        cmd("/resume", "voltar a uma conversa"),
        cmd("/usage", "quanto já usei"),
        cmd("/help", "ajuda"),
    ]
}

/// O programa do Gemini é o Antigravity CLI (`agy`).
pub fn gemini() -> Vec<Tip> {
    let cmd = |key: &'static str, what| Tip {
        key,
        what,
        act: Act::Type(key),
    };
    vec![
        Tip::show("Shift Enter", "pular linha"),
        Tip::show("Esc", "interromper"),
        open_it(),
        cmd("/clear", "conversa nova"),
        cmd("/resume", "voltar a uma conversa"),
        cmd("/usage", "quanto já usei"),
        cmd("/model", "trocar o modelo"),
        cmd("/help", "ajuda"),
    ]
}

/// O programa do GPT é o Codex CLI (`codex`).
pub fn gpt() -> Vec<Tip> {
    let cmd = |key: &'static str, what| Tip {
        key,
        what,
        act: Act::Type(key),
    };
    vec![
        cmd("/new", "conversa nova"),
        cmd("/resume", "voltar a uma conversa"),
        cmd("/usage", "quanto já usei"),
        cmd("/model", "trocar o modelo"),
        Tip::show("/", "todos os comandos"),
    ]
}

/// As duas partes das notas, para o menu de atalhos.
pub fn notes() -> Vec<Tip> {
    let mut all = lanotes::view::tips();
    all.extend(lanotes::view::writing_tips());
    all
}

/// `text`: um Markdown, que o F5 mostra formatado em vez de rodar.
pub fn editor(text: bool) -> Vec<Tip> {
    // desfazer, copiar e colar são do sistema, não da tecla principal
    let sys = |mac_key, other| {
        if cfg!(target_os = "macos") {
            mac_key
        } else {
            other
        }
    };
    vec![
        Tip::run(
            main("Cmd S", "Alt S", "Ctrl S"),
            "salvar",
            crate::workspace::Save,
        ),
        Tip::run(
            main("Cmd Shift F", "Alt Shift F", "Ctrl Shift F"),
            "buscar no arquivo",
            input::Search,
        ),
        Tip::run(
            "F5",
            if text { "ler formatado" } else { "rodar" },
            crate::workspace::Run,
        ),
        Tip::run("F12", "ir para a definição", input::GoToDefinition),
        Tip::run(
            main("Cmd B", "Alt B", "Ctrl B"),
            "voltar",
            crate::workspace::GoBack,
        ),
        Tip::run("Shift F12", "onde é usado", crate::workspace::References),
        Tip::run("F2", "renomear", input::Rename),
        Tip::run("F6", "como era antes", crate::workspace::ShowBefore),
        Tip::run("F7", "próxima mudança", crate::workspace::NextChange),
        Tip::run("F8", "próximo erro", crate::workspace::NextProblem),
        Tip::run(
            "Shift F8",
            "erro anterior",
            crate::workspace::PreviousProblem,
        ),
        Tip::run("Ctrl espaço", "sugestões", input::ShowCompletions),
        Tip::run("F1", "explicar", input::ShowHover),
        Tip::run(
            main("Cmd .", "Alt .", "Ctrl ."),
            "consertos",
            input::ToggleCodeActions,
        ),
        Tip::run(
            main("Cmd /", "Alt /", "Ctrl /"),
            "comentar",
            input::ToggleComments,
        ),
        Tip::show(sys("Cmd Z", "Ctrl Z"), "desfazer"),
        Tip::show(sys("Cmd C", "Ctrl C"), "copiar"),
        Tip::show(sys("Cmd V", "Ctrl V"), "colar"),
        Tip::show("Shift ↑ ↓", "começo / fim da linha"),
        latty_base::links::tip(),
    ]
}
