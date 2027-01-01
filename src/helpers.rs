//! Os subagentes que um agente chamou, lidos do que ele mesmo grava no disco. Nada de tela.
//!
//! - Claude: um gancho nosso conta em que conversa o terminal está (`note_talk`). Ao lado dela fica
//!   a pasta `subagents`, com um registro e uma ficha (`.meta.json`) para cada um.
//! - Gemini (Antigravity): o registro do terminal (`--log-file`) diz a conversa; nela aparecem os
//!   subagentes que foram criados, e cada um é outra conversa.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use serde_json::Value;

/// Como o gancho do Claude chama este programa, com o arquivo em que anotar.
pub const TALK: &str = "--conversa";

/// Só o fim do trabalho fica na memória, e cada fala tem um limite.
const MOST_LINES: usize = 300;
const MOST_TEXT: usize = 20_000;
/// Um subagente calado por mais tempo que isto não segura mais a resposta de quem o chamou.
const QUIET: Duration = Duration::from_secs(300);
/// Do resultado de uma ferramenta, só o começo.
const RESULT_LINES: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// O que foi pedido a ele.
    Asked,
    Said,
    /// O que entregou a quem o chamou: é a resposta, mesmo que ainda diga algo depois.
    Report,
    Tool,
    Result,
    Failed,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
}

/// Um subagente, como está agora.
#[derive(Clone, Debug)]
pub struct Seen {
    pub id: String,
    /// O subagente que o chamou. `None`: foi o próprio agente do terminal.
    pub parent: Option<String>,
    pub name: String,
    pub lines: Arc<Vec<Line>>,
    pub done: bool,
}

impl Seen {
    pub fn same(&self, other: &Self) -> bool {
        let text = Arc::ptr_eq(&self.lines, &other.lines);
        text && self.done == other.done && self.name == other.name && self.parent == other.parent
    }

    /// O que ele entregou ou, sem isso, a última coisa que disse.
    pub fn answer(&self) -> Option<&str> {
        let last = |kind| self.lines.iter().rev().find(|l| l.kind == kind);
        let said = last(Kind::Report).or_else(|| last(Kind::Said));
        said.map(|l| l.text.as_str())
    }
}

/// A vez do próprio agente do terminal: se está trabalhando, e o que respondeu.
#[derive(Clone, Debug, Default)]
pub struct Turn {
    /// A conversa dele já começou: dá para escrever nele.
    pub open: bool,
    pub busy: bool,
    /// Quantas respostas finais já deu.
    pub count: u64,
    pub answer: Option<Arc<str>>,
}

/// O que uma linha do registro diz da vez do agente.
#[derive(PartialEq, Debug)]
enum Step {
    Working,
    /// Acabou, com esta resposta.
    Said(String),
    /// Acabou sem resposta: a pessoa interrompeu, ou deu erro.
    Stopped,
}

/// O gancho do Claude: anota a conversa em que o terminal está, uma por linha.
pub fn note_talk(input: &str, file: &Path) -> Result<(), String> {
    let v: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let talk = v["transcript_path"]
        .as_str()
        .ok_or("o Claude não disse a conversa")?;
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(file)
        .map_err(|e| e.to_string())?;
    writeln!(file, "{talk}").map_err(|e| e.to_string())
}

/// Lê o que foi acrescentado a um arquivo desde a última vez, só linhas inteiras.
struct Tail {
    path: PathBuf,
    at: u64,
}

impl Tail {
    fn new(path: PathBuf) -> Self {
        Self { path, at: 0 }
    }

    fn more(&mut self) -> io::Result<String> {
        let mut file = File::open(&self.path)?;
        let size = file.metadata()?.len();
        if size < self.at {
            // foi refeito
            self.at = 0;
        }
        if size == self.at {
            return Ok(String::new());
        }
        file.seek(SeekFrom::Start(self.at))?;
        let mut new = Vec::new();
        file.read_to_end(&mut new)?;
        // a última linha pode estar sendo escrita agora
        let whole = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.at += whole as u64;
        Ok(String::from_utf8_lossy(&new[..whole]).into_owned())
    }
}

struct Record {
    id: String,
    parent: Option<String>,
    name: String,
    tail: Tail,
    lines: Arc<Vec<Line>>,
    done: bool,
    /// Claude: a ficha diz que acabou, mas a resposta pode ainda não estar gravada.
    finished: bool,
    /// Claude: o pedido que o criou, e os pedidos que ele fez. Juntos, dizem quem chamou quem.
    born_of: String,
    calls: HashSet<String>,
}

impl Record {
    fn new(id: String, name: String, parent: Option<String>, path: PathBuf) -> Self {
        Self {
            id,
            parent,
            name,
            tail: Tail::new(path),
            lines: Arc::default(),
            done: false,
            finished: false,
            born_of: String::new(),
            calls: HashSet::new(),
        }
    }

    fn push(&mut self, new: Vec<Line>) {
        if new.is_empty() {
            return;
        }
        let lines = Arc::make_mut(&mut self.lines);
        lines.extend(new);
        let extra = lines.len().saturating_sub(MOST_LINES);
        lines.drain(..extra);
    }
}

enum Source {
    /// O arquivo em que o gancho anota.
    Claude(Tail),
    /// O registro do terminal, e a pasta das conversas.
    Gemini(Tail, PathBuf),
}

/// Acompanha os subagentes de um terminal.
pub struct Watcher {
    source: Source,
    /// Trabalho de antes de o terminal abrir (uma conversa retomada) não aparece.
    since: SystemTime,
    /// As conversas em que o terminal já esteve: o `/clear` começa outra.
    talks: Vec<String>,
    /// As conversas dos terminais: dizem de quem é a vez e, no Gemini, quem ele chamou.
    mains: HashMap<String, Tail>,
    roles: HashMap<String, VecDeque<String>>,
    records: Vec<Record>,
    turn: Turn,
}

impl Watcher {
    pub fn claude(notes: PathBuf) -> Self {
        Self::new(Source::Claude(Tail::new(notes)))
    }

    pub fn gemini(log: PathBuf, brain: PathBuf) -> Self {
        Self::new(Source::Gemini(Tail::new(log), brain))
    }

    fn new(source: Source) -> Self {
        Self {
            source,
            since: SystemTime::now(),
            talks: Vec::new(),
            mains: HashMap::new(),
            roles: HashMap::new(),
            records: Vec::new(),
            turn: Turn::default(),
        }
    }

    /// Lê o que há de novo. Pode demorar um pouco: chame em segundo plano.
    pub fn look(&mut self) -> Vec<Seen> {
        let steps = match &self.source {
            Source::Claude(_) => self.look_claude(),
            Source::Gemini(..) => self.look_gemini(),
        };
        self.follow(steps);
        let seen = |r: &Record| Seen {
            id: r.id.clone(),
            parent: r.parent.clone(),
            name: r.name.clone(),
            lines: r.lines.clone(),
            done: r.done,
        };
        self.records.iter().map(seen).collect()
    }

    /// De quem é a vez, como estava na última olhada.
    pub fn turn(&self) -> Turn {
        self.turn.clone()
    }

    fn follow(&mut self, steps: Vec<Step>) {
        // o Antigravity só cria a conversa no primeiro pedido, então não dá para esperar por ela
        self.turn.open = !self.talks.is_empty() || matches!(self.source, Source::Gemini(..));
        let mut said = false;
        for step in steps {
            self.turn.busy = step == Step::Working;
            said = match step {
                Step::Said(text) => {
                    self.turn.answer = Some(text.into());
                    true
                }
                // voltou a trabalhar: aquela não era a resposta final
                Step::Working => false,
                Step::Stopped => said,
            };
        }
        // "estou esperando os subagentes" também não é
        let waiting = |r: &Record| {
            let time = std::fs::metadata(&r.tail.path).and_then(|m| m.modified());
            let quiet = time.ok().and_then(|t| t.elapsed().ok());
            !r.done && !r.finished && quiet.is_none_or(|q| q < QUIET)
        };
        if said && !self.records.iter().any(waiting) {
            self.turn.count += 1;
        }
    }

    /// O que há de novo numa conversa de terminal, e se é história de antes de ele abrir.
    fn main_news(&mut self, talk: &str, path: PathBuf) -> (String, bool) {
        let first = !self.mains.contains_key(talk);
        let born = std::fs::metadata(&path).and_then(|m| m.created());
        let old = first && born.is_ok_and(|t| t < self.since);
        let tail = self.mains.entry(talk.into());
        match tail.or_insert_with(|| Tail::new(path)).more() {
            Ok(text) => (text, old),
            Err(_) => {
                // ainda não existe: a próxima olhada é que será a primeira
                self.mains.remove(talk);
                (String::new(), false)
            }
        }
    }

    fn add_talk(&mut self, talk: &str) {
        let known = self.talks.iter().any(|t| t == talk);
        if !known && !self.records.iter().any(|r| r.id == talk) {
            self.talks.push(talk.into());
        }
    }

    fn fresh(&self, path: &Path) -> bool {
        let time = std::fs::metadata(path).and_then(|m| m.modified());
        time.is_ok_and(|t| t >= self.since)
    }

    // ----------------------------------------------------------- Claude

    fn look_claude(&mut self) -> Vec<Step> {
        let Source::Claude(notes) = &mut self.source else {
            return Vec::new();
        };
        for talk in notes.more().unwrap_or_default().lines() {
            self.add_talk(talk.trim());
        }
        let mut steps = Vec::new();
        for talk in self.talks.clone() {
            let (text, old) = self.main_news(&talk, PathBuf::from(&talk));
            if !old {
                steps.extend(parse(&text).iter().filter_map(claude_step));
            }
        }
        let mut new = Vec::new();
        for talk in &self.talks {
            let folder = Path::new(talk).with_extension("").join("subagents");
            for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = file.path();
                let name = file.file_name().to_string_lossy().into_owned();
                let Some(id) = name.strip_suffix(".jsonl") else {
                    continue;
                };
                if !self.records.iter().any(|r| r.id == id) && self.fresh(&path) {
                    let born = file.metadata().and_then(|m| m.created()).ok();
                    new.push((born, Record::new(id.into(), String::new(), None, path)));
                }
            }
        }
        // a pasta vem em qualquer ordem; na tela, é a de chegada
        new.sort_by(|a, b| (a.0, &a.1.id).cmp(&(b.0, &b.1.id)));
        self.records.extend(new.into_iter().map(|(_, r)| r));

        for r in &mut self.records {
            let before = r.finished;
            let card = r.tail.path.with_extension("meta.json");
            let card = std::fs::read(card).ok();
            // pode estar sendo escrita agora: fica para a próxima olhada
            if let Some(card) = card.and_then(|c| serde_json::from_slice::<Value>(&c).ok()) {
                let word = |k: &str| card[k].as_str().unwrap_or_default();
                let name = [word("description"), word("agentType")];
                let name = name.into_iter().find(|n| !n.is_empty());
                r.name = name.unwrap_or("subagente").into();
                r.born_of = word("toolUseId").into();
                r.finished = card["finished"] == true;
            } else if r.name.is_empty() {
                r.name = "subagente".into();
            }
            let news = r.tail.more().unwrap_or_default();
            // pronto só quando já tinha acabado na olhada anterior, e nada mais chegou
            r.done = before && r.finished && (r.done || news.is_empty());
            for line in news.lines() {
                if let Ok(v) = serde_json::from_str(line) {
                    let lines = claude_lines(&v, &mut r.calls);
                    r.push(lines);
                }
            }
        }
        let parents: Vec<_> = self
            .records
            .iter()
            .map(|r| {
                let by = |p: &&Record| !r.born_of.is_empty() && p.calls.contains(&r.born_of);
                self.records.iter().find(by).map(|p| p.id.clone())
            })
            .collect();
        for (r, parent) in self.records.iter_mut().zip(parents) {
            r.parent = parent;
        }
        steps
    }

    // ----------------------------------------------------------- Gemini

    fn look_gemini(&mut self) -> Vec<Step> {
        let Source::Gemini(log, brain) = &mut self.source else {
            return Vec::new();
        };
        let brain = brain.clone();
        for line in log.more().unwrap_or_default().lines() {
            if let Some(talk) = talk_in_log(line) {
                self.add_talk(talk);
            }
        }
        let mut turns = Vec::new();
        for talk in self.talks.clone() {
            let (text, old) = self.main_news(&talk, transcript(&brain, &talk));
            let steps: Vec<Value> = parse(&text);
            if !old {
                turns.extend(steps.iter().filter_map(gemini_step));
            }
            self.children(&talk, None, &steps, &brain);
        }
        // um subagente também pode chamar outros, que entram no fim da lista
        let mut i = 0;
        while i < self.records.len() {
            let text = self.records[i].tail.more().unwrap_or_default();
            let steps: Vec<Value> = parse(&text);
            let id = self.records[i].id.clone();
            self.children(&id, Some(&id), &steps, &brain);
            let r = &mut self.records[i];
            for v in &steps {
                let first = r.lines.is_empty();
                r.push(gemini_lines(v, first));
            }
            if let Some(last) = steps.last() {
                // falou e não pediu nenhuma ferramenta: acabou a vez dele
                let calls = last["tool_calls"].as_array();
                r.done = last["type"] == "PLANNER_RESPONSE"
                    && last["status"] == "DONE"
                    && calls.is_none_or(Vec::is_empty);
            }
            i += 1;
        }
        turns
    }

    /// Os subagentes criados nestes passos da conversa `talk`.
    fn children(&mut self, talk: &str, parent: Option<&str>, steps: &[Value], brain: &Path) {
        for v in steps {
            for call in v["tool_calls"].as_array().into_iter().flatten() {
                if call["name"] == "invoke_subagent" {
                    let roles = roles(&call["args"]);
                    self.roles.entry(talk.into()).or_default().extend(roles);
                }
            }
            if v["type"] != "GENERIC" {
                continue;
            }
            let text = v["content"].as_str().unwrap_or_default();
            // um arquivo lido também pode ter este texto, mas não uma conversa que exista
            let Some((_, made)) = text.split_once("Created the following subagent") else {
                continue;
            };
            for part in made.split("\"conversationId\":").skip(1) {
                let id = part.split('"').nth(1).unwrap_or_default();
                let name = self.roles.get_mut(talk).and_then(VecDeque::pop_front);
                let known = self.records.iter().any(|r| r.id == id);
                let path = transcript(brain, id);
                if known || !is_id(id) || !self.fresh(&path) {
                    continue;
                }
                let name = name.unwrap_or_else(|| "subagente".into());
                let parent = parent.map(String::from);
                self.records
                    .push(Record::new(id.into(), name, parent, path));
            }
        }
    }
}

fn parse(text: &str) -> Vec<Value> {
    let lines = text.lines();
    lines.filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn transcript(brain: &Path, talk: &str) -> PathBuf {
    brain
        .join(talk)
        .join(".system_generated/logs/transcript.jsonl")
}

fn is_id(text: &str) -> bool {
    text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// A conversa citada numa linha do registro do Antigravity.
fn talk_in_log(line: &str) -> Option<&str> {
    let marks = [
        "Created conversation ",
        "Forwarding user message to conversation ",
    ];
    let rest = marks.iter().find_map(|m| Some(line.split_once(m)?.1))?;
    rest.get(..36).filter(|id| is_id(id))
}

// --------------------------------------------------------- de quem é a vez

fn claude_step(v: &Value) -> Option<Step> {
    if v["isSidechain"] == true || v["isMeta"] == true && v["type"] == "user" {
        return None;
    }
    let content = &v["message"]["content"];
    let texts = || {
        let blocks = content.as_array().into_iter().flatten();
        let texts = blocks.filter_map(|b| b["text"].as_str());
        let all = texts.collect::<Vec<_>>().join("\n\n");
        content.as_str().map_or(all, String::from)
    };
    match v["type"].as_str()? {
        "user" => {
            let text = texts();
            match text.trim_start() {
                t if t.starts_with("[Request interrupted") => Some(Step::Stopped),
                // comandos como o `/clear` nem sempre têm resposta; se tiverem, ela mostra
                t if t.starts_with('<') => None,
                _ => Some(Step::Working),
            }
        }
        "assistant" if v["isApiErrorMessage"] == true => Some(Step::Stopped),
        "assistant" => match v["message"]["stop_reason"].as_str() {
            // o pensamento vem antes, numa linha só dele
            Some("end_turn") => Some(texts())
                .filter(|t| !t.trim().is_empty())
                .map(|t| Step::Said(clip(&t))),
            None | Some("tool_use" | "pause_turn") => Some(Step::Working),
            Some(_) => Some(Step::Stopped),
        },
        "system" if v["subtype"] == "turn_duration" => Some(Step::Stopped),
        _ => None,
    }
}

fn gemini_step(v: &Value) -> Option<Step> {
    match v["type"].as_str()? {
        "USER_INPUT" | "GENERIC" => Some(Step::Working),
        "PLANNER_RESPONSE" => {
            let calls = v["tool_calls"].as_array().is_some_and(|c| !c.is_empty());
            if calls || v["status"] != "DONE" {
                return Some(Step::Working);
            }
            let text = clip(v["content"].as_str().unwrap_or_default());
            Some(match text.is_empty() {
                true => Step::Stopped,
                false => Step::Said(text),
            })
        }
        _ => None,
    }
}

// -------------------------------------------------------- o que mostrar

fn clip(text: &str) -> String {
    let text = text.trim();
    let mut short: String = text.chars().take(MOST_TEXT).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    short
}

fn line(kind: Kind, text: &str) -> Option<Line> {
    let short = clip(text);
    (!short.is_empty()).then_some(Line { kind, text: short })
}

/// O começo do resultado de uma ferramenta.
fn result(text: &str, failed: bool) -> Option<Line> {
    let text = text.trim();
    let all = text.lines().count();
    let mut short: Vec<String> = text
        .lines()
        .take(RESULT_LINES)
        .map(|l| l.chars().take(200).collect())
        .collect();
    if all > RESULT_LINES {
        short.push(format!("… mais {} linhas", all - RESULT_LINES));
    }
    let kind = if failed { Kind::Failed } else { Kind::Result };
    line(kind, &short.join("\n"))
}

/// O que uma ferramenta vai fazer, numa linha: o primeiro destes campos que existir.
fn summary(name: &str, input: &Value, keys: &[&str]) -> Option<Line> {
    let what = keys.iter().find_map(|k| word(input, k));
    let what = what.unwrap_or_default();
    let what: String = what.lines().next().unwrap_or_default().into();
    let short: String = what.chars().take(160).collect();
    line(Kind::Tool, &format!("{name}  {short}"))
}

/// Um campo de texto. O Antigravity às vezes guarda o texto com aspas em volta.
fn word(input: &Value, key: &str) -> Option<String> {
    let text = input[key].as_str()?;
    let plain = serde_json::from_str::<String>(text).unwrap_or_else(|_| text.into());
    (!plain.is_empty()).then_some(plain)
}

fn claude_lines(v: &Value, calls: &mut HashSet<String>) -> Vec<Line> {
    let content = &v["message"]["content"];
    let from = v["type"].as_str().unwrap_or_default();
    if from == "user"
        && let Some(text) = content.as_str()
    {
        // recados automáticos vêm entre `<` e `>`
        let ours = v["isMeta"] == true || text.trim_start().starts_with('<');
        return line(Kind::Asked, text)
            .filter(|_| !ours)
            .into_iter()
            .collect();
    }
    let blocks = content.as_array().into_iter().flatten();
    let show = |b: &Value| match (from, b["type"].as_str()?) {
        ("assistant", "text") => line(Kind::Said, b["text"].as_str()?),
        ("assistant", "tool_use") => {
            calls.insert(b["id"].as_str().unwrap_or_default().into());
            let (name, input) = (b["name"].as_str()?, &b["input"]);
            if name == "SubagentHandback" {
                return line(Kind::Report, input["message"].as_str()?);
            }
            let keys = [
                "description",
                "command",
                "file_path",
                "notebook_path",
                "pattern",
                "query",
                "url",
                "prompt",
            ];
            summary(name, input, &keys)
        }
        ("user", "tool_result") => {
            let text = match &b["content"] {
                Value::String(s) => s.clone(),
                Value::Array(all) => {
                    let texts = all.iter().filter_map(|c| c["text"].as_str());
                    texts.collect::<Vec<_>>().join("\n")
                }
                _ => String::new(),
            };
            result(&text, b["is_error"] == true)
        }
        _ => None,
    };
    blocks.filter_map(show).collect()
}

/// `first`: o primeiro passo de um subagente é o pedido.
fn gemini_lines(v: &Value, first: bool) -> Vec<Line> {
    let text = v["content"].as_str().unwrap_or_default();
    let mut all = Vec::new();
    match v["type"].as_str().unwrap_or_default() {
        "USER_INPUT" | "SYSTEM_MESSAGE" if first => {
            let ask = text.split_once(" content=").map_or(text, |(_, ask)| ask);
            let ask = ask.split("</SYSTEM_MESSAGE>").next().unwrap_or_default();
            all.extend(line(Kind::Asked, ask));
        }
        "PLANNER_RESPONSE" => {
            all.extend(line(Kind::Said, text));
            for call in v["tool_calls"].as_array().into_iter().flatten() {
                let (name, args) = (call["name"].as_str().unwrap_or_default(), &call["args"]);
                all.extend(match name {
                    "send_message" => {
                        line(Kind::Report, &word(args, "Message").unwrap_or_default())
                    }
                    _ => {
                        let keys = ["toolSummary", "CommandLine", "Path", "query", "Role"];
                        summary(name, args, &keys)
                    }
                });
            }
        }
        "GENERIC" if !text.contains("\nMessage sent to ") => {
            let times =
                |l: &&str| !l.starts_with("Created At: ") && !l.starts_with("Completed At: ");
            let text: Vec<_> = text.lines().filter(times).collect();
            all.extend(result(&text.join("\n"), v["status"] == "ERROR"));
        }
        _ => {}
    }
    all
}

/// Os nomes dos subagentes pedidos numa chamada: um só, ou uma lista.
fn roles(args: &Value) -> Vec<String> {
    let name = |v: &Value| {
        let name = word(v, "Role").or_else(|| word(v, "TypeName"));
        name.unwrap_or_else(|| "subagente".into())
    };
    let list = match &args["Subagents"] {
        Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
        v => v.clone(),
    };
    match list.as_array() {
        Some(all) => all.iter().map(name).collect(),
        None => vec![name(args)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn add(path: &Path, lines: &[Value]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::options()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for l in lines {
            writeln!(file, "{l}").unwrap();
        }
    }

    fn texts(s: &Seen) -> Vec<(Kind, &str)> {
        s.lines.iter().map(|l| (l.kind, l.text.as_str())).collect()
    }

    #[test]
    fn subagentes_do_claude() {
        let dir = tempfile::tempdir().unwrap();
        let (notes, talk) = (dir.path().join("notas"), dir.path().join("abc.jsonl"));
        let sub = dir.path().join("abc/subagents");
        // de uma vez anterior: não aparece
        add(&sub.join("agent-velho.jsonl"), &[json!({})]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut w = Watcher::claude(notes.clone());
        assert!(w.look().is_empty());

        let told = json!({ "transcript_path": talk, "source": "startup" }).to_string();
        note_talk(&told, &notes).unwrap();
        note_talk(&told, &notes).unwrap();
        assert!(note_talk("{}", &notes).is_err());
        let one = sub.join("agent-1.jsonl");
        let say = |block: Value| json!({ "type": "assistant", "message": { "content": [block] } });
        add(
            &one,
            &[
                json!({ "type": "user", "message": { "content": "Conte os arquivos" } }),
                json!({ "type": "user", "isMeta": true, "message": { "content": "escondido" } }),
                json!({ "type": "api-request-blob", "message": { "content": [{ "type": "text", "text": "não" }] } }),
                say(
                    json!({ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ls\npwd" } }),
                ),
                json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "1\n2\n3\n4\n5\n6" }] } }),
            ],
        );
        let card = one.with_extension("meta.json");
        std::fs::write(&card, r#"{"description":"contar","toolUseId":"t0"}"#).unwrap();
        // metade de uma linha: espera o resto
        let half = say(json!({ "type": "text", "text": "São 6" })).to_string();
        let (a, b) = half.split_at(30);
        let mut file = File::options().append(true).open(&one).unwrap();
        write!(file, "{a}").unwrap();
        let seen = w.look();
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].name.as_str(), seen[0].done), ("contar", false));
        assert_eq!(
            texts(&seen[0]),
            [
                (Kind::Asked, "Conte os arquivos"),
                (Kind::Tool, "Bash  ls"),
                (Kind::Result, "1\n2\n3\n4\n… mais 2 linhas"),
            ]
        );
        assert!(w.look()[0].same(&seen[0]), "nada mudou");

        // o primeiro chamou outro, e terminou
        writeln!(file, "{b}").unwrap();
        add(&sub.join("agent-2.jsonl"), &[json!({})]);
        let other = sub.join("agent-2.meta.json");
        std::fs::write(other, r#"{"agentType":"Explore","toolUseId":"t1"}"#).unwrap();
        std::fs::write(&card, r#"{"description":"contar","finished":true}"#).unwrap();
        assert!(!w.look()[0].done, "a resposta pode estar chegando");
        // e chega mesmo: a entrega vale mais do que o que foi dito antes
        let give = json!({ "message": "seis arquivos" });
        add(
            &one,
            &[say(
                json!({ "type": "tool_use", "id": "t2", "name": "SubagentHandback", "input": give }),
            )],
        );
        assert!(!w.look()[0].done);
        let seen = w.look();
        assert_eq!(
            (seen[0].answer(), seen[0].done),
            (Some("seis arquivos"), true)
        );
        assert_eq!(seen[1].name, "Explore");
        assert_eq!(seen[1].parent.as_deref(), Some("agent-1"));
    }

    #[test]
    fn a_vez_do_claude() {
        let dir = tempfile::tempdir().unwrap();
        let (notes, talk) = (dir.path().join("notas"), dir.path().join("abc.jsonl"));
        let user = |text: &str| json!({ "type": "user", "message": { "content": text } });
        let says = |text: &str, why: &str| json!({ "type": "assistant", "message": { "stop_reason": why, "content": [{ "type": "text", "text": text }] } });
        // conversa retomada: o que já estava lá não conta
        add(&talk, &[user("antes"), says("velha", "end_turn")]);
        std::thread::sleep(Duration::from_millis(20));
        let mut w = Watcher::claude(notes.clone());
        w.look();
        assert!(!w.turn().open);
        let told = json!({ "transcript_path": talk }).to_string();
        note_talk(&told, &notes).unwrap();
        let mut turn = |lines: &[Value]| {
            add(&talk, lines);
            w.look();
            let t = w.turn();
            assert!(t.open);
            (t.busy, t.count, t.answer.as_deref().map(String::from))
        };
        let some = |t: &str| Some(t.to_string());
        assert_eq!(turn(&[]), (false, 0, None));
        assert_eq!(turn(&[user("oi")]), (true, 0, None));
        assert_eq!(turn(&[says("vou ver", "tool_use")]), (true, 0, None));
        assert_eq!(
            turn(&[says("pronto", "end_turn")]),
            (false, 1, some("pronto"))
        );
        assert_eq!(turn(&[]), (false, 1, some("pronto")));
        // interrompido: fica livre, sem resposta nova
        let stop = user("[Request interrupted by user]");
        assert_eq!(turn(&[user("mais"), stop]), (false, 1, some("pronto")));
        let clear = user("<command-name>/clear</command-name>");
        assert_eq!(turn(&[clear]), (false, 1, some("pronto")));
        // com um subagente trabalhando, "estou esperando" não é a resposta final
        let sub = dir.path().join("abc/subagents/agent-1.jsonl");
        add(&sub, &[json!({})]);
        assert_eq!(turn(&[says("esperando", "end_turn")]).1, 1);
        std::fs::write(sub.with_extension("meta.json"), r#"{"finished":true}"#).unwrap();
        assert_eq!(turn(&[says("tudo", "end_turn")]), (false, 2, some("tudo")));
    }

    #[test]
    fn a_vez_do_gemini() {
        let step = |v: Value| gemini_step(&v);
        let call = json!({ "type": "PLANNER_RESPONSE", "status": "DONE", "tool_calls": [{}] });
        let said = json!({ "type": "PLANNER_RESPONSE", "status": "DONE", "content": " oi " });
        assert_eq!(step(json!({ "type": "USER_INPUT" })), Some(Step::Working));
        assert_eq!(step(call), Some(Step::Working));
        assert_eq!(step(said), Some(Step::Said("oi".into())));
        assert_eq!(step(json!({ "type": "SYSTEM_MESSAGE" })), None);
    }

    /// Lê registros de verdade, que já existem, e mostra o que o painel mostraria:
    /// `CONVERSA=arquivo.jsonl` (Claude) ou `REGISTRO=arquivo.log` (Antigravity), com
    /// `cargo test -p latty registros_de_verdade -- --ignored --nocapture`
    #[test]
    #[ignore = "precisa dos registros de alguém"]
    fn registros_de_verdade() {
        let dir = tempfile::tempdir().unwrap();
        let mut all = Vec::new();
        if let Ok(talk) = std::env::var("CONVERSA") {
            let notes = dir.path().join("notas");
            std::fs::write(&notes, format!("{talk}\n")).unwrap();
            all.push(Watcher::claude(notes));
        }
        if let Ok(log) = std::env::var("REGISTRO") {
            let home = std::env::home_dir().unwrap();
            let brain = home.join(".gemini/antigravity-cli/brain");
            all.push(Watcher::gemini(log.into(), brain));
        }
        for mut w in all {
            w.since = SystemTime::UNIX_EPOCH;
            w.look();
            let seen = w.look();
            println!("{:?}", w.turn());
            assert!(!seen.is_empty(), "nenhum subagente");
            for s in seen {
                println!("{} (pronto: {}, de {:?})", s.name, s.done, s.parent);
                s.lines
                    .iter()
                    .for_each(|l| println!("  {:?}: {}", l.kind, l.text));
                assert!(s.done && s.answer().is_some());
            }
        }
    }

    #[test]
    fn subagentes_do_gemini() {
        let dir = tempfile::tempdir().unwrap();
        let (log, brain) = (dir.path().join("log"), dir.path().join("brain"));
        let id = |n: u32| format!("{n:08}-0000-4000-8000-000000000000");
        let mut w = Watcher::gemini(log.clone(), brain.clone());
        assert!(w.look().is_empty());
        let line = format!("I0101 server.go:1] Created conversation {} (x)\n", id(1));
        std::fs::write(&log, line).unwrap();
        let made = format!(
            "Created At: x\nCreated the following subagent:\n{{\n  \"conversationId\": \"{}\" }}",
            id(2)
        );
        add(
            &transcript(&brain, &id(2)),
            &[
                json!({ "type": "SYSTEM_MESSAGE", "content": "<SYSTEM_MESSAGE>\n[Message] sender=x content=Liste a pasta\n</SYSTEM_MESSAGE>" }),
                json!({ "type": "PLANNER_RESPONSE", "status": "DONE", "tool_calls": [{ "name": "run_command", "args": { "CommandLine": "\"ls -la\"" } }] }),
                json!({ "type": "GENERIC", "status": "DONE", "content": "Created At: 1\nCompleted At: 2\ntotal 0" }),
            ],
        );
        add(
            &transcript(&brain, &id(1)),
            &[
                json!({ "type": "PLANNER_RESPONSE", "tool_calls": [{ "name": "invoke_subagent", "args": { "Role": "\"contar\"", "TypeName": "\"research\"" } }] }),
                json!({ "type": "GENERIC", "content": made }),
            ],
        );
        let seen = w.look();
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].name.as_str(), seen[0].done), ("contar", false));
        assert_eq!(
            texts(&seen[0]),
            [
                (Kind::Asked, "Liste a pasta"),
                (Kind::Tool, "run_command  ls -la"),
                (Kind::Result, "total 0"),
            ]
        );
        add(
            &transcript(&brain, &id(2)),
            &[json!({ "type": "PLANNER_RESPONSE", "status": "DONE", "content": "Nenhum" })],
        );
        let seen = w.look();
        assert_eq!((seen[0].answer(), seen[0].done), (Some("Nenhum"), true));
        // "já avisei" depois da entrega não é a resposta
        let give = json!([{ "name": "send_message", "args": { "Message": "\"0 arquivos\"" } }]);
        add(
            &transcript(&brain, &id(2)),
            &[
                json!({ "type": "PLANNER_RESPONSE", "status": "DONE", "tool_calls": give }),
                json!({ "type": "PLANNER_RESPONSE", "status": "DONE", "content": "Avisei" }),
            ],
        );
        assert_eq!(w.look()[0].answer(), Some("0 arquivos"));
        // vários numa chamada só
        let many = json!({ "Subagents": "[{\"Role\":\"a\"},{\"TypeName\":\"b\"}]" });
        assert_eq!(roles(&many), ["a", "b"]);
    }
}
