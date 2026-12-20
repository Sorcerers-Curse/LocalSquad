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

#[derive(Serialize, Clone, Debug)]
pub struct Msg {
    pub seq: i64,
    pub id: String,
    pub mine: bool,
    pub text: String,
    pub time: i64,
    pub ack: bool,
}
pub struct Db(pub Connection);
impl Db {
    pub fn open(path: &Path) -> Result<(Self, Identity, String)> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
    CREATE TABLE IF NOT EXISTS profile(slot INTEGER PRIMARY KEY, secret BLOB, public TEXT, name TEXT);
    CREATE TABLE IF NOT EXISTS contacts(peer TEXT PRIMARY KEY,name TEXT, trusted INTEGER, unread INTEGER DEFAULT 0);
    CREATE TABLE IF NOT EXISTS messages(seq INTEGER PRIMARY KEY,peer TEXT, id TEXT, mine INTEGER, body BLOB, time INTEGER, ack INTEGER, UNIQUE(peer,mine,id));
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
    pub fn insert(&mut self, peer: &str, id: &str, mine: bool, text: &str) -> Result<Option<Msg>> {
        ensure!(
            valid(id, 32) && !text.trim().is_empty() && text.len() <= 8000,
            "err.text"
        );
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as i64;
        let tx = self.0.transaction()?;
        if tx.execute(
            "INSERT OR IGNORE INTO messages(peer,id,mine,body,time,ack) VALUES(?,?,?,?,?,?)",
            params![peer, id, mine, crypt(text.as_bytes(), true)?, time, !mine],
        )? == 0
        {
            return Ok(None);
        }
        let seq = tx.last_insert_rowid();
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
        }))
    }
    pub fn page(&self, peer: &str, before: i64, pending: bool) -> Result<Vec<Msg>> {
        let sql = if pending {
            "SELECT seq,id,mine,body,time,ack FROM messages WHERE peer=?1 AND mine=1 AND ack=0 AND seq>?2 ORDER BY seq LIMIT 1"
        } else {
            "SELECT seq,id,mine,body,time,ack FROM messages WHERE peer=?1 AND seq<?2 ORDER BY seq DESC LIMIT 50"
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
        assert!(db.insert("a", &id, false, "Привет")?.is_some());
        assert!(db.insert("a", &id, false, "Привет")?.is_none());
        db.insert("b", &id, true, "Мир")?;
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
}
