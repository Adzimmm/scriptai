//! The Agent: the panel and brain the family of apps shares (`adzim-agent`), and this app as its MCP server.
//!
//! The brain starts `ScriptAI --mcp`, a second copy of this program without a window. It passes each message on to the
//! open window over a local connection, whose port and password are in the Agent's folder (connection.json).

use egui::Context;
use sa_session::{Agent, Session, agent_tools};
use serde_json::{Value, json};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Result, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::time::Duration;

const FILE: &str = "connection.json";

/// One tool to run, and where its answer goes.
type Ask = (String, Value, SyncSender<std::result::Result<Value, String>>);

pub struct Link {
    asks: Receiver<Ask>,
    pub agent: Agent,
    /// Held while this window has the Agent's folder.
    _lock: Option<std::fs::File>,
}

impl Link {
    /// `None` when the connection could not be opened: the app then has no Agent.
    pub fn open(home: &Path, ctx: &Context) -> Option<Link> {
        let made = Self::start(home, ctx);
        made.inspect_err(|e| log::error!("agent: {e}")).ok()
    }

    fn start(home: &Path, ctx: &Context) -> Result<Link> {
        // each window has its own chat: the first the lasting one, others one that goes with them
        let first = home.join("agent");
        std::fs::create_dir_all(&first)?;
        let lock = std::fs::File::create(first.join("lock"))?;
        let (dir, lock) = match lock.try_lock() {
            Ok(()) => (first, Some(lock)),
            Err(_) => (home.join("agent-windows").join(std::process::id().to_string()), None),
        };
        std::fs::create_dir_all(&dir)?;
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let password = password();
        let about = json!({"port": listener.local_addr()?.port(), "password": password}).to_string();
        write_private(&dir.join(FILE), &about)?;
        let (tx, asks) = channel::<Ask>();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            for c in listener.incoming().flatten() {
                let (tx, wake, password) = (tx.clone(), wake.clone(), password.clone());
                std::thread::spawn(move || {
                    let _ = serve(c, &password, |name, args| {
                        let (answer, got) = sync_channel(1);
                        let gone = || "ScriptAI is closing.".to_owned();
                        tx.send((name, args, answer)).map_err(|_| gone())?;
                        wake.request_repaint();
                        // a dialog of the system may hold the window for a while
                        got.recv_timeout(Duration::from_secs(120)).map_err(|_| "ScriptAI is busy.".to_owned())?
                    });
                });
            }
        });
        adzim_agent::set_host(adzim_agent::Host {
            dir,
            cli: std::env::current_exe()?,
            out: sa_file::documents(),
            path: sa_ai::search_path(),
        });
        Ok(Link { asks, agent: Agent::default(), _lock: lock })
    }

    /// Run what the Agent asked for since the last frame.
    pub fn tick(&mut self, mut script: Option<&mut Session>) {
        while let Ok((tool, args, answer)) = self.asks.try_recv() {
            let r = match script.as_deref_mut() {
                Some(s) => self.agent.call(s, &tool, &args),
                None => Err("No script is open. Ask the writer to open one or start a new one.".into()),
            };
            let _ = answer.send(r);
        }
    }
}

/// Not to be guessed: the hasher's keys come from the system's own random numbers.
fn password() -> String {
    (0..4).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
}

fn write_private(path: &Path, text: &str) -> Result<()> {
    let _ = std::fs::remove_file(path);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(text.as_bytes())
}

/// One connection: the password, then a JSON-RPC message on each line.
fn serve(
    c: TcpStream,
    password: &str,
    run: impl Fn(String, Value) -> std::result::Result<Value, String>,
) -> Result<()> {
    let mut out = c.try_clone()?;
    let mut lines = BufReader::new(c).lines();
    if lines.next().transpose()?.as_deref() != Some(password) {
        return Ok(());
    }
    for line in lines {
        if let Some(a) = reply(&line?, &run) {
            out.write_all(format!("{a}\n").as_bytes())?;
        }
    }
    Ok(())
}

fn reply(line: &str, run: &impl Fn(String, Value) -> std::result::Result<Value, String>) -> Option<Value> {
    let m: Value = serde_json::from_str(line).ok()?;
    // without an id it is news, not a question
    let id = m.get("id")?.clone();
    let p = &m["params"];
    let result = match m["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "ScriptAI", "version": env!("CARGO_PKG_VERSION")},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": agent_tools()}),
        "tools/call" => {
            let (text, bad) = match run(p["name"].as_str().unwrap_or_default().into(), p["arguments"].clone()) {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": bad})
        }
        _ => {
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Unknown method"}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// `ScriptAI --mcp`: between the brain (stdin, stdout) and the open window.
pub fn mcp() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("ADZIM_DIR").unwrap_or_default());
    let about: Value = serde_json::from_slice(&std::fs::read(dir.join(FILE))?)?;
    let port = about["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(0);
    let mut c = TcpStream::connect(("127.0.0.1", port))?;
    c.write_all(format!("{}\n", about["password"].as_str().unwrap_or_default()).as_bytes())?;
    let from = BufReader::new(c.try_clone()?);
    let back = std::thread::spawn(move || {
        let mut out = std::io::stdout();
        for l in from.lines().map_while(Result::ok) {
            if out.write_all(format!("{l}\n").as_bytes()).and_then(|()| out.flush()).is_err() {
                return;
            }
        }
    });
    for l in std::io::stdin().lock().lines() {
        c.write_all(format!("{}\n", l?).as_bytes())?;
    }
    // answers still on their way
    let _ = c.shutdown(std::net::Shutdown::Write);
    let _ = back.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_goes_through_the_connection_and_a_stranger_does_not() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let _ = serve(c, "right", |name, _| if name == "x" { Ok(json!({"a": 1})) } else { Err("no".into()) });
            }
        });
        let ask = |password: &str| {
            let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = c.write_all(
                format!(
                    "{password}\n{}\n{}\n{}\n",
                    json!({"method": "notifications/initialized"}),
                    json!({"id": 1, "method": "tools/list"}),
                    json!({"id": 2, "method": "tools/call", "params": {"name": "x"}})
                )
                .as_bytes(),
            );
            let _ = c.shutdown(std::net::Shutdown::Write);
            BufReader::new(c).lines().map_while(Result::ok).collect::<Vec<_>>()
        };
        let got = ask("right");
        assert_eq!(got.len(), 2);
        assert!(got[0].contains("read_script") && got[1].contains(r#"{\"a\":1}"#));
        assert!(ask("wrong").is_empty());
        assert_ne!(password(), password());
    }
}
