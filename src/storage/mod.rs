//! Preferencias en SQLite: una tabla clave/valor.
use rusqlite::{Connection, Result};
use std::path::Path;

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute("CREATE TABLE IF NOT EXISTS prefs(key TEXT PRIMARY KEY, value TEXT NOT NULL)", [])?;
        Ok(Self(db))
    }
    pub fn get(&self, key: &str) -> String {
        self.0.query_row("SELECT value FROM prefs WHERE key=?1", [key], |r| r.get(0)).unwrap_or_default()
    }
    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO prefs VALUES(?1,?2)", [key, value])?;
        Ok(())
    }
}
