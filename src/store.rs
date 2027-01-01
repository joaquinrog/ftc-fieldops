use std::{collections::HashMap, fs::{self, File, OpenOptions}, io::{self, Write}, path::{Path, PathBuf}, time::Duration};

#[cfg(unix)]
use std::{io::Read, os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt}};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::{Action, Actor, BAD, CONFLICT, DENIED, Event, Failure, FTC_LIVE_ACTOR, INTERNAL, MISSING, Role, text};

pub struct Store {
    pub conn: Connection,
    pub mode: String,
    dir: PathBuf,
}

fn internal(_: impl std::fmt::Debug) -> Failure { INTERNAL }

pub(crate) fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    options.open(path)
}

pub(crate) fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path)
}

#[cfg(unix)]
fn is_private(metadata: &fs::Metadata) -> bool {
    metadata.permissions().mode() & 0o077 == 0
}

#[cfg(not(unix))]
fn is_private(_: &fs::Metadata) -> bool {
    true
}

#[cfg(unix)]
fn fill_random(bytes: &mut [u8; 32]) -> io::Result<()> {
    File::open("/dev/urandom")?.read_exact(bytes)
}

#[cfg(windows)]
fn fill_random(bytes: &mut [u8; 32]) -> io::Result<()> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: *mut std::ffi::c_void, buffer: *mut u8, len: u32, flags: u32) -> i32;
    }

    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x00000002;
    // SAFETY: this flag requires a null algorithm handle, and the buffer is writable for len bytes.
    let status = unsafe {
        BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    if status < 0 {
        return Err(io::Error::other(format!("BCryptGenRandom failed (NTSTATUS {status:#010x})")));
    }
    Ok(())
}

pub fn random() -> io::Result<String> {
    let mut bytes = [0; 32];
    fill_random(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn hash(value: &str) -> String { format!("{:x}", Sha256::digest(value.as_bytes())) }

fn invitation(operator_key: &str, request_id: &str) -> String {
    hash(&format!("fta invitation:{operator_key}:{request_id}"))
}

fn encode(value: &impl serde::Serialize) -> Result<String, Failure> {
    serde_json::to_string(value).map_err(internal)
}

fn decode<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, Failure> {
    serde_json::from_str(value).map_err(internal)
}

impl Store {
    pub fn open(dir: &Path, mode: &str) -> Result<Self, Box<dyn std::error::Error>> {
        create_private_dir(dir)?;
        if !is_private(&dir.metadata()?) {
            return Err("The data directory needs 0700 permissions / El directorio de datos necesita permisos 0700".into());
        }
        let db = dir.join(format!("{mode}.sqlite3"));
        let conn = Connection::open(db)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        let schema: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema > 1 { return Err("This database comes from a newer FieldOps / Esta base es de una versión más nueva de FieldOps".into()); }
        conn.execute_batch("
            BEGIN IMMEDIATE;
            CREATE TABLE IF NOT EXISTS metadata (mode TEXT NOT NULL UNIQUE);
            CREATE TABLE IF NOT EXISTS actors (id TEXT PRIMARY KEY, token TEXT NOT NULL UNIQUE, profile TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS events (id TEXT PRIMARY KEY, snapshot TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS profiles (name TEXT PRIMARY KEY, data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS audit (
                actor TEXT NOT NULL, request TEXT NOT NULL, fingerprint TEXT NOT NULL, event TEXT,
                kind TEXT NOT NULL, at TEXT NOT NULL, body TEXT NOT NULL, response TEXT NOT NULL,
                PRIMARY KEY (actor, request)
            );
            PRAGMA user_version=1;
            COMMIT;
        ")?;
        let stored_mode: Option<String> = conn.query_row("SELECT mode FROM metadata", [], |r| r.get(0)).optional()?;
        match stored_mode.as_deref() {
            Some(existing) if existing != mode => return Err("The database mode does not match / El modo de la base no corresponde".into()),
            None => { conn.execute("INSERT INTO metadata VALUES (?1)", [mode])?; }
            _ => {}
        }
        let path = dir.join(format!("{mode}.operator-key"));
        let key = if path.exists() {
            fs::read_to_string(&path)?.trim().to_owned()
        } else {
            let key = random()?;
            let mut file = create_private_file(&path)?;
            writeln!(file, "{key}")?;
            file.sync_all()?;
            key
        };
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) || !is_private(&path.metadata()?) {
            return Err("The operator key is invalid or other users can read it / Clave del operador inválida o accesible a otros usuarios".into());
        }
        let root = Actor { id: "operator".into(), name: "FTA".into(), role: Role::Fta, event: None };
        conn.execute("INSERT OR IGNORE INTO actors VALUES (?1, ?2, ?3)", params![root.id, hash(&key), serde_json::to_string(&root)?])?;
        let registered: String = conn.query_row("SELECT token FROM actors WHERE id='operator'", [], |r| r.get(0))?;
        if registered != hash(&key) { return Err("The database and the key file do not match / La base y el archivo de clave no corresponden".into()); }
        Ok(Self { conn, mode: mode.to_uppercase(), dir: fs::canonicalize(dir)? })
    }

    pub fn backup_to(&self, destination: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let destination_text = destination.to_str().ok_or("Invalid backup path / Ruta de respaldo inválida")?;
        create_private_file(destination)?;
        let result = (|| {
            self.conn.execute("VACUUM INTO ?1", [destination_text])?;
            let backup = Connection::open_with_flags(destination, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let integrity: String = backup.pragma_query_value(None, "integrity_check", |row| row.get(0))?;
            if integrity != "ok" {
                return Err("Backup verification failed / Verificación de respaldo fallida".into());
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(destination);
        }
        result
    }

    pub fn backup(&self) -> Result<PathBuf, Failure> {
        self.backup_named("")
    }

    fn photos_dir(&self) -> Result<PathBuf, Failure> {
        let dir = self.dir.join("photos");
        create_private_dir(&dir).map_err(internal)?;
        Ok(dir)
    }

    /// Saves a JPEG on this laptop only (0600 on Unix) and returns its id. Nothing leaves the machine.
    pub fn save_photo(&self, bytes: &[u8]) -> Result<String, Failure> {
        if bytes.len() < 4 || bytes[..3] != [0xFF, 0xD8, 0xFF] { return Err(BAD); }
        let id = random().map_err(internal)?[..32].to_owned();
        let path = self.photos_dir()?.join(format!("{id}.jpg"));
        let mut file = create_private_file(&path).map_err(internal)?;
        file.write_all(bytes).map_err(internal)?;
        Ok(id)
    }

    pub fn read_photo(&self, id: &str) -> Result<Vec<u8>, Failure> {
        if !crate::domain::valid_photo_id(id) { return Err(BAD); }
        fs::read(self.photos_dir()?.join(format!("{id}.jpg"))).map_err(|_| MISSING)
    }

    /// Periodic copy in backups/ named `<mode>-auto-<time>`; keeps only the newest `keep`
    /// automatic ones (manual backups are never deleted).
    pub fn auto_backup(&self, keep: usize) -> Result<PathBuf, Failure> {
        let path = self.backup_named("auto-")?;
        let prefix = format!("{}-auto-", self.mode.to_lowercase());
        let mut autos: Vec<PathBuf> = fs::read_dir(self.dir.join("backups")).map_err(internal)?
            .filter_map(Result::ok).map(|entry| entry.path())
            .filter(|path| path.file_name().and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".sqlite3")))
            .collect();
        autos.sort();
        let excess = autos.len().saturating_sub(keep);
        for old in &autos[..excess] {
            let _ = fs::remove_file(old);
        }
        Ok(path)
    }

    fn backup_named(&self, tag: &str) -> Result<PathBuf, Failure> {
        let dir = self.dir.join("backups");
        create_private_dir(&dir).map_err(internal)?;
        let metadata = fs::symlink_metadata(&dir).map_err(internal)?;
        if !metadata.is_dir() || !is_private(&metadata) {
            return Err(INTERNAL);
        }
        let timestamp = self.now()?.replace(':', "-");
        let destination = dir.join(format!("{}-{tag}{timestamp}.sqlite3", self.mode.to_lowercase()));
        self.backup_to(&destination).map_err(internal)?;
        // Photos live outside SQLite: keep a copy in backups/photos/ so copying backups/
        // to a USB takes everything. A failure here never voids the database copy.
        if let Err(error) = self.mirror_photos(&dir.join("photos")) {
            eprintln!("Copying the photos to the backup failed / Copia de fotos del respaldo falló: {error}");
        }
        Ok(destination)
    }

    /// Copies photos not yet in `target` (photos are never modified, so existing files are kept).
    fn mirror_photos(&self, target: &Path) -> std::io::Result<usize> {
        let Ok(entries) = fs::read_dir(self.dir.join("photos")) else { return Ok(0) };
        let mut copied = 0;
        for entry in entries {
            let source = entry?.path();
            let Some(name) = source.file_name().filter(|_| source.extension().is_some_and(|e| e == "jpg")) else { continue };
            let copy = target.join(name);
            if copy.exists() { continue; }
            create_private_dir(target)?;
            let bytes = fs::read(&source)?;
            let mut file = create_private_file(&copy)?;
            file.write_all(&bytes)?;
            copied += 1;
        }
        Ok(copied)
    }

    /// FIELD number for a playoff MATCH that FTC Live sent without a FIELD (single active event).
    pub fn field_for_unassigned(&self) -> Result<Option<u32>, Failure> {
        let mut stmt = self.conn.prepare(
            "SELECT snapshot FROM events WHERE json_extract(snapshot,'$.archived')=0",
        ).map_err(internal)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(internal)?;
        let mut found = None;
        for row in rows {
            let event: Event = decode(&row.map_err(internal)?)?;
            if found.is_some() { return Ok(None); }
            found = Some(event.field_for_unassigned());
        }
        Ok(found.flatten())
    }

    pub fn source_target(&self, number: u32) -> Result<Option<(String, String)>, Failure> {
        let mut stmt = self.conn.prepare(
            "SELECT snapshot FROM events WHERE json_extract(snapshot,'$.archived')=0",
        ).map_err(internal)?;
        let mut rows = stmt.query([]).map_err(internal)?;
        let mut target = None;
        while let Some(row) = rows.next().map_err(internal)? {
            let snapshot: String = row.get(0).map_err(internal)?;
            let event: Event = decode(&snapshot)?;
            for field in &event.fields {
                if let Some(id) = field.source_field_id(number) {
                    if target.is_some() {
                        return Ok(None);
                    }
                    target = Some((event.id.clone(), id.to_owned()));
                }
            }
        }
        Ok(target)
    }

    pub fn actor(&self, key: &str) -> Result<Actor, Failure> {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) { return Err((401, "Ingresa tu clave")); }
        let value: Option<String> = self.conn.query_row("SELECT profile FROM actors WHERE token=?1", [hash(key)], |r| r.get(0)).optional().map_err(internal)?;
        decode(&value.ok_or((401, "Clave inválida o revocada"))?)
    }

    pub fn event(&self, id: &str) -> Result<Event, Failure> { load_event(&self.conn, id) }

    pub fn list(&self, actor: &Actor) -> Result<Value, Failure> {
        let mut stmt = self.conn.prepare("SELECT snapshot FROM events ORDER BY rowid DESC").map_err(internal)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(internal)?;
        let mut events = Vec::new();
        for value in rows {
            let e: Event = decode(&value.map_err(internal)?)?;
            if actor.event.as_ref().is_some_and(|id| id != &e.id) { continue; }
            events.push(json!({"id":e.id,"name":e.name,"season":e.season,"archived":e.archived}));
        }
        Ok(json!({"schema_version":1,"mode":self.mode,"events":events}))
    }

    pub fn now(&self) -> Result<String, Failure> {
        timestamp(&self.conn)
    }

    pub fn invitation_key(&self, user: &str, operator_key: &str) -> Result<String, Failure> {
        let row = self.conn.query_row(
            "SELECT audit.request, actors.token FROM actors
             JOIN audit ON audit.kind='user' AND audit.actor='operator'
                AND json_extract(audit.response, '$.user.id') = actors.id
             WHERE actors.id=?1",
            [user], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        ).optional().map_err(internal)?.ok_or(MISSING)?;
        let key = invitation(operator_key, &row.0);
        if hash(&key) != row.1 { return Err(MISSING); }
        Ok(key)
    }

    pub fn system_action(&mut self, event_id: &str, kind: &str, data: Value) -> Result<Value, Failure> {
        let actor = Actor {
            id: FTC_LIVE_ACTOR.into(), name: "FTC Live".into(), role: Role::Fta, event: Some(event_id.into()),
        };
        let action = Action {
            kind: kind.into(), event: Some(event_id.into()), revision: None,
            request_id: random().map_err(internal)?, data,
        };
        self.apply_action(&actor, None, action)
    }

    pub fn action(&mut self, actor: &Actor, key: &str, action: Action) -> Result<Value, Failure> {
        self.apply_action(actor, Some(key), action)
    }

    fn apply_action(&mut self, actor: &Actor, key: Option<&str>, mut action: Action) -> Result<Value, Failure> {
        if action.request_id.is_empty() || action.request_id.len() > 80 || !action.data.is_object() {
            return Err(BAD);
        }
        if !actor.allows(&action) || actor.event.as_ref().is_some_and(|id| action.event.as_ref() != Some(id)) {
            return Err(DENIED);
        }
        let system = key.is_none();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(internal)?;
        let system_event = if system {
            let event = load_event(&tx, action.event.as_deref().ok_or(BAD)?)?;
            action.revision = Some(event.revision);
            Some(event)
        } else {
            None
        };
        let body = encode(&action)?;
        let fingerprint = hash(&body);
        let prior: Option<(String, String)> = tx.query_row("SELECT fingerprint,response FROM audit WHERE actor=?1 AND request=?2",
            params![actor.id, action.request_id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(internal)?;
        let make_invitation = || key.map(|key| invitation(key, &action.request_id)).ok_or(DENIED);
        if let Some((saved, response)) = prior {
            if saved != fingerprint { return Err(CONFLICT); }
            let mut value: Value = decode(&response)?;
            if action.kind == "user" { value["key"] = json!(make_invitation()?); }
            return Ok(value);
        }
        let id = random().map_err(internal)?[..24].to_owned();
        let at = timestamp(&tx)?;
        let mut event_id = action.event.clone();
        let mut response = match (action.kind.as_str(), system) {
            ("user", false) => {
                let name = text(&action.data, "name", 80)?;
                let role: Role = serde_json::from_value(action.data["role"].clone()).map_err(|_| BAD)?;
                if role == Role::Fta { return Err(DENIED); }
                let event = action.event.as_deref().ok_or(BAD)?;
                if load_event(&tx, event)?.archived { return Err(CONFLICT); }
                let profile = Actor { id, name, role, event: Some(event.to_owned()) };
                tx.execute("INSERT INTO actors VALUES (?1,?2,?3)", params![profile.id, hash(&make_invitation()?), encode(&profile)?]).map_err(internal)?;
                json!({"user":profile})
            }
            ("revoke", false) => {
                let id = text(&action.data, "actor", 80)?;
                if id == "operator" { return Err(DENIED); }
                if tx.execute("DELETE FROM actors WHERE id=?1", [id]).map_err(internal)? != 1 { return Err(MISSING); }
                json!({})
            }
            ("profile", false) => {
                let name = text(&action.data, "season", 80)?;
                let references = text(&action.data, "references", 1200)?;
                let checklist = text(&action.data, "checklist", 1200)?;
                if tx.execute("INSERT OR IGNORE INTO profiles VALUES (?1,?2)", params![name, encode(&json!({"season":name,"references":references,"checklist":checklist}))?]).map_err(internal)? != 1 {
                    return Err(CONFLICT);
                }
                json!({})
            }
            ("create", false) => {
                let data = with_profile(&tx, action.data.clone())?;
                let event = Event::create(id.clone(), &data)?;
                tx.execute("INSERT INTO events VALUES (?1,?2)", params![id, encode(&event)?]).map_err(internal)?;
                event_id = Some(id.clone());
                json!({"event":id})
            }
            _ => {
                let id = event_id.as_deref().ok_or(BAD)?;
                let mut event = match system_event {
                    Some(event) => event,
                    None => load_event(&tx, id)?,
                };
                let delegate = if action.kind == "delegate" && !action.data["actor"].is_null() {
                    let id = text(&action.data, "actor", 80)?;
                    let profile: String = tx.query_row("SELECT profile FROM actors WHERE id=?1", [id], |r| r.get(0)).optional().map_err(internal)?.ok_or(MISSING)?;
                    let a: Actor = decode(&profile)?;
                    if a.role != Role::Ftaa || a.event.as_deref() != Some(event.id.as_str()) { return Err(BAD); }
                    Some(a)
                } else { None };
                let action = if action.kind == "configure" {
                    Action { data: with_profile(&tx, action.data.clone())?, ..decode(&body)? }
                } else { decode::<Action>(&body)? };
                let mut result = event.apply(&action, actor, &at, random().map_err(internal)?[..24].into(), delegate)?;
                result["revision"] = json!(event.revision);
                tx.execute("UPDATE events SET snapshot=?1 WHERE id=?2", params![encode(&event)?, id]).map_err(internal)?;
                result
            }
        };
        tx.execute("INSERT INTO audit VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![actor.id, action.request_id, fingerprint, event_id, action.kind, at, body, encode(&response)?]).map_err(internal)?;
        tx.commit().map_err(internal)?;
        if action.kind == "user" { response["key"] = json!(make_invitation()?); }
        Ok(response)
    }
}

fn load_event(conn: &Connection, id: &str) -> Result<Event, Failure> {
    let value: Option<String> = conn.query_row("SELECT snapshot FROM events WHERE id=?1", [id], |r| r.get(0)).optional().map_err(internal)?;
    let mut event: Event = decode(&value.ok_or(MISSING)?)?;
    if event.has_legacy_attempts() {
        let mut stmt = conn.prepare(
            "SELECT json_extract(response, '$.attempt'), at, json_extract(response, '$.revision')
             FROM audit WHERE event=?1 AND kind='attempt'",
        ).map_err(internal)?;
        let rows = stmt.query_map([id], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))
            .map_err(internal)?;
        let metadata = rows.collect::<Result<HashMap<String, (String, u64)>, _>>().map_err(internal)?;
        event.restore_attempt_metadata(&metadata);
    }
    Ok(event)
}

fn timestamp(conn: &Connection) -> Result<String, Failure> {
    conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| row.get(0)).map_err(internal)
}

fn with_profile(conn: &Connection, mut data: Value) -> Result<Value, Failure> {
    if let Some(name) = data["profile"].as_str().filter(|name| !name.is_empty()) {
        let stored: String = conn.query_row("SELECT data FROM profiles WHERE name=?1", [name], |r| r.get(0))
            .optional().map_err(internal)?.ok_or(MISSING)?;
        let profile: Value = decode(&stored)?;
        for field in ["season", "references", "checklist"] {
            data[field] = profile[field].clone();
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(std::path::PathBuf);

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn open_store() -> (TestDirectory, Store, Actor, String) {
        let dir = TestDirectory(std::env::temp_dir().join(format!("fta-wp1-{}", random().unwrap())));
        let store = Store::open(&dir.0, "demo").unwrap();
        let key = fs::read_to_string(dir.0.join("demo.operator-key")).unwrap().trim().to_owned();
        let operator = store.actor(&key).unwrap();
        (dir, store, operator, key)
    }

    #[test]
    fn auto_backup_keeps_only_the_newest_automatic_copies() {
        let (dir, store, _, _) = open_store();
        let manual = store.backup().unwrap();
        let mut made = Vec::new();
        for _ in 0..4 {
            made.push(store.auto_backup(2).unwrap());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Compare names: the store reports canonical paths (/private/var on macOS, \\?\ on Windows).
        let name = |path: &PathBuf| path.file_name().unwrap().to_owned();
        let left: Vec<_> = fs::read_dir(dir.0.join("backups")).unwrap()
            .map(|entry| entry.unwrap().file_name()).collect();
        assert!(left.contains(&name(&manual)), "manual backups are never pruned");
        assert!(left.contains(&name(&made[2])) && left.contains(&name(&made[3])));
        assert_eq!(left.len(), 3);
    }

    #[test]
    fn backups_carry_a_copy_of_the_photos() {
        let (dir, store, _, _) = open_store();
        store.backup().unwrap();
        assert!(!dir.0.join("backups/photos").exists(), "no photos, no folder");
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        let id = store.save_photo(&jpeg).unwrap();
        store.auto_backup(48).unwrap();
        let copy = dir.0.join(format!("backups/photos/{id}.jpg"));
        assert_eq!(fs::read(&copy).unwrap(), jpeg);
        #[cfg(unix)]
        assert_eq!(fs::metadata(&copy).unwrap().permissions().mode() & 0o777, 0o600);
        let second = store.save_photo(&jpeg).unwrap();
        store.backup().unwrap();
        assert_eq!(fs::read_dir(dir.0.join("backups/photos")).unwrap().count(), 2);
        assert!(dir.0.join(format!("backups/photos/{second}.jpg")).exists());
    }

    fn action(kind: &str, event: Option<&str>, revision: Option<u64>, data: Value) -> Action {
        Action {
            kind: kind.into(), event: event.map(str::to_owned), revision,
            request_id: random().unwrap(), data,
        }
    }

    #[test]
    fn system_attempt_and_match_state_use_current_revision_and_audit() {
        let (_dir, mut store, fta, key) = open_store();
        let created = store.action(&fta, &key, action("create", None, None, json!({
            "name":"Demo","season":"BIOBUZZ","timezone":"America/Monterrey"
        }))).unwrap();
        let id = created["event"].as_str().unwrap();
        store.action(&fta, &key, action("field", Some(id), Some(0), json!({"name":"FIELD 1"}))).unwrap();
        let field = serde_json::to_value(store.event(id).unwrap()).unwrap()["fields"][0]["id"].clone();
        let data = json!({"field":field,"label":"Q12","teams":["001",null,null,null],"source":"FTC_LIVE"});
        assert_eq!(store.action(&fta, &key, action("attempt", Some(id), Some(1), data.clone())), Err(DENIED));
        let loaded = store.system_action(id, "attempt", data.clone()).unwrap();
        assert_eq!(loaded["revision"], 2);
        assert_eq!(store.system_action(id, "attempt", data).unwrap(), loaded);
        assert_eq!(store.source_target(1).unwrap(), Some((id.to_owned(), field.as_str().unwrap().to_owned())));
        assert_eq!(store.system_action(id, "match_state", json!({
            "field":field,"label":"Q11","state":"STARTED"
        })), Err(CONFLICT));
        let data = json!({"field":field,"label":"Q12","state":"STARTED","at_ms":1_700_000_000_222_i64});
        assert_eq!(store.action(&fta, &key, action("match_state", Some(id), Some(2), data.clone())), Err(DENIED));
        assert_eq!(store.system_action(id, "match_state", data).unwrap()["revision"], 3);
        let snapshot = serde_json::to_value(store.event(id).unwrap()).unwrap();
        assert_eq!(snapshot["fields"][0]["attempts"][0]["source"], "FTC_LIVE");
        assert_eq!(snapshot["fields"][0]["attempts"].as_array().unwrap().len(), 1);
        assert_eq!(snapshot["fields"][0]["attempts"][0]["match_state"], "STARTED");
        assert_eq!(snapshot["fields"][0]["attempts"][0]["match_started_at"], "2023-11-14T22:13:20.222Z");
        let audited: i64 = store.conn.query_row(
            "SELECT count(*) FROM audit WHERE actor='system:ftclive' AND event=?1 AND kind IN ('attempt','match_state')",
            [id], |row| row.get(0),
        ).unwrap();
        assert_eq!(audited, 3);
    }

    #[tokio::test]
    async fn dispatcher_routes_a_load_by_field_suffix_without_creating_a_duplicate() {
        let (_dir, mut store, fta, key) = open_store();
        let created = store.action(&fta, &key, action("create", None, None, json!({
            "name":"Demo","season":"BIOBUZZ","timezone":"America/Monterrey",
        }))).unwrap();
        let id = created["event"].as_str().unwrap();
        for (revision, name) in ["FIELD 1", "FIELD 2"].into_iter().enumerate() {
            store.action(&fta, &key, action(
                "field", Some(id), Some(revision as u64), json!({"name":name}),
            )).unwrap();
        }
        let (tx, rx) = tokio::sync::mpsc::channel(3);
        let store = std::sync::Arc::new(std::sync::Mutex::new(store));
        let external = Default::default();
        for field in [Some(2), Some(2), None] {
            tx.send(crate::sources::SourceEvent::MatchLoad {
                field, label:"Q12".into(), teams:[Some("001".into()), None, None, None],
            }).await.unwrap();
        }
        drop(tx);
        crate::consume_sources(rx, std::sync::Arc::clone(&store), external, std::sync::Arc::new(tokio::sync::watch::channel(0u64).0), None).await;
        let event = store.lock().unwrap().event(id).unwrap();
        let view = serde_json::to_value(event).unwrap();
        // The repeated FIELD 2 load is not duplicated; the field-0 load goes to FIELD 1 (default).
        assert_eq!(view["revision"], 4);
        assert_eq!(view["fields"][0]["attempts"].as_array().unwrap().len(), 1);
        assert_eq!(view["fields"][1]["attempts"].as_array().unwrap().len(), 1);
        assert_eq!(view["fields"][1]["ftclive_loaded"]["teams"][0], "001");
    }

    #[tokio::test]
    async fn dispatcher_routes_loads_to_any_field_number() {
        let (_dir, mut store, fta, key) = open_store();
        let created = store.action(&fta, &key, action("create", None, None, json!({
            "name":"Demo","season":"BIOBUZZ","timezone":"America/Monterrey",
        }))).unwrap();
        let id = created["event"].as_str().unwrap();
        let names = ["FIELD 1", "FIELD 2", "FIELD 3", "FIELD 10"];
        for (revision, name) in names.into_iter().enumerate() {
            store.action(&fta, &key, action(
                "field", Some(id), Some(revision as u64), json!({"name":name}),
            )).unwrap();
        }
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let store = std::sync::Arc::new(std::sync::Mutex::new(store));
        for (field, label) in [(3, "Q7"), (10, "Q8")] {
            tx.send(crate::sources::SourceEvent::MatchLoad {
                field: Some(field), label: label.into(), teams: [Some("001".into()), None, None, None],
            }).await.unwrap();
        }
        drop(tx);
        crate::consume_sources(rx, std::sync::Arc::clone(&store), Default::default(), std::sync::Arc::new(tokio::sync::watch::channel(0u64).0), None).await;
        let view = serde_json::to_value(store.lock().unwrap().event(id).unwrap()).unwrap();
        let labels: Vec<Vec<&str>> = (0..4).map(|i| view["fields"][i]["attempts"].as_array().unwrap()
            .iter().map(|a| a["label"].as_str().unwrap()).collect()).collect();
        assert_eq!(labels, [vec![], vec![], vec!["Q7"], vec!["Q8"]]);
    }

    #[test]
    fn v1_sqlite_snapshot_loads_with_v2_defaults_and_legacy_check() {
        let (_dir, store, _, _) = open_store();
        let old = json!({
            "id":"v1","name":"Evento anterior","season":"BIOBUZZ","timezone":"America/Monterrey",
            "references":"","checklist":"","archived":false,"revision":3,"scratch":[{
                "actor":{"id":"operator","name":"FTA","role":"FTA","event":null},
                "at":"2026-11-27T10:01:00.000Z","source":"MANUAL","text":"Nota anterior"
            }],
            "fields":[{
                "id":"f1","name":"FIELD 1","owner":"FTA","delegate":null,"return_requested":false,
                "issues":[{
                    "id":"i1","attempt":"a1","station":1,"team":"002","nexus_ref":null,
                    "closed":false,"assignee":null,"observations":[{
                        "actor":{"id":"operator","name":"FTA","role":"FTA","event":null},
                        "at":"2026-11-27T10:02:00.000Z","source":"MANUAL","text":"Excepción anterior"
                    }]
                }],"timeline":[],"attempts":[{
                    "id":"a1","label":"Q1","stations":[
                        {"team":"001","check":{
                            "actor":{"id":"operator","name":"FTA","role":"FTA","event":null},
                            "at":"2026-11-27T10:01:00.000Z","source":"MANUAL","text":"CHECK_OK"
                        }},
                        {"team":"002","check":null},{"team":null,"check":null},{"team":null,"check":null}
                    ]
                }]
            }]
        });
        store.conn.execute("INSERT INTO events VALUES ('v1', ?1)", [old.to_string()]).unwrap();
        store.conn.execute(
            "INSERT INTO audit VALUES ('operator','test','test','v1','attempt',
                '2026-11-27T10:00:00.000Z','{}','{\"attempt\":\"a1\",\"revision\":2}')",
            [],
        ).unwrap();
        let ctx = crate::domain::ViewContext {
            mode: "DEMO".into(), external: json!({}), external_revision: 0, uninspected: vec![],
            now: "2026-11-27T11:00:00.000Z".into(), schedule: vec![], ftclive_since: None,
        };
        let view = store.event("v1").unwrap().view(Role::Fta, &ctx);
        let fixture: Value = serde_json::from_str(include_str!("../tests/fixtures/event-v2.json")).unwrap();
        assert_eq!(view["checklists"], fixture["checklists"]);
        assert_eq!(view["fields"][0]["session_check"]["items"].as_array().unwrap().len(), 6);
        assert_eq!(view["fields"][0]["session_check"]["complete"], false);
        let current = &view["fields"][0]["current"];
        assert_eq!(current["created_at"], "2026-11-27T10:00:00.000Z");
        assert_eq!(current["source"], "MANUAL");
        assert_eq!(current["match_state"], Value::Null);
        assert_eq!(current["stations"][0]["status"], "READY");
        assert_eq!(current["stations"][1]["status"], "ISSUE");
        assert_eq!(current["stations"][1]["issue"], json!({"category":"OTHER","text":"Excepción anterior"}));
        assert_eq!(view["fields"][0]["issues"][0]["category"], "OTHER");
        assert_eq!(current["stations"][1]["bypass"], false);
        assert!(view["scratch"][0].get("team").is_none());
        let version: i64 = store.conn.pragma_query_value(None, "user_version", |row| row.get(0)).unwrap();
        assert_eq!(version, 1);
    }
}
