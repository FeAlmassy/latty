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

pub fn code() -> Vec<Step> {
    let helpers: &[_] = if MAC {
        &[
            ("rustup component add rust-analyzer", "Rust"),
            ("brew install ty ruff", "Python"),
            ("xcode-select --install", "C e C++"),
        ]
    } else {
        &[
            ("sudo pacman -S rust-analyzer", "Rust"),
            ("sudo pacman -S ty ruff", "Python"),
            ("sudo pacman -S clang", "C e C++"),
        ]
    };
    vec![
        step(
            "Abrir um arquivo",
            "Cmd P procura pelo nome: bastam pedaços dele, sem acentos. Cmd T procura um texto em todos os arquivos do \
             projeto. Ou, num terminal:",
            &[("lacode arquivo.py", "abre, ou começa um novo")],
        ),
        step(
            "Escrever e salvar",
            "É só digitar: não há modos. Copiar, colar e desfazer são os de sempre. Cmd S salva e arruma a formatação. \
             Cmd Shift F busca no arquivo.",
            &[],
        ),
        step(
            "Rodar",
            "F5 salva e roda o arquivo num terminal ao lado; Enter fecha quando terminar. Serve para Python, Rust, C, \
             C++, shell, JavaScript, Go e Lua, se a linguagem estiver instalada. Num arquivo .md, o F5 mostra o texto \
             formatado. No Mac, as teclas F podem precisar do fn junto.",
            &[],
        ),
        step(
            "Ligar a ajuda no código",
            "Com o programa da linguagem instalado, aparecem sugestões enquanto você digita (↑ ↓ escolhem, Enter aceita) \
             e os erros ficam sublinhados. Instale só os das linguagens que usa.",
            helpers,
        ),
        step(
            "Achar e consertar erros",
            "F8 vai ao próximo erro, e a barra de baixo explica. Cmd . mostra os consertos sugeridos. F1 explica o nome \
             no cursor.",
            &[],
        ),
        step(
            "Passear pelo código",
            "F12 leva aonde o nome foi criado, e Cmd B volta. Shift F12 mostra onde ele é usado. F2 muda o nome em todo \
             o projeto.",
            &[],
        ),
        step(
            "Ver o que mudou",
            "As marcas ao lado da linha comparam com o último commit: verde é linha nova, amarelo é mudada e vermelho é \
             apagada. F7 vai à próxima. F6 mostra como era: ali, Enter traz de volta só aquele trecho e Esc fecha.",
            &[],
        ),
    ]
}

pub fn walk() -> Vec<Step> {
    let select = if MAC { "Option" } else { "Ctrl" };
    vec![
        step(
            "A ideia",
            "No editor, segure o Shift e as letras da mão esquerda passam a andar pelo texto, sem ir até as setas nem ao \
             mouse. Soltou, voltam a escrever. Maiúsculas ficam com o Caps Lock. Aqui estão as teclas que já vêm no \
             latty; se você mudou alguma, a lista de atalhos desta aba mostra a sua.",
            &[],
        ),
        step(
            "Andar",
            "Com o Shift segurado: W sobe, S desce, A vai para a esquerda e D para a direita. Q e E pulam de palavra em \
             palavra. ↑ vai ao começo da linha, e ↓ ao fim.",
            &[],
        ),
        step(
            "Selecionar",
            &format!(
                "Segure também o {select}: as mesmas letras vão selecionando o texto por onde passam."
            ),
            &[],
        ),
        step(
            "Mexer na linha inteira",
            "Com o Shift: R leva a linha para cima e F para baixo. C duplica, e X apaga.",
            &[],
        ),
        step(
            "Mudar vários iguais de uma vez",
            "Ponha o cursor numa palavra e aperte Shift V algumas vezes: cada uma seleciona a próxima igual. O que você \
             digitar muda todas juntas.",
            &[],
        ),
        step(
            "Pular para um lugar da tela",
            "Shift G, e digite as primeiras letras do lugar aonde quer ir. Aparece uma letra laranja em cada um: aperte a \
             dele. Esc desiste.",
            &[],
        ),
        step(
            "Trocar as teclas",
            "Ficam na parte [andar] das preferências. Se ela não existir, copie do config.exemplo.toml, na página do \
             latty no GitHub, para o fim do arquivo, e tire o # do [andar] e das teclas que mudar. Depois, feche e abra \
             o latty.",
            &[(
                "lacode ~/.config/latty/config.toml",
                "abrir as preferências",
            )],
        ),
    ]
}

pub fn general() -> Vec<Step> {
    vec![
        step(
            "O que é um tile",
            "Cada quadro da janela: um terminal, um arquivo, o Git, as notas. Eles ficam lado a lado, e o teclado está \
             sempre em um só. A barra de baixo diz em qual.",
            &[],
        ),
        step(
            "Abrir",
            "Cmd Enter abre um terminal ao lado, e Cmd Shift Enter, embaixo. Cmd E é o explorador de arquivos, Cmd G o \
             Git e Cmd N as notas: o mesmo atalho mostra, leva o teclado até lá e esconde.",
            &[],
        ),
        step(
            "Andar e arrumar",
            "Cmd com as setas muda de tile. Cmd Shift com as setas leva o tile junto. Cmd = alarga, Cmd - estreita e \
             Cmd 0 volta ao normal. Cmd F põe um em tela cheia, e de novo volta. Cmd W fecha.",
            &[],
        ),
        step(
            "Achar as coisas",
            "Cmd P procura um arquivo pelo nome, e Cmd T um texto no projeto. Esqueceu um atalho? Cmd Shift P lista tudo \
             que o latty faz: escreva o que quer. Cmd J mostra só o que dá para fazer no tile em uso.",
            &[],
        ),
        step(
            "Deixar do seu jeito",
            "Cmd , abre o menu iniciar. Lá ficam o tema, a transparência, a letra e os avisos. Tab troca de aba.",
            &[],
        ),
        step(
            "Voltar de onde parou",
            "Ao abrir o latty, aperte r: voltam os tiles, as pastas e os arquivos da última vez. Programas que estavam \
             rodando não voltam.",
            &[],
        ),
        step(
            "Praticar",
            "Há um tutorial que pede um atalho por vez e espera você usar: letra u na tela de início, ou Cmd , e depois u.",
            &[],
        ),
    ]
}

pub fn explorer() -> Vec<Step> {
    vec![
        step(
            "Abrir",
            "Cmd E mostra o explorador, leva o teclado até ele e esconde. Ou, num terminal, já na pasta em que você está:",
            &[("lacode .", "abrir nesta pasta")],
        ),
        step(
            "Andar",
            "↑ ↓ escolhem, Enter abre a pasta ou o arquivo, e ← fecha a pasta. O ponto mostra e esconde os arquivos \
             ocultos, como o .gitignore.",
            &[],
        ),
        step(
            "Criar, renomear e apagar",
            "a cria um arquivo; termine o nome com / para criar uma pasta. r muda o nome. d manda para a Lixeira, de onde \
             dá para trazer de volta.",
            &[],
        ),
        step(
            "Escolher a pasta do projeto",
            "É a que tem o nome em negrito. As buscas e o Git olham para ela. Vá até outra pasta e aperte Shift C para \
             trocar; - passa para a de cima.",
            &[],
        ),
        step(
            "Abrir um terminal ali",
            "Com a pasta escolhida, t abre um terminal já dentro dela.",
            &[],
        ),
        step(
            "As pastas laranja",
            "Pasta laranja com um galho é um repositório git: o histórico dela está guardado. A aba Git deste menu ensina \
             a criar um.",
            &[],
        ),
    ]
}

pub fn notebook() -> Vec<Step> {
    let python: &[_] = if MAC {
        &[
            ("python3 --version", "ver se já tem"),
            ("brew install python", "instalar"),
        ]
    } else {
        &[
            ("python3 --version", "ver se já tem"),
            ("sudo pacman -S python", "instalar"),
        ]
    };
    let option = if MAC { "Option" } else { "Alt" };
    vec![
        step(
            "O que é",
            "Um arquivo .ipynb: pedaços de código Python, as células, com o resultado embaixo de cada um. Bom para contas, \
             tabelas e gráficos. Não precisa instalar o Jupyter.",
            &[],
        ),
        step("Ter o Python", "", python),
        step(
            "Preparar a pasta",
            "Um ambiente é um Python só deste projeto, para o que você instalar não atrapalhar os outros. No terminal, na \
             pasta do projeto:",
            &[("python3 -m venv .venv", "criar o ambiente")],
        ),
        step(
            "Criar um notebook",
            "No explorador (Cmd E), aperte a e dê um nome que termine em .ipynb. A barra de baixo diz qual Python ele usa. \
             Se criou o ambiente com o notebook já aberto, aperte 0 0 para reiniciar.",
            &[],
        ),
        step(
            "Escrever e rodar",
            "Enter entra na célula, e Esc sai dela. Shift Enter roda e vai para a próxima; Ctrl Enter roda e fica. F5 roda \
             tudo e para no primeiro erro.",
            &[],
        ),
        step(
            "Instalar pacotes",
            "Escreva numa célula e rode. Depois, é só usar com import.",
            &[("%pip install pandas matplotlib", "tabelas e gráficos")],
        ),
        step(
            "Arrumar as células",
            &format!(
                "Fora da célula: a cria acima e b abaixo; d d apaga e z traz de volta; m vira texto e y volta a ser código; \
                 {option} ↑ ↓ muda de lugar."
            ),
            &[],
        ),
        step(
            "Quando trava",
            "i i para o que está rodando. 0 0 reinicia o Python: as variáveis somem, então rode tudo de novo com F5.",
            &[],
        ),
    ]
}

pub fn notes() -> Vec<Step> {
    vec![
        step(
            "Abrir",
            "Cmd N mostra as notas ao lado do que você faz, e esconde. Volta sempre na nota em que você estava. Cmd Shift N \
             começa uma nova de qualquer lugar.",
            &[],
        ),
        step(
            "Escrever",
            "Na lista, n cria uma nota e Enter escreve na escolhida. A primeira linha é o título. Ela se salva sozinha. Esc \
             volta à lista.",
            &[],
        ),
        step(
            "Fazer uma lista de tarefas",
            "Escreva a tarefa e aperte Cmd D: a linha ganha uma caixinha. De novo, fica feita. Enter continua a lista, e \
             Enter num item vazio acaba com ela.",
            &[],
        ),
        step(
            "Achar e apagar",
            "Na lista, / busca em todas as notas, sem ligar para acentos. d manda a nota para a Lixeira, e pergunta antes.",
            &[],
        ),
        step(
            "Usar com o Claude",
            "Cada nota é um arquivo de texto na pasta Notas, com o título no nome. Peça ao Claude, por exemplo: siga a nota \
             ~/Notas/Login.md e marque o que fizer. As marcas aparecem sozinhas aqui.",
            &[("ls ~/Notas", "ver os arquivos")],
        ),
    ]
}

pub fn pdf() -> Vec<Step> {
    vec![
        step(
            "Abrir um PDF",
            "Escolha no explorador (Cmd E), procure com Cmd P, ou chame num terminal. Ele volta sempre na página em que \
             você parou.",
            &[("lapdf livro.pdf", "abrir")],
        ),
        step(
            "Ler",
            "Espaço desce uma tela, e Shift espaço sobe. ← → passam a página. = e - mudam o tamanho, e 0 volta ao normal.",
            &[],
        ),
        step(
            "Ir para uma página",
            "Digite o número e aperte Enter. É o número da folha no arquivo, que pode ser diferente do impresso no livro.",
            &[],
        ),
        step(
            "Marcar páginas",
            "m marca a página, e de novo desmarca. n vai à próxima marcada, e b à anterior.",
            &[],
        ),
        step(
            "Ver só as marcadas",
            "v mostra só elas, e de novo o livro todo. Ali, Enter abre a página no livro, e Esc volta para onde você estava \
             lendo.",
            &[],
        ),
        step(
            "O que ainda não faz",
            "Não busca texto, não copia, não segue links e não abre PDF com senha. O arquivo nunca é alterado: as marcas \
             ficam guardadas à parte.",
            &[],
        ),
    ]
}

pub fn reading() -> Vec<Step> {
    vec![
        step(
            "O que é",
            "Arquivos .md são textos com marcas simples para título, lista e negrito. O modo leitura mostra o texto já \
             formatado, e nenhuma tecla escreve.",
            &[],
        ),
        step(
            "Entrar e sair",
            "Abra um arquivo .md e aperte F5. F5 de novo, ou Esc, volta a escrever.",
            &[("lacode README.md", "abrir um, no terminal")],
        ),
        step(
            "Ler",
            "↑ ↓ rolam, espaço passa a página e Shift espaço volta. Home e End vão às pontas. Um clique num link abre, e \
             Cmd B volta.",
            &[],
        ),
        step(
            "Escrever um",
            "Estas são as marcas mais usadas. Escreva no editor e veja com F5.",
            &[
                ("# Título", "título; com ##, um menor"),
                ("**negrito**", "negrito"),
                ("- item", "lista"),
                ("- [ ] tarefa", "tarefa; com [x], feita"),
                ("[nome](https://exemplo.com)", "link"),
            ],
        ),
        step(
            "Acompanhar o Claude",
            "Se o Claude mudar o arquivo enquanto você lê, o texto se atualiza sozinho.",
            &[],
        ),
    ]
}

pub fn pictures() -> Vec<Step> {
    vec![
        step(
            "Abrir uma imagem",
            "Escolha no explorador (Cmd E), procure com Cmd P, ou chame num terminal. Abre PNG, JPG, GIF, WebP, SVG e \
             outras; no Mac, também as fotos do iPhone (HEIC).",
            &[("lapdf foto.png", "abrir")],
        ),
        step(
            "Ver a pasta toda",
            "→ passa para a próxima imagem da pasta, e ← volta. Home e End vão à primeira e à última.",
            &[],
        ),
        step(
            "Ver de perto",
            "= aumenta e - diminui. 1 mostra o tamanho real, e 0 volta a caber no tile. Com zoom, ↑ ↓ e Shift ← → andam na \
             imagem.",
            &[],
        ),
        step(
            "Levar para outro lugar",
            "Cmd C copia a imagem, para colar em outro programa. Para mostrar uma ao Claude, arraste o arquivo até o \
             terminal dele e escreva o pedido.",
            &[],
        ),
        step(
            "Mexer num SVG",
            "SVG é um desenho escrito em texto: t abre esse texto no editor. As outras imagens são só para ver.",
            &[],
        ),
    ]
}

pub fn tables() -> Vec<Step> {
    vec![
        step(
            "Abrir uma tabela",
            "Escolha no explorador (Cmd E), procure com Cmd P, ou chame num terminal. Abre CSV, Excel, Parquet e bancos \
             SQLite e DuckDB. Só mostra: nunca muda o arquivo.",
            &[("ladata vendas.csv", "abrir")],
        ),
        step(
            "Andar",
            "As setas andam pelas células. Home e End vão à primeira e à última linha. Enter mostra a linha inteira. Numa \
             planilha com várias abas, a passa para a próxima.",
            &[],
        ),
        step(
            "Filtrar",
            "Aperte / e escreva o que procura. Troque os nomes pelos das suas colunas. Esc tira o filtro.",
            &[
                ("recife", "em qualquer coluna"),
                ("idade > 30", "maior que"),
                ("cidade = Recife", "igual"),
                ("nome : silva", "contém"),
                ("idade > 30 e cidade = Recife", "os dois juntos"),
            ],
        ),
        step(
            "Filtrar sem escrever",
            "Ponha o cursor numa célula e aperte espaço: ficam só as linhas com aquele mesmo valor.",
            &[],
        ),
        step(
            "Ordenar e resumir",
            "o ordena pela coluna do cursor; de novo, inverte. g mostra o gráfico e o resumo dela, só com as linhas \
             filtradas.",
            &[],
        ),
        step(
            "Mudar os dados",
            "Num CSV, t abre como texto, para editar. Para contas e perguntas mais difíceis, s abre o SQL já nesta tabela: \
             a aba SQL deste menu ensina.",
            &[],
        ),
    ]
}

pub fn sql() -> Vec<Step> {
    vec![
        step(
            "O que é",
            "SQL é a língua de fazer perguntas a tabelas, como: qual o total por cidade? Não precisa saber para começar.",
            &[],
        ),
        step(
            "Começar por uma tabela",
            "Abra uma planilha ou um banco e aperte s. O comando que mostra a tabela já vem escrito, e o resultado aparece \
             embaixo.",
            &[("ladata vendas.csv", "abrir uma, no terminal")],
        ),
        step(
            "Usar um exemplo",
            "F4 lista exemplos prontos, já com as suas colunas. Escolha um: ele entra no fim do arquivo e roda. Mude alguma \
             coisa e aperte F5 para rodar de novo.",
            &[],
        ),
        step(
            "Escrever o seu",
            "F3 mostra as tabelas e colunas que existem. As planilhas da mesma pasta já são tabelas: Vendas 2026.csv se \
             chama vendas_2026. Troque os nomes destes pelos seus:",
            &[
                ("SELECT * FROM vendas LIMIT 20;", "ver as 20 primeiras"),
                (
                    "SELECT * FROM vendas WHERE valor > 100;",
                    "só algumas linhas",
                ),
                (
                    "SELECT cidade, sum(valor) FROM vendas GROUP BY cidade;",
                    "somar por cidade",
                ),
                (
                    "SELECT * FROM vendas ORDER BY valor DESC;",
                    "do maior para o menor",
                ),
            ],
        ),
        step(
            "Usar o resultado",
            "Esc leva ao resultado, e s volta ao comando. Ele é uma tabela como as outras: dá para filtrar, ordenar e ver o \
             gráfico. F6 guarda como CSV, e Cmd S salva os comandos.",
            &[],
        ),
        step(
            "Mudar um banco, com cuidado",
            "F2 escolhe o banco. Ele abre protegido, só para leitura. F9 libera mudanças até você fechar o tile, e guarda \
             uma cópia antes. Sem banco escolhido, nada do que você cria fica guardado: é bom para treinar.",
            &[],
        ),
    ]
}

#[cfg(test)]
mod tests {
    /// Todo passo tem o que dizer, e as linhas do código não deixaram espaços sobrando.
    #[test]
    fn passos_completos() {
        let all = [
            super::git(),
            super::terminal(),
            super::claude(),
            super::gemini(),
            super::gpt(),
            super::code(),
            super::walk(),
            super::general(),
            super::explorer(),
            super::notebook(),
            super::notes(),
            super::pdf(),
            super::reading(),
            super::pictures(),
            super::tables(),
            super::sql(),
        ];
        for step in all.iter().flatten() {
            assert!(
                !step.text.is_empty() || !step.commands.is_empty(),
                "{}",
                step.title
            );
            assert!(!step.text.contains("  "), "{}", step.text);
        }
    }
}
