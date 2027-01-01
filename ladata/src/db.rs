//! O motor: um DuckDB por tabela aberta. Lê do disco só o pedaço de que precisa, usa todos
//! os núcleos e, se faltar memória, usa o disco. Aqui fica só a ligação com ele.

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use duckdb::{Connection, InterruptHandle, Params, Row, progress::ProgressHandle};

/// Quanto o motor pode usar de memória antes de passar a usar o disco.
const MEMORY: &str = "2GB";

pub const STOPPED: &str = "interrompido";

#[derive(Default)]
struct Inner {
    stopped: AtomicBool,
    running: OnceLock<(Arc<InterruptHandle>, ProgressHandle)>,
}

/// Para interromper um trabalho de outro lugar, e saber quanto já andou.
#[derive(Clone, Default)]
pub struct Control(Arc<Inner>);

impl Control {
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Relaxed);
        if let Some((interrupt, _)) = self.0.running.get() {
            interrupt.interrupt();
        }
    }

    pub fn stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Relaxed)
    }

    /// De 0 a 100.
    pub fn percent(&self) -> Option<u32> {
        let (_, progress) = self.0.running.get()?;
        let p = progress.query_progress().percentage()?;
        (p > 0.0).then_some(p.min(99.0) as u32)
    }
}

/// Interrompe o trabalho quando quem o pediu desiste dele.
pub struct Guard(pub Control);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.stop();
    }
}

pub struct Db(Mutex<Connection>);

/// Uma ligação com a tabela, para um trabalho só.
pub struct Link {
    conn: Connection,
    control: Control,
}

impl Db {
    pub fn new() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(say)?;
        // sobra um núcleo para a tela
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let threads = threads.saturating_sub(1).max(1);
        let temp = quote(&std::env::temp_dir().join("ladata").to_string_lossy());
        conn.execute_batch(&format!(
            "SET threads = {threads}; SET memory_limit = '{MEMORY}'; SET temp_directory = {temp};"
        ))
        .map_err(say)?;
        Ok(Self(Mutex::new(conn)))
    }

    /// Grava um banco vazio no disco.
    pub fn create(path: &std::path::Path) -> Result<(), String> {
        let conn = Connection::open(path).map_err(say)?;
        conn.execute_batch("CHECKPOINT").map_err(say)
    }

    /// O mesmo motor, com as mesmas tabelas.
    pub fn share(&self) -> Result<Self, String> {
        let conn = self.0.lock().map_err(|e| e.to_string())?;
        Ok(Self(Mutex::new(conn.try_clone().map_err(say)?)))
    }

    pub fn link(&self, control: &Control) -> Result<Link, String> {
        let conn = self.0.lock().map_err(|e| e.to_string())?;
        let conn = conn.try_clone().map_err(say)?;
        conn.set_query_progress_tracking(true).map_err(say)?;
        let handles = (conn.interrupt_handle(), conn.progress_handle());
        control.0.running.set(handles).ok();
        Ok(Link {
            conn,
            control: control.clone(),
        })
    }
}

impl Link {
    /// A mesma ligação, para outro trabalho.
    pub fn under(self, control: &Control) -> Self {
        let handles = (self.conn.interrupt_handle(), self.conn.progress_handle());
        control.0.running.set(handles).ok();
        Self {
            conn: self.conn,
            control: control.clone(),
        }
    }

    /// Roda um comando e diz quantas linhas mudaram.
    pub fn change(&self, sql: &str) -> Result<usize, String> {
        self.check()?;
        self.conn.execute(sql, []).map_err(say)
    }

    /// Desfaz o que um `BEGIN` deixou aberto. Diz se havia algo.
    pub fn undo(&self) -> bool {
        // fora de um BEGIN, o motor responde com um erro (e a biblioteca não sabe dizer antes)
        self.conn.execute_batch("ROLLBACK").is_ok()
    }

    fn check(&self) -> Result<(), String> {
        match self.control.stopped() {
            true => Err(STOPPED.into()),
            false => Ok(()),
        }
    }

    pub fn run(&self, sql: &str) -> Result<(), String> {
        self.check()?;
        self.conn.execute_batch(sql).map_err(say)
    }

    pub fn all<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row) -> duckdb::Result<T>,
    ) -> Result<Vec<T>, String> {
        self.check()?;
        let mut q = self.conn.prepare(sql).map_err(say)?;
        let rows = q.query_map(params, read).map_err(say)?;
        rows.collect::<Result<_, _>>().map_err(say)
    }

    pub fn one<T>(
        &self,
        sql: &str,
        read: impl FnMut(&Row) -> duckdb::Result<T>,
    ) -> Result<T, String> {
        let first = self.all(sql, [], read)?.into_iter().next();
        first.ok_or_else(|| "sem resposta".into())
    }
}

/// A primeira linha do erro, que é a que diz alguma coisa.
fn say(e: duckdb::Error) -> String {
    let text = e.to_string();
    text.lines().next().unwrap_or_default().into()
}

/// Um texto dentro de um comando.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\0', "").replace('\'', "''"))
}

/// O nome de uma coluna ou tabela dentro de um comando.
pub fn name(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}
