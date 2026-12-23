use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("Access point not found")]
    NotFound,
}

#[derive(Debug, Clone)]
pub struct ApRecord {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub host: String,
    pub password: String,
    pub sort_order: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApPublic {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub host: String,
    pub sort_order: i64,
    pub created_at: String,
}

impl From<&ApRecord> for ApPublic {
    fn from(r: &ApRecord) -> Self {
        Self {
            id: r.id,
            name: r.name.clone(),
            description: r.description.clone(),
            host: r.host.clone(),
            sort_order: r.sort_order,
            created_at: r.created_at.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateApInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub host: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateApInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub host: Option<String>,
    pub password: Option<String>,
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &str) -> Result<Self, DbError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS aps (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                host TEXT NOT NULL UNIQUE,
                password TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE IF NOT EXISTS client_notes (
                mac TEXT PRIMARY KEY,
                description TEXT NOT NULL DEFAULT '',
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            );",
        )?;
        // Migrations for existing DBs
        let _ = conn.execute(
            "ALTER TABLE aps ADD COLUMN description TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE aps ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            [],
        );
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn list_aps(&self) -> Result<Vec<ApRecord>, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, description, host, password, sort_order, created_at FROM aps ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ApRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    host: row.get(3)?,
                    password: row.get(4)?,
                    sort_order: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_ap(&self, id: i64) -> Result<ApRecord, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, description, host, password, sort_order, created_at FROM aps WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(ApRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                host: row.get(3)?,
                password: row.get(4)?,
                sort_order: row.get(5)?,
                created_at: row.get(6)?,
            })
        } else {
            Err(DbError::NotFound)
        }
    }

    pub fn create_ap(&self, input: CreateApInput) -> Result<ApRecord, DbError> {
        let host = normalize_host(&input.host);
        let conn = self.conn.lock().expect("db mutex poisoned");
        let next_order: i64 = conn
            .query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM aps", [], |r| {
                r.get(0)
            })
            .unwrap_or(1);
        conn.execute(
            "INSERT INTO aps (name, description, host, password, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                input.name.trim(),
                input.description.trim(),
                host,
                input.password,
                next_order
            ],
        )?;
        let id = conn.last_insert_rowid();
        drop(conn);
        self.get_ap(id)
    }

    pub fn reorder_aps(&self, ids: &[i64]) -> Result<(), DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        for (idx, id) in ids.iter().enumerate() {
            conn.execute(
                "UPDATE aps SET sort_order = ?1 WHERE id = ?2",
                params![(idx as i64) + 1, id],
            )?;
        }
        Ok(())
    }

    pub fn list_client_notes(&self) -> Result<HashMap<String, String>, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT mac, description FROM client_notes")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for r in rows {
            let (mac, desc) = r?;
            if !desc.is_empty() {
                map.insert(mac.to_uppercase(), desc);
            }
        }
        Ok(map)
    }

    pub fn set_client_note(&self, mac: &str, description: &str) -> Result<(), DbError> {
        let norm_mac = mac.trim().to_uppercase();
        let desc = description.trim();
        let conn = self.conn.lock().expect("db mutex poisoned");
        if desc.is_empty() {
            conn.execute("DELETE FROM client_notes WHERE mac = ?1", params![norm_mac])?;
        } else {
            conn.execute(
                "INSERT INTO client_notes (mac, description, updated_at)
                 VALUES (?1, ?2, datetime('now'))
                 ON CONFLICT(mac) DO UPDATE SET description = excluded.description, updated_at = datetime('now')",
                params![norm_mac, desc],
            )?;
        }
        Ok(())
    }

    pub fn update_ap(&self, id: i64, input: UpdateApInput) -> Result<ApRecord, DbError> {
        let existing = self.get_ap(id)?;
        let name = input
            .name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(existing.name);
        let description = input
            .description
            .map(|s| s.trim().to_string())
            .unwrap_or(existing.description);
        let host = input
            .host
            .map(|s| normalize_host(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or(existing.host);
        let password = input
            .password
            .filter(|s| !s.is_empty())
            .unwrap_or(existing.password);

        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE aps SET name = ?1, description = ?2, host = ?3, password = ?4 WHERE id = ?5",
            params![name, description, host, password, id],
        )?;
        drop(conn);
        self.get_ap(id)
    }

    pub fn delete_ap(&self, id: i64) -> Result<(), DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let changed = conn.execute("DELETE FROM aps WHERE id = ?1", params![id])?;
        if changed == 0 {
            Err(DbError::NotFound)
        } else {
            Ok(())
        }
    }
}

pub fn normalize_host(raw: &str) -> String {
    let s = raw.trim().trim_end_matches('/');
    if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("http://{s}")
    }
}
