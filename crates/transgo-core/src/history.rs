//! 本地 SQLite 历史记录存储。

use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::config::HistorySettings;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct NewHistoryEntry {
    pub source_text: String,
    pub translated_text: String,
    pub engine_id: String,
    pub from_lang: Option<String>,
    pub to_lang: Option<String>,
    pub elapsed_ms: Option<f64>,
    pub instruction: Option<String>,
    /// 测试或导入用：Unix 毫秒时间戳；None 使用当前时间。
    pub created_at_ms: Option<i64>,
}

impl NewHistoryEntry {
    pub fn new(
        source_text: impl Into<String>,
        translated_text: impl Into<String>,
        engine_id: impl Into<String>,
    ) -> Self {
        Self {
            source_text: source_text.into(),
            translated_text: translated_text.into(),
            engine_id: engine_id.into(),
            from_lang: None,
            to_lang: None,
            elapsed_ms: None,
            instruction: None,
            created_at_ms: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub id: i64,
    pub created_at: i64,
    pub source_text: String,
    pub translated_text: String,
    pub engine_id: String,
    pub from_lang: Option<String>,
    pub to_lang: Option<String>,
    pub elapsed_ms: Option<f64>,
    pub instruction: Option<String>,
}

pub struct HistoryStore {
    conn: Mutex<Connection>,
}

impl std::fmt::Debug for HistoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryStore").finish_non_exhaustive()
    }
}

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS history (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at      INTEGER NOT NULL,
  source_text     TEXT NOT NULL,
  translated_text TEXT NOT NULL,
  engine_id       TEXT NOT NULL,
  from_lang       TEXT,
  to_lang         TEXT,
  elapsed_ms      REAL,
  instruction     TEXT
);
CREATE INDEX IF NOT EXISTS idx_history_created_at ON history(created_at DESC);
"#;

impl HistoryStore {
    /// 打开（不存在则创建）历史数据库；遇到损坏文件时重命名为 `.bad` 并重建。
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        match open_and_init(path) {
            Ok(conn) => Ok(Self {
                conn: Mutex::new(conn),
            }),
            Err(err) if is_corruption_error(&err) => {
                let backup = path.with_extension("db.bad");
                let _ = fs::remove_file(&backup);
                if let Err(rename_err) = fs::rename(path, &backup) {
                    return Err(Error::history(
                        format!(
                            "历史数据库损坏，备份到 {} 失败：{rename_err}",
                            backup.display()
                        ),
                        format!(
                            "History database is corrupted and failed to back up to {}: {rename_err}",
                            backup.display()
                        ),
                    ));
                }
                for suffix in ["-wal", "-shm"] {
                    let side = path.with_file_name(format!(
                        "{}{suffix}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    let _ = fs::remove_file(side);
                }
                let conn = open_and_init(path).map_err(|e| {
                    Error::history(
                        format!("重建历史数据库失败：{e}"),
                        format!("Failed to rebuild history database: {e}"),
                    )
                })?;
                Ok(Self {
                    conn: Mutex::new(conn),
                })
            }
            Err(err) => Err(Error::history(
                format!("打开历史数据库 {} 失败：{err}", path.display()),
                format!("Failed to open history database {}: {err}", path.display()),
            )),
        }
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| {
            Error::history(
                format!("打开内存历史库失败：{e}"),
                format!("Failed to open in-memory history database: {e}"),
            )
        })?;
        conn.execute_batch(SCHEMA_SQL).map_err(|e| {
            Error::history(
                format!("初始化历史数据库结构失败：{e}"),
                format!("Failed to initialize history database schema: {e}"),
            )
        })?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// 写入一条历史。`settings.enabled = false` 时不写入并返回 `Ok(None)`；
    /// 写入后按保留策略清理旧记录。
    pub fn record(
        &self,
        settings: &HistorySettings,
        entry: &NewHistoryEntry,
    ) -> Result<Option<i64>> {
        if !settings.enabled {
            return Ok(None);
        }
        let created_at = entry.created_at_ms.unwrap_or_else(now_millis);
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO history (created_at, source_text, translated_text, engine_id, from_lang, to_lang, elapsed_ms, instruction)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                created_at,
                entry.source_text,
                entry.translated_text,
                entry.engine_id,
                entry.from_lang,
                entry.to_lang,
                entry.elapsed_ms,
                entry.instruction,
            ],
        )
        .map_err(|e| {
            Error::history(
                format!("写入历史记录失败：{e}"),
                format!("Failed to write history entry: {e}"),
            )
        })?;
        let id = conn.last_insert_rowid();
        prune_with_conn(&conn, settings, now_millis())?;
        Ok(Some(id))
    }

    /// 搜索历史（大小写不敏感子串匹配原文或译文），按时间倒序。
    pub fn list(&self, query: Option<&str>, limit: usize) -> Result<Vec<HistoryEntry>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.lock()?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<HistoryEntry> {
            Ok(HistoryEntry {
                id: row.get(0)?,
                created_at: row.get(1)?,
                source_text: row.get(2)?,
                translated_text: row.get(3)?,
                engine_id: row.get(4)?,
                from_lang: row.get(5)?,
                to_lang: row.get(6)?,
                elapsed_ms: row.get(7)?,
                instruction: row.get(8)?,
            })
        };
        let query_trimmed = query.map(str::trim).filter(|q| !q.is_empty());
        let mut entries = Vec::new();
        if let Some(q) = query_trimmed {
            let mut stmt = conn
                .prepare(
                    "SELECT id, created_at, source_text, translated_text, engine_id, from_lang, to_lang, elapsed_ms, instruction
                     FROM history
                     WHERE instr(lower(source_text), lower(?1)) > 0
                        OR instr(lower(translated_text), lower(?1)) > 0
                     ORDER BY created_at DESC, id DESC
                     LIMIT ?2",
                )
                .map_err(|e| {
                    Error::history(
                        format!("查询历史记录失败：{e}"),
                        format!("Failed to query history: {e}"),
                    )
                })?;
            let rows = stmt
                .query_map(params![q, limit as i64], map_row)
                .map_err(|e| {
                    Error::history(
                        format!("查询历史记录失败：{e}"),
                        format!("Failed to query history: {e}"),
                    )
                })?;
            for row in rows {
                entries.push(row.map_err(|e| {
                    Error::history(
                        format!("读取历史记录失败：{e}"),
                        format!("Failed to read history entry: {e}"),
                    )
                })?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, created_at, source_text, translated_text, engine_id, from_lang, to_lang, elapsed_ms, instruction
                     FROM history
                     ORDER BY created_at DESC, id DESC
                     LIMIT ?1",
                )
                .map_err(|e| {
                    Error::history(
                        format!("查询历史记录失败：{e}"),
                        format!("Failed to query history: {e}"),
                    )
                })?;
            let rows = stmt
                .query_map(params![limit as i64], map_row)
                .map_err(|e| {
                    Error::history(
                        format!("查询历史记录失败：{e}"),
                        format!("Failed to query history: {e}"),
                    )
                })?;
            for row in rows {
                entries.push(row.map_err(|e| {
                    Error::history(
                        format!("读取历史记录失败：{e}"),
                        format!("Failed to read history entry: {e}"),
                    )
                })?);
            }
        }
        Ok(entries)
    }

    pub fn count(&self) -> Result<u32> {
        let conn = self.lock()?;
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))
            .map_err(|e| {
                Error::history(
                    format!("统计历史记录失败：{e}"),
                    format!("Failed to count history entries: {e}"),
                )
            })?;
        Ok(count.max(0) as u32)
    }

    /// 清空全部历史，返回删除条数。
    pub fn clear(&self) -> Result<usize> {
        let conn = self.lock()?;
        let deleted = conn.execute("DELETE FROM history", []).map_err(|e| {
            Error::history(
                format!("清空历史记录失败：{e}"),
                format!("Failed to clear history: {e}"),
            )
        })?;
        Ok(deleted)
    }

    /// 按保留策略清理旧记录，返回删除条数。
    pub fn prune(&self, settings: &HistorySettings) -> Result<usize> {
        let conn = self.lock()?;
        prune_with_conn(&conn, settings, now_millis())
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| Error::history("历史数据库锁被污染", "History database lock is poisoned"))
    }
}

fn open_and_init(path: &Path) -> std::result::Result<Connection, rusqlite::Error> {
    let conn = Connection::open(path)?;
    conn.execute_batch(SCHEMA_SQL)?;
    Ok(conn)
}

fn prune_with_conn(conn: &Connection, settings: &HistorySettings, now_ms: i64) -> Result<usize> {
    let cutoff = now_ms - i64::from(settings.retention_days) * 86_400_000;
    let mut deleted = conn
        .execute("DELETE FROM history WHERE created_at < ?1", params![cutoff])
        .map_err(|e| {
            Error::history(
                format!("清理过期历史失败：{e}"),
                format!("Failed to prune expired history: {e}"),
            )
        })?;
    let deleted_over_limit = conn
        .execute(
            "DELETE FROM history WHERE id IN (
                SELECT id FROM history ORDER BY created_at DESC, id DESC LIMIT -1 OFFSET ?1
             )",
            params![i64::from(settings.max_entries)],
        )
        .map_err(|e| {
            Error::history(
                format!("清理超量历史失败：{e}"),
                format!("Failed to prune excess history: {e}"),
            )
        })?;
    deleted += deleted_over_limit;
    Ok(deleted)
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_corruption_error(err: &rusqlite::Error) -> bool {
    match err {
        rusqlite::Error::SqliteFailure(e, _) => {
            matches!(
                e.code,
                rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt
            )
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(enabled: bool, max_entries: u32, retention_days: u32) -> HistorySettings {
        HistorySettings {
            enabled,
            max_entries,
            retention_days,
        }
    }

    fn entry(src: &str, dst: &str, created: i64) -> NewHistoryEntry {
        let mut e = NewHistoryEntry::new(src, dst, "openai");
        e.created_at_ms = Some(created);
        e.from_lang = Some("zh".into());
        e.to_lang = Some("en".into());
        e.elapsed_ms = Some(12.5);
        e
    }

    #[test]
    fn record_disabled_and_enabled() {
        let store = HistoryStore::open_in_memory().unwrap();
        let disabled = settings(false, 500, 90);
        assert_eq!(store.record(&disabled, &entry("a", "b", 1)).unwrap(), None);
        assert_eq!(store.count().unwrap(), 0);

        let enabled = settings(true, 500, 90);
        let id = store
            .record(&enabled, &entry("你好", "Hello", now_millis()))
            .unwrap();
        assert_eq!(id, Some(1));
        assert_eq!(store.count().unwrap(), 1);
        let rows = store.list(None, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source_text, "你好");
        assert_eq!(rows[0].translated_text, "Hello");
        assert_eq!(rows[0].engine_id, "openai");
        assert_eq!(rows[0].from_lang.as_deref(), Some("zh"));
        assert_eq!(rows[0].to_lang.as_deref(), Some("en"));
        assert_eq!(rows[0].elapsed_ms, Some(12.5));
    }

    #[test]
    fn search_order_and_case_insensitive() {
        let store = HistoryStore::open_in_memory().unwrap();
        let cfg = settings(true, 500, 100_000);
        store
            .record(&cfg, &entry("Hello World", "你好世界", 100))
            .unwrap();
        store
            .record(&cfg, &entry("知识就是力量", "Knowledge is power", 200))
            .unwrap();
        store
            .record(&cfg, &entry("Good morning", "早上好", 300))
            .unwrap();

        let all = store.list(None, 10).unwrap();
        assert_eq!(
            all.iter()
                .map(|e| e.source_text.as_str())
                .collect::<Vec<_>>(),
            ["Good morning", "知识就是力量", "Hello World"]
        );
        assert_eq!(store.list(None, 1).unwrap().len(), 1);

        let hello = store.list(Some("hello"), 10).unwrap();
        assert_eq!(hello.len(), 1);
        assert_eq!(hello[0].source_text, "Hello World");

        let translated = store.list(Some("POWER"), 10).unwrap();
        assert_eq!(translated.len(), 1);
        assert_eq!(translated[0].source_text, "知识就是力量");

        assert!(store.list(Some("不存在"), 10).unwrap().is_empty());
        assert!(store.list(Some("  "), 10).unwrap().len() == 3);
        assert!(store.list(None, 0).unwrap().is_empty());
    }

    #[test]
    fn prune_retention_and_max_entries() {
        let now = now_millis();
        let day = 86_400_000i64;

        // retention：超过 30 天的旧记录被清理
        let store = HistoryStore::open_in_memory().unwrap();
        let wide = settings(true, 100, 100_000);
        store
            .record(&wide, &entry("old", "旧", now - 40 * day))
            .unwrap();
        store.record(&wide, &entry("new", "新", now)).unwrap();
        let removed = store.prune(&settings(true, 500, 30)).unwrap();
        assert_eq!(removed, 1);
        let rows = store.list(None, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source_text, "new");

        // 超量：保留最新 3 条
        let store3 = HistoryStore::open_in_memory().unwrap();
        for i in 0..5 {
            let mut e = entry(&format!("s{i}"), "t", now);
            e.created_at_ms = Some(now - i * 1000);
            store3.record(&settings(true, 3, 30), &e).unwrap();
        }
        let rows = store3.list(None, 10).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].source_text, "s0");
        assert_eq!(rows[2].source_text, "s2");

        // 插入即过期：record 自动清理
        let store4 = HistoryStore::open_in_memory().unwrap();
        store4
            .record(
                &settings(true, 500, 30),
                &entry("old", "旧", now - 40 * day),
            )
            .unwrap();
        assert_eq!(store4.count().unwrap(), 0);
    }

    #[test]
    fn clear_and_persistence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let cfg = settings(true, 500, 90);
        {
            let store = HistoryStore::open(&path).unwrap();
            store.record(&cfg, &entry("a", "b", now_millis())).unwrap();
            store
                .record(&cfg, &entry("c", "d", now_millis() + 1))
                .unwrap();
            assert_eq!(store.count().unwrap(), 2);
            assert_eq!(store.clear().unwrap(), 2);
            assert_eq!(store.count().unwrap(), 0);
            store
                .record(&cfg, &entry("persist", "保留", now_millis()))
                .unwrap();
        }
        let reopened = HistoryStore::open(&path).unwrap();
        let rows = reopened.list(None, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source_text, "persist");
    }

    #[test]
    fn corrupt_database_backed_up_and_recreated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        fs::write(&path, b"this is definitely not a sqlite database file").unwrap();
        let store = HistoryStore::open(&path).unwrap();
        assert_eq!(store.count().unwrap(), 0);
        let backup = path.with_extension("db.bad");
        assert!(backup.exists());
        assert!(fs::read(&backup)
            .unwrap()
            .starts_with(b"this is definitely"));
    }
}
