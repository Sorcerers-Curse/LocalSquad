#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod db;
mod i18n;
mod net;
mod ui;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_SHA256";
fn random_id() -> String {
    hex::encode(rand::random::<[u8; 16]>())
}
fn valid(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn code(a: &str, b: &str) -> String {
    let (a, b) = if a < b { (a, b) } else { (b, a) };
    let hash = Sha256::digest(format!("svyaz-1:{a}:{b}"));
    hex::encode_upper(&hash[..10])
        .as_bytes()
        .chunks(4)
        .map(|s| std::str::from_utf8(s).unwrap())
        .collect::<Vec<_>>()
        .join(" ")
}
fn name_ok(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= 28
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
struct Identity {
    secret: Vec<u8>,
    id: String,
}
struct App {
    me: Identity,
    port: u16,
    slots: Arc<tokio::sync::Semaphore>,
    token: String,
    host: String,
    core: Mutex<Core>,
}
type Shared = Arc<App>;
impl App {
    fn lock(&self) -> std::sync::MutexGuard<'_, Core> {
        self.core.lock().unwrap()
    }
}
struct Core {
    db: db::Db,
    name: String,
    links: HashMap<String, Link>,
    ui: Option<mpsc::Sender<Value>>,
    exit_at: Instant,
}
struct Link {
    tx: mpsc::Sender<Wire>,
    ip: String,
    name: String,
    trusted: bool,
    remote: bool,
    files: bool,
    cursor: i64,
}
impl Link {
    fn ready(&self) -> bool {
        self.trusted && self.remote && !self.name.is_empty()
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Wire {
    Ping,
    Hello {
        name: String,
        trusted: bool,
        #[serde(default)]
        files: bool,
    },
    Text {
        id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply: Option<db::Reference>,
    },
    Ack {
        id: String,
    },
    Signal {
        data: Value,
    },
    Typing,
}

impl Core {
    fn emit(&self, v: Value) {
        if let Some(ui) = &self.ui {
            let _ = ui.try_send(v);
        }
    }
    fn contacts(&self, me: &str) -> Result<()> {
        let mut list = self.db.list()?;
        for (id, l) in &self.links {
            if l.name.is_empty() {
                continue;
            }
            let p = match list.iter_mut().find(|p| p["id"] == *id) {
                Some(p) => p,
                None => {
                    list.push(json!({"id":id,"unread":0}));
                    list.last_mut().unwrap()
                }
            };
            p["name"] = json!(l.name);
            p["trusted"] = json!(l.trusted);
            p["remote"] = json!(l.remote);
            p["files"] = json!(l.files);
            p["ip"] = json!(l.ip);
            p["online"] = json!(true);
        }
        for p in &mut list {
            p["code"] = json!(code(me, p["id"].as_str().unwrap()))
        }
        self.emit(json!({"type":"contacts","list":list,"me":self.name,"id":me}));
        Ok(())
    }
    // Dispatch one message at a time. Only an ACK for this peer and this
    // sequence number advances the queue. A new connection starts at zero.
    fn flush(&mut self, peer: &str) -> Result<()> {
        if let Some(l) = self.links.get_mut(peer) {
            if l.ready() && l.cursor == 0 {
                if let Some(m) = self.db.page(peer, 0, true)?.into_iter().next() {
                    l.tx.try_send(Wire::Text {
                        id: m.id,
                        text: m.text,
                        reply: m.quote.map(|q| q.target),
                    })?;
                    l.cursor = m.seq;
                }
            }
        }
        Ok(())
    }
    fn incoming(&mut self, me: &str, peer: &str, packet: Wire) -> Result<()> {
        let l = self.links.get_mut(peer).context("err.offline")?;
        match packet {
            Wire::Ping => {}
            Wire::Hello {
                name,
                trusted,
                files,
            } => {
                l.files = files;
                ensure!(name_ok(&name));
                l.name = name;
                l.remote = trusted;
                if l.trusted {
                    self.db.trust(peer, &l.name, true)?;
                }
                if !trusted {
                    l.cursor = 0;
                }
                self.contacts(me)?;
                self.flush(peer)?;
            }
            other => {
                if !l.ready() {
                    return Ok(());
                }
                match other {
                    Wire::Text { id, text, reply } => {
                        let parent = match reply {
                            Some(r) => self.db.remote_target(peer, &r)?,
                            None => None,
                        };
                        let msg = self.db.insert(peer, &id, false, &text, parent)?;
                        l.tx.try_send(Wire::Ack { id })?;
                        if let Some(m) = msg {
                            self.emit(json!({"type":"message","peer":peer,"msg":m}));
                            self.contacts(me)?;
                        }
                    }
                    Wire::Ack { id } => {
                        let changed=self.db.0.execute("UPDATE messages SET ack=1 WHERE peer=?1 AND id=?2 AND mine=1 AND seq=?3",rusqlite::params![peer,id,l.cursor])?;
                        if changed > 0 {
                            l.cursor = 0;
                            self.emit(json!({"type":"ack","peer":peer,"id":id}));
                            self.flush(peer)?;
                        }
                    }
                    Wire::Signal { data } => {
                        self.emit(json!({"type":"signal","peer":peer,"data":data}))
                    }
                    Wire::Typing => self.emit(json!({"type":"typing","peer":peer})),
                    _ => unreachable!(),
                }
            }
        }
        Ok(())
    }
    fn command(&mut self, app: &Shared, v: Value) -> Result<()> {
        let me = &app.me.id;
        let peer = v["peer"].as_str().unwrap_or("");
        let text = v["text"].as_str().unwrap_or("").trim();
        match v["type"].as_str().unwrap_or("") {
            "language" => i18n::save(text)?,
            "profile" => {
                ensure!(name_ok(text), "err.name");
                self.db.0.execute("UPDATE profile SET name=?", [text])?;
                self.name = text.into();
                for l in self.links.values() {
                    let _ = l.tx.try_send(Wire::Hello {
                        name: self.name.clone(),
                        trusted: l.trusted,
                        files: true,
                    });
                }
                self.contacts(me)?;
            }
            "connect" => net::connect(app.clone(), text)?,
            "trust" => {
                ensure!(valid(peer, 64));
                let yes = v["yes"] == true;
                if let Some(l) = self.links.get_mut(peer) {
                    ensure!(!l.name.is_empty());
                    self.db.trust(peer, &l.name, yes)?;
                    l.trusted = yes;
                    if !yes {
                        l.cursor = 0;
                    }
                    l.tx.try_send(Wire::Hello {
                        name: self.name.clone(),
                        trusted: yes,
                        files: true,
                    })?;
                } else {
                    ensure!(!yes, "err.offline");
                    self.db
                        .0
                        .execute("UPDATE contacts SET trusted=0 WHERE peer=?", [peer])?;
                }
                self.contacts(me)?;
                self.flush(peer)?;
            }
            "bookmark" => {
                let seq = v["seq"].as_i64().context("err.generic")?;
                self.db.bookmark(peer, seq, v["on"] == true)?;
                self.emit(json!({"type":"bookmark","peer":peer,"seq":seq,"on":v["on"]==true}));
            }
            "around" => {
                let seq = v["seq"].as_i64().context("err.generic")?;
                let page = self.db.around(peer, seq)?;
                self.emit(
                    json!({"type":"history","peer":peer,"older":false,"focus":seq,"messages":page}),
                );
            }
            "history" => {
                let before = v["before"].as_i64().unwrap_or(i64::MAX);
                let page = self.db.page(peer, before, false)?;
                self.emit(
                    json!({"type":"history","peer":peer,"older":before!=i64::MAX,"messages":page}),
                );
            }
            "read" => {
                if self.db.0.execute(
                    "UPDATE contacts SET unread=0 WHERE peer=? AND unread>0",
                    [peer],
                )? > 0
                {
                    self.contacts(me)?;
                }
            }
            "send" => {
                ensure!(self.db.trusted(peer)?, "err.verify");
                let msg = self
                    .db
                    .insert(peer, &random_id(), true, text, v["reply"].as_i64())?
                    .context("err.save")?;
                self.emit(json!({"type":"message","peer":peer,"msg":msg}));
                self.contacts(me)?;
                self.flush(peer)?;
            }
            "signal" | "typing" => {
                let l = self
                    .links
                    .get(peer)
                    .filter(|l| l.ready())
                    .context("err.unverified")?;
                if v["type"] == "typing" {
                    l.tx.try_send(Wire::Typing)?
                } else {
                    l.tx.try_send(Wire::Signal {
                        data: v["data"].clone(),
                    })?
                }
            }
            _ => anyhow::bail!("err.generic"),
        }
        Ok(())
    }
}

#[tokio::main(worker_threads = 4)]
async fn main() {
    if let Err(e) = run().await {
        ui::error(&i18n::native_error(&e))
    }
}
async fn run() -> Result<()> {
    let mut port = 45731u16;
    if cfg!(debug_assertions) {
        if let Ok(p) = std::env::var("SVYAZ_TEST_PORT") {
            port = p.parse()?
        }
    }
    let host = format!("127.0.0.1:{}", port + 1);
    let http = tokio::net::TcpListener::bind(&host)
        .await
        .context("err.port")?;
    // Keep the original data directory to reuse the identity and local history.
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").context("err.profile")?)
        .join("Svyaz");
    std::fs::create_dir_all(&dir).context("err.profile")?;
    let (db, me, name) = db::Db::open(&dir.join("history.sqlite3")).context("err.profile")?;
    let app = Arc::new(App {
        me,
        host,
        port,
        token: format!("{}{}", random_id(), random_id()),
        slots: net::budget(),
        core: Mutex::new(Core {
            db,
            name,
            links: HashMap::new(),
            ui: None,
            exit_at: Instant::now() + Duration::from_secs(75),
        }),
    });
    net::start(app.clone()).await.context("err.lan")?;
    ui::serve(app, http).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verification() {
        assert_eq!(code("a", "b"), code("b", "a"));
        assert_ne!(code("a", "b"), code("a", "c"));
        assert!(!name_ok("a\u{202e}b"));
    }

    #[test]
    fn accepts_v012_without_file_or_reply_fields() -> Result<()> {
        let hello =
            serde_json::from_value::<Wire>(json!({"type":"hello","name":"Alex","trusted":true}))?;
        assert!(matches!(hello, Wire::Hello { files: false, .. }));
        let msg =
            serde_json::from_value::<Wire>(json!({"type":"text","id":random_id(),"text":"hello"}))?;
        assert!(matches!(msg, Wire::Text { reply: None, .. }));
        assert!(serde_json::to_value(msg)?.get("reply").is_none());
        Ok(())
    }
}
