use crate::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

// On Windows protect each body and the identity secret with the current user's DPAPI.
#[cfg(windows)]
fn crypt(data: &[u8], seal: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_ptr() as *mut _,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: input lives through the synchronous call. The output is owned by
    // DPAPI on success and must be released with LocalFree after the copy.
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}
#[cfg(not(windows))]
fn crypt(data: &[u8], _: bool) -> Result<Vec<u8>> {
    Ok(data.to_vec())
}

// A reply refers to a message in this conversation. The wire format never
// includes a copy of the quoted text or a machine-local sequence number.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Reference {
    pub id: String,
    pub mine: bool,
}
#[derive(Serialize, Clone, Debug)]
pub struct Quote {
    pub seq: i64,
    pub text: String,
    #[serde(flatten)]
    pub target: Reference,
}
#[derive(Serialize, Clone, Debug)]
pub struct Msg {
    pub seq: i64,
    pub id: String,
    pub mine: bool,
    pub text: String,
    pub time: i64,
    pub ack: bool,
    pub starred: bool,
    pub quote: Option<Quote>,
}
pub struct Db(pub Connection);
impl Db {
    pub fn open(path: &Path) -> Result<(Self, Identity, String)> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
    CREATE TABLE IF NOT EXISTS profile(slot INTEGER PRIMARY KEY, secret BLOB, public TEXT, name TEXT);
    CREATE TABLE IF NOT EXISTS contacts(peer TEXT PRIMARY KEY,name TEXT, trusted INTEGER, unread INTEGER DEFAULT 0);
    CREATE TABLE IF NOT EXISTS messages(seq INTEGER PRIMARY KEY,peer TEXT, id TEXT, mine INTEGER, body BLOB, time INTEGER, ack INTEGER, UNIQUE(peer,mine,id));
    CREATE TABLE IF NOT EXISTS bookmarks(seq INTEGER PRIMARY KEY REFERENCES messages(seq));
    CREATE TABLE IF NOT EXISTS replies(seq INTEGER PRIMARY KEY REFERENCES messages(seq),target INTEGER NOT NULL REFERENCES messages(seq));
    CREATE INDEX IF NOT EXISTS by_peer ON messages(peer,seq);
    CREATE INDEX IF NOT EXISTS pending ON messages(peer,seq) WHERE mine=1 AND ack=0;")?;
        let profile = db
            .query_row(
                "SELECT secret,public,name FROM profile WHERE slot=1",
                [],
                |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        let (secret, id, name) = match profile {
            Some((key, id, name)) => (crypt(&key, false)?, id, name),
            None => {
                let keys = snow::Builder::new(PATTERN.parse()?).generate_keypair()?;
                let id = hex::encode(&keys.public);
                db.execute(
                    "INSERT INTO profile VALUES(1,?1,?2,'')",
                    params![crypt(&keys.private, true)?, id],
                )?;
                (keys.private.to_vec(), id, String::new())
            }
        };
        ensure!(secret.len() == 32 && valid(&id, 64), "err.profile");
        Ok((Self(db), Identity { secret, id }, name))
    }
    pub fn list(&self) -> Result<Vec<Value>> {
        let mut st=self.0.prepare("SELECT peer,name,trusted,unread FROM contacts ORDER BY (SELECT MAX(seq) FROM messages WHERE peer=contacts.peer) DESC, name")?;
        let rows=st.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"trusted":r.get::<_,bool>(2)?,"unread":r.get::<_,i64>(3)?})))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn trusted(&self, id: &str) -> Result<bool> {
        Ok(self
            .0
            .query_row("SELECT trusted FROM contacts WHERE peer=?", [id], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(false))
    }
    pub fn trust(&self, id: &str, name: &str, yes: bool) -> Result<()> {
        self.0.execute(
            "INSERT INTO contacts(peer,name,trusted) VALUES(?1,?2,?3)
      ON CONFLICT(peer) DO UPDATE SET trusted=excluded.trusted,name=excluded.name",
            params![id, name, yes],
        )?;
        Ok(())
    }
    fn quote(&self, peer: &str, seq: i64) -> Result<Option<Quote>> {
        let row = self
            .0
            .query_row(
                "SELECT id,mine,body FROM messages WHERE peer=? AND seq=?",
                params![peer, seq],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Vec<u8>>(2)?)),
            )
            .optional()?;
        let Some((id, mine, body)) = row else {
            return Ok(None);
        };
        let text = String::from_utf8(crypt(&body, false)?)?
            .chars()
            .take(180)
            .collect();
        Ok(Some(Quote {
            seq,
            text,
            target: Reference { id, mine },
        }))
    }
    pub fn remote_target(&self, peer: &str, r: &Reference) -> Result<Option<i64>> {
        if !valid(&r.id, 32) {
            return Ok(None);
        }
        // A sender's "mine" is the receiver's "theirs".
        Ok(self
            .0
            .query_row(
                "SELECT seq FROM messages WHERE peer=? AND mine=? AND id=?",
                params![peer, !r.mine, r.id],
                |row| row.get(0),
            )
            .optional()?)
    }
    pub fn bookmark(&self, peer: &str, seq: i64, on: bool) -> Result<()> {
        if on {
            self.0.execute(
                "INSERT OR IGNORE INTO bookmarks SELECT seq FROM messages WHERE peer=? AND seq=?",
                params![peer, seq],
            )?;
        } else {
            self.0.execute("DELETE FROM bookmarks WHERE seq IN (SELECT seq FROM messages WHERE peer=? AND seq=?)",params![peer,seq])?;
        }
        Ok(())
    }
    pub fn insert(
        &mut self,
        peer: &str,
        id: &str,
        mine: bool,
        text: &str,
        parent: Option<i64>,
    ) -> Result<Option<Msg>> {
        ensure!(
            valid(id, 32) && !text.trim().is_empty() && text.len() <= 8000,
            "err.text"
        );
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as i64;
        let quote = match parent {
            Some(seq) => self.quote(peer, seq)?,
            None => None,
        };
        let tx = self.0.transaction()?;
        if tx.execute(
            "INSERT OR IGNORE INTO messages(peer,id,mine,body,time,ack) VALUES(?,?,?,?,?,?)",
            params![peer, id, mine, crypt(text.as_bytes(), true)?, time, !mine],
        )? == 0
        {
            return Ok(None);
        }
        let seq = tx.last_insert_rowid();
        if let Some(q) = &quote {
            tx.execute(
                "INSERT INTO replies(seq,target) VALUES(?,?)",
                params![seq, q.seq],
            )?;
        }
        if !mine {
            tx.execute("UPDATE contacts SET unread=unread+1 WHERE peer=?", [peer])?;
        }
        tx.commit()?;
        Ok(Some(Msg {
            seq,
            id: id.into(),
            mine,
            text: text.into(),
            time,
            ack: !mine,
            starred: false,
            quote,
        }))
    }
    pub fn around(&self, peer: &str, seq: i64) -> Result<Vec<Msg>> {
        let end = self
            .0
            .query_row(
                "SELECT seq FROM messages WHERE peer=? AND seq>=? ORDER BY seq LIMIT 1 OFFSET 24",
                params![peer, seq],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(i64::MAX);
        self.page(peer, end, false)
    }

    // A read-only connection and a cancellation flag keep DPAPI work off the
    // network/UI mutex. Search only decrypted rows in memory. No plaintext index.
    pub fn search(
        &self,
        peer: &str,
        query: &str,
        starred: bool,
        before: i64,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Value>> {
        let needle = query.trim().to_lowercase();
        let mut st=self.0.prepare("SELECT m.seq,m.mine,m.time,m.body,b.seq IS NOT NULL FROM messages m LEFT JOIN bookmarks b ON b.seq=m.seq WHERE m.peer=?1 AND m.seq<?2 AND (?3=0 OR b.seq IS NOT NULL) ORDER BY m.seq DESC")?;
        let mut rows = st.query(params![peer, before, starred])?;
        let mut hits = vec![];
        while let Some(row) = rows.next()? {
            if cancelled() {
                break;
            }
            let text = String::from_utf8(crypt(&row.get::<_, Vec<u8>>(3)?, false)?)?;
            if !text.to_lowercase().contains(&needle) {
                continue;
            }
            hits.push(json!({"seq":row.get::<_,i64>(0)?,"mine":row.get::<_,bool>(1)?,"time":row.get::<_,i64>(2)?,"text":text,"starred":row.get::<_,bool>(4)?}));
            if hits.len() == 31 {
                break;
            }
        }
        Ok(hits)
    }
    pub fn page(&self, peer: &str, before: i64, pending: bool) -> Result<Vec<Msg>> {
        let sql = if pending {
            "SELECT seq,id,mine,body,time,ack,EXISTS(SELECT 1 FROM bookmarks b WHERE b.seq=m.seq),(SELECT target FROM replies r WHERE r.seq=m.seq) FROM messages m WHERE peer=?1 AND mine=1 AND ack=0 AND seq>?2 ORDER BY seq LIMIT 1"
        } else {
            "SELECT seq,id,mine,body,time,ack,EXISTS(SELECT 1 FROM bookmarks b WHERE b.seq=m.seq),(SELECT target FROM replies r WHERE r.seq=m.seq) FROM messages m WHERE peer=?1 AND seq<?2 ORDER BY seq DESC LIMIT 50"
        };
        let mut st = self.0.prepare(sql)?;
        let mut rows = st.query(params![peer, before])?;
        let mut list = vec![];
        while let Some(r) = rows.next()? {
            list.push(Msg {
                seq: r.get(0)?,
                id: r.get(1)?,
                mine: r.get(2)?,
                text: String::from_utf8(crypt(&r.get::<_, Vec<u8>>(3)?, false)?)?,
                time: r.get(4)?,
                ack: r.get(5)?,
                starred: r.get(6)?,
                quote: match r.get::<_, Option<i64>>(7)? {
                    Some(seq) => self.quote(peer, seq)?,
                    None => None,
                },
            });
        }
        if !pending {
            list.reverse()
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistence_and_dedup() -> Result<()> {
        let file = std::env::temp_dir().join(random_id());
        let (mut db, me, _) = Db::open(&file)?;
        db.trust("a", "Аня", true)?;
        let id = random_id();
        assert!(db.insert("a", &id, false, "Привет", None)?.is_some());
        assert!(db.insert("a", &id, false, "Привет", None)?.is_none());
        db.insert("b", &id, true, "Мир", None)?;
        drop(db);
        let (db, again, _) = Db::open(&file)?;
        assert_eq!(me.id, again.id);
        assert_eq!(me.secret, again.secret);
        assert_eq!(db.page("a", i64::MAX, false)?.len(), 1);
        assert!(db.page("a", 0, true)?.is_empty());
        assert_eq!(db.page("b", 0, true)?[0].text, "Мир");
        assert_eq!(db.list()?[0]["unread"], 1);
        drop(db);
        std::fs::remove_file(file)?;
        Ok(())
    }

    #[test]
    fn search_pages_bookmarks_and_replies_stay_in_one_chat() -> Result<()> {
        let path = std::env::temp_dir().join(random_id());
        let (mut db, _, _) = Db::open(&path)?;
        let id = random_id();
        let original = db.insert("a", &id, false, "Чертёж станции", None)?.unwrap();
        let seq = original.seq;
        let reference = Reference {
            id: id.clone(),
            mine: true,
        };
        assert_eq!(db.remote_target("a", &reference)?, Some(seq));
        assert_eq!(db.remote_target("b", &reference)?, None);
        db.bookmark("a", seq, true)?;
        db.bookmark("b", seq, false)?;
        let other = db.insert("b", &id, true, "Чертёж", Some(seq))?.unwrap();
        assert!(other.quote.is_none());
        db.insert("a", &random_id(), true, "Ответ", Some(seq))?;
        for _ in 0..70 {
            db.insert("a", &random_id(), false, "Чертёж", None)?;
        }
        drop(db);
        let (db, _, _) = Db::open(&path)?;
        let hits = db.search("a", " ЧЕРТЁЖ ", false, i64::MAX, || false)?;
        assert_eq!(hits.len(), 31);
        let before = hits[29]["seq"].as_i64().unwrap();
        let more = db.search("a", "чертёж", false, before, || false)?;
        assert_eq!(more[0], hits[30]);
        assert!(db.search("a", "", false, i64::MAX, || true)?.is_empty());
        let saved = db.search("a", "станции", true, i64::MAX, || false)?;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0]["seq"], seq);
        assert!(db.search("b", "", true, i64::MAX, || false)?.is_empty());
        let page = db.around("a", seq)?;
        assert!(page[0].starred);
        assert_eq!(page[1].quote.as_ref().unwrap().text, original.text);
        db.bookmark("a", seq, false)?;
        assert!(db.search("a", "", true, i64::MAX, || false)?.is_empty());
        drop(db);
        std::fs::remove_file(path)?;
        Ok(())
    }
}
