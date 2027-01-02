//! O "como usar" de cada aba do menu de atalhos: do zero, um passo de cada vez.

use latty_base::config;

pub struct Step {
    pub title: &'static str,
    pub text: String,
    /// Comando e o que ele faz.
    pub commands: Vec<(&'static str, &'static str)>,
}

/// Nos textos a tecla principal é sempre `Cmd`; aqui vira a das preferências.
fn step(title: &'static str, text: &str, commands: &[(&'static str, &'static str)]) -> Step {
    let key = match config::get().tecla.as_str() {
        "cmd" => "Cmd",
        "ctrl" => "Ctrl",
        _ => "Alt",
    };
    Step {
        title,
        text: text.replace("Cmd", key),
        commands: commands.to_vec(),
    }
}

const MAC: bool = cfg!(target_os = "macos");

/// O Homebrew, que instala o resto no Mac. No Linux, o sistema já tem o seu.
fn brew() -> Option<Step> {
    MAC.then(|| {
        step(
            "Ter o Homebrew",
            "É o programa que instala os outros no Mac. Se o primeiro comando mostrar uma versão, pule este passo. \
             Ao instalar, ele pede a senha do Mac (ela não aparece enquanto você digita) e, no fim, mostra em \
             \"Next steps\" uns comandos para copiar e rodar.",
            &[
                ("brew --version", "ver se já tem"),
                (
                    "/bin/bash -c \"$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\"",
                    "instalar",
                ),
            ],
        )
    })
}

pub fn git() -> Vec<Step> {
    let install: &[_] = if MAC {
        &[
            ("brew install git gh", "instalar os dois"),
            ("git --version", "conferir o git"),
            ("gh --version", "conferir o gh"),
        ]
    } else {
        &[
            ("sudo pacman -S git github-cli", "no Arch e no Omarchy"),
            ("sudo apt install git gh", "no Ubuntu e no Debian"),
            ("git --version", "conferir o git"),
            ("gh --version", "conferir o gh"),
        ]
    };
    let mut all = vec![step(
        "O que é cada um",
        "O git guarda o histórico da pasta no seu computador. O GitHub é o site onde esse histórico fica na internet. \
         O gh é o programa que fala com o GitHub. Os comandos daqui são para o terminal: Cmd Enter abre um.",
        &[],
    )];
    all.extend(brew());
    all.extend([
        step("Baixar o git e o gh", "", install),
        step(
            "Entrar na sua conta",
            "Crie a conta em github.com, se não tiver. No login, escolha GitHub.com, HTTPS, Y para usar a conta também \
             no git, e entrar pelo navegador. Ele mostra um código para você digitar na página que abrir.",
            &[
                ("gh auth login", "entrar"),
                ("gh auth status", "ver em que conta está"),
            ],
        ),
        step(
            "Dizer quem você é",
            "Só uma vez por computador. Nome e e-mail vão em cada commit, e num repositório público todos podem ver.",
            &[
                ("git config --global user.name \"Seu Nome\"", "o seu nome"),
                ("git config --global user.email \"voce@exemplo.com\"", "o seu e-mail"),
            ],
        ),
        step(
            "Criar um repositório com a sua pasta",
            "Entre na pasta e rode um por vez. Antes do git add, veja se não há senhas ali dentro. Troque --private por \
             --public se quiser que todos vejam.",
            &[
                ("cd pasta-do-projeto", "entrar na pasta"),
                ("git init -b main", "começar o histórico"),
                ("git add .", "escolher tudo"),
                ("git commit -m \"primeiro commit\"", "guardar"),
                (
                    "gh repo create meu-projeto --private --source=. --push",
                    "criar no GitHub e enviar",
                ),
            ],
        ),
        step(
            "No dia a dia, sem comandos",
            "Cmd G abre o Git do latty. Espaço marca um arquivo e a marca todos; c faz o commit; p envia ao GitHub; \
             b baixa o que há de novo. No terminal, o mesmo é:",
            &[
                ("git status", "ver o que mudou"),
                ("git add .", "escolher tudo"),
                ("git commit -m \"o que mudou\"", "guardar"),
                ("git push", "enviar"),
                ("git pull", "baixar"),
            ],
        ),
        step(
            "Trazer um repositório que já existe",
            "Cria uma pasta com tudo dentro, no lugar em que o terminal está.",
            &[
                ("gh repo list", "ver os seus"),
                ("gh repo clone dono/nome", "baixar um"),
                ("gh repo view --web", "abrir no site o da pasta atual"),
            ],
        ),
    ]);
    all
}

pub fn terminal() -> Vec<Step> {
    let mut all = vec![
        step(
            "Como funciona",
            "Você escreve um comando, aperta Enter e ele responde embaixo. O terminal está sempre dentro de uma pasta, \
             e os comandos valem para ela. Cmd Enter abre outro terminal.",
            &[("pwd", "em que pasta estou"), ("ls", "o que há nela")],
        ),
        step(
            "Andar pelas pastas",
            "Escreva o começo do nome e aperte Tab, que ele completa. Nome com espaço vai entre aspas.",
            &[
                ("cd Documents", "entrar numa pasta"),
                ("cd ..", "voltar uma"),
                ("cd", "ir para a sua pasta pessoal"),
            ],
        ),
        step(
            "Criar e mexer",
            "Cuidado com o rm: ele apaga de vez, sem passar pela Lixeira.",
            &[
                ("mkdir projeto", "criar uma pasta"),
                ("touch notas.md", "criar um arquivo"),
                ("cp notas.md copia.md", "copiar"),
                ("mv copia.md outro.md", "mudar o nome ou o lugar"),
                ("rm outro.md", "apagar de vez"),
            ],
        ),
        step(
            "Abrir no latty",
            "",
            &[
                ("lacode .", "a pasta, no explorador"),
                ("lacode notas.md", "um arquivo, no editor"),
            ],
        ),
    ];
    all.extend(brew());
    all.push(if MAC {
        step(
            "Instalar programas",
            "Troque nome pelo do programa.",
            &[
                ("brew search nome", "procurar"),
                ("brew install nome", "instalar"),
                ("brew upgrade", "atualizar todos"),
                ("brew uninstall nome", "tirar"),
            ],
        )
    } else {
        step(
            "Instalar programas",
            "Troque nome pelo do programa. Estes são os do Arch e do Omarchy; no Ubuntu e no Debian, é o apt.",
            &[
                ("pacman -Ss nome", "procurar"),
                ("sudo pacman -S nome", "instalar"),
                ("sudo pacman -Syu", "atualizar todos"),
            ],
        )
    });
    all.push(step(
        "Quando algo dá errado",
        "Ctrl C para o que está rodando. \"command not found\" quer dizer que o programa não está instalado, ou que o \
         nome está errado. \"No such file or directory\" é caminho errado: confira com pwd e ls. Se acabou de \
         instalar algo, feche o terminal e abra outro.",
        &[],
    ));
    all
}

pub fn claude() -> Vec<Step> {
    let install: &[_] = if MAC {
        &[
            ("brew install --cask claude-code", "instalar"),
            ("claude --version", "conferir"),
            ("brew upgrade --cask claude-code", "atualizar, depois"),
        ]
    } else {
        &[
            ("curl -fsSL https://claude.ai/install.sh | bash", "instalar"),
            ("claude --version", "conferir"),
            ("claude update", "atualizar, depois"),
        ]
    };
    let mut all = Vec::new();
    all.extend(brew());
    all.extend([
        step("Baixar", "Num terminal comum (Cmd Enter).", install),
        step(
            "Entrar na conta",
            "Precisa de um plano pago do Claude ou de uma conta da API. Na primeira vez ele abre o navegador: entre e volte.",
            &[
                ("claude auth login", "entrar"),
                ("claude auth status", "ver em que conta está"),
            ],
        ),
        step(
            "Abrir",
            "Cmd Shift C abre o Claude na pasta do projeto. Ou, num terminal, entre na pasta e chame. Na primeira vez \
             em cada pasta, ele pergunta se você confia nela.",
            &[
                ("claude", "conversa nova"),
                ("claude -c", "continuar a última"),
                ("claude -r", "escolher uma antiga"),
            ],
        ),
        step(
            "Pedir",
            "Escreva como falaria com uma pessoa: o que quer, onde e como saber que deu certo. Escreva @ para apontar um \
             arquivo. Ele pede licença antes de mexer: leia e responda. Esc interrompe, e Shift Tab troca o modo, \
             inclusive para um em que ele só planeja.",
            &[],
        ),
        step(
            "Comandos de dentro",
            "Estes são escritos na conversa, não no terminal.",
            &[
                ("/init", "criar o CLAUDE.md, com as regras do projeto"),
                ("/clear", "começar outro assunto"),
                ("/model", "trocar o modelo"),
                ("/usage", "quanto já usei"),
                ("/exit", "sair"),
            ],
        ),
        step(
            "Ver o que ele mudou",
            "Cmd R mostra as mudanças do Claude. Cmd G abre o Git, para guardar o que ficou bom.",
            &[],
        ),
    ]);
    all
}

pub fn gemini() -> Vec<Step> {
    let install: &[_] = if MAC {
        &[
            ("brew install --cask antigravity-cli", "instalar"),
            ("agy --version", "conferir"),
            ("brew upgrade --cask antigravity-cli", "atualizar, depois"),
        ]
    } else {
        &[
            (
                "curl -fsSL https://antigravity.google/cli/install.sh | bash",
                "instalar",
            ),
            ("agy --version", "conferir"),
            ("agy update", "atualizar, depois"),
        ]
    };
    let mut all = Vec::new();
    all.extend(brew());
    all.extend([
        step(
            "Baixar",
            "O Gemini do terminal se chama Antigravity CLI, e o comando é agy. Instale num terminal comum (Cmd Enter).",
            install,
        ),
        step(
            "Entrar na conta",
            "Use a sua conta do Google. O navegador abre para entrar; se ele der um código, cole no terminal.",
            &[("agy login", "entrar"), ("agy logout", "sair da conta")],
        ),
        step(
            "Abrir",
            "Cmd Shift G abre o Gemini na pasta do projeto. Ou, num terminal, entre na pasta e chame.",
            &[
                ("agy", "conversa nova"),
                ("agy -c", "continuar a última"),
            ],
        ),
        step(
            "Pedir",
            "Diga o que quer e onde. Ele pede licença antes de mexer: leia e responda. Esc interrompe, e Shift Enter \
             pula linha.",
            &[],
        ),
        step(
            "Comandos de dentro",
            "Estes são escritos na conversa, não no terminal.",
            &[
                ("/clear", "começar outro assunto"),
                ("/resume", "voltar a uma conversa"),
                ("/model", "trocar o modelo"),
                ("/usage", "quanto já usei"),
                ("/help", "todos os outros"),
            ],
        ),
    ]);
    all
}

pub fn gpt() -> Vec<Step> {
    let install: &[_] = if MAC {
        &[
            ("brew install --cask codex", "instalar"),
            ("codex --version", "conferir"),
            ("brew upgrade --cask codex", "atualizar, depois"),
        ]
    } else {
        &[
            ("npm install -g @openai/codex", "instalar (precisa do Node)"),
            ("codex --version", "conferir"),
        ]
    };
    let mut all = Vec::new();
    all.extend(brew());
    all.extend([
        step(
            "Baixar",
            "O GPT do terminal se chama Codex. Instale num terminal comum (Cmd Enter).",
            install,
        ),
        step(
            "Entrar na conta",
            "Use a sua conta do ChatGPT. O navegador abre para entrar; depois, volte ao terminal.",
            &[
                ("codex login", "entrar"),
                ("codex login status", "ver se entrou"),
                ("codex logout", "sair da conta"),
            ],
        ),
        step(
            "Abrir",
            "Cmd Shift O abre o GPT na pasta do projeto. Ou, num terminal, entre na pasta e chame.",
            &[
                ("codex", "conversa nova"),
                ("codex resume --last", "continuar a última"),
                ("codex resume", "escolher uma antiga"),
            ],
        ),
        step(
            "Pedir",
            "Diga o que quer e onde. Quando ele pedir licença para algo, leia antes de responder.",
            &[],
        ),
        step(
            "Comandos de dentro",
            "Estes são escritos na conversa, não no terminal. Só a / mostra todos.",
            &[
                ("/new", "começar outro assunto"),
                ("/model", "trocar o modelo"),
                ("/usage", "quanto já usei"),
            ],
        ),
    ]);
    all
}
