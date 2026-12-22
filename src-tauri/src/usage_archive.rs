use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const ARCHIVE_DB_FILE_NAME: &str = "codex-session-archive.sqlite3";
const ZSTD_LEVEL: i32 = 3;

pub(crate) fn default_archive_db_path() -> Result<PathBuf, String> {
    Ok(crate::app_paths::app_data_dir_without_tauri()?.join(ARCHIVE_DB_FILE_NAME))
}

fn open_archive_db(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建归档目录 {}: {e}", parent.display()))?;
    }
    let conn = Connection::open(path)
        .map_err(|e| format!("无法打开归档数据库 {}: {e}", path.display()))?;
    conn.execute_batch(
        "
        PRAGMA busy_timeout = 5000;
        PRAGMA journal_mode = WAL;
        CREATE TABLE IF NOT EXISTS token_sessions (
            session_id TEXT PRIMARY KEY,
            updated_at INTEGER NOT NULL,
            event_count INTEGER NOT NULL,
            payload_zst BLOB NOT NULL
        );
        CREATE TABLE IF NOT EXISTS analytics_sessions (
            session_id TEXT PRIMARY KEY,
            updated_at INTEGER NOT NULL,
            event_count INTEGER NOT NULL,
            payload_zst BLOB NOT NULL
        );
        ",
    )
    .map_err(|e| format!("初始化归档表失败: {e}"))?;
    Ok(conn)
}

fn encode_zst<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let json = serde_json::to_vec(value).map_err(|e| format!("序列化归档记录失败: {e}"))?;
    zstd::encode_all(json.as_slice(), ZSTD_LEVEL).map_err(|e| format!("压缩归档记录失败: {e}"))
}

fn decode_zst<T: DeserializeOwned>(blob: &[u8]) -> Result<T, String> {
    let raw = zstd::decode_all(blob).map_err(|e| format!("解压归档记录失败: {e}"))?;
    serde_json::from_slice(&raw).map_err(|e| format!("解析归档记录失败: {e}"))
}

fn sync_sessions_in_table<T>(
    db_path: &Path,
    table: &str,
    live_sessions: &[(String, i64, usize, &T)],
) -> Result<Vec<T>, String>
where
    T: Serialize + DeserializeOwned,
{
    let mut conn = open_archive_db(db_path)?;
    let existing = load_fingerprints(&conn, table)?;

    let mut live_ids = HashSet::with_capacity(live_sessions.len());
    {
        let tx = conn
            .transaction()
            .map_err(|e| format!("开启归档事务失败: {e}"))?;
        let upsert_sql = format!(
            "INSERT INTO {table} (session_id, updated_at, event_count, payload_zst)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(session_id) DO UPDATE SET
               updated_at = excluded.updated_at,
               event_count = excluded.event_count,
               payload_zst = excluded.payload_zst"
        );
        let mut upsert = tx
            .prepare(&upsert_sql)
            .map_err(|e| format!("准备归档写入失败: {e}"))?;

        for (session_id, updated_at, event_count, payload) in live_sessions {
            live_ids.insert(session_id.as_str());
            if *event_count == 0 {
                continue;
            }
            let fp = (*updated_at, *event_count as i64);
            if existing.get(session_id) == Some(&fp) {
                continue;
            }
            let blob = encode_zst(payload)?;
            upsert
                .execute(params![session_id, updated_at, *event_count as i64, blob])
                .map_err(|e| format!("写入归档失败: {e}"))?;
        }
        drop(upsert);
        tx.commit().map_err(|e| format!("提交归档事务失败: {e}"))?;
    }

    let select_sql = format!("SELECT session_id, payload_zst FROM {table}");
    let mut stmt = conn
        .prepare(&select_sql)
        .map_err(|e| format!("读取归档失败: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|e| format!("遍历归档失败: {e}"))?;

    let mut missing_live = Vec::new();
    for row in rows {
        let (session_id, blob) = row.map_err(|e| format!("解析归档行失败: {e}"))?;
        if live_ids.contains(session_id.as_str()) {
            continue;
        }
        if let Ok(payload) = decode_zst::<T>(&blob) {
            missing_live.push(payload);
        }
    }
    Ok(missing_live)
}

pub(crate) fn sync_token_sessions<T>(
    db_path: &Path,
    live_sessions: &[(String, i64, usize, &T)],
) -> Result<Vec<T>, String>
where
    T: Serialize + DeserializeOwned,
{
    sync_sessions_in_table(db_path, "token_sessions", live_sessions)
}

pub(crate) fn sync_analytics_sessions<T>(
    db_path: &Path,
    live_sessions: &[(String, i64, usize, &T)],
) -> Result<Vec<T>, String>
where
    T: Serialize + DeserializeOwned,
{
    sync_sessions_in_table(db_path, "analytics_sessions", live_sessions)
}

pub(crate) fn delete_archived_session(db_path: &Path, session_id: &str) -> Result<(), String> {
    if !db_path.exists() {
        return Ok(());
    }
    let conn = open_archive_db(db_path)?;
    conn.execute(
        "DELETE FROM token_sessions WHERE session_id = ?1",
        params![session_id],
    )
    .map_err(|e| format!("删除 token 归档会话失败: {e}"))?;
    conn.execute(
        "DELETE FROM analytics_sessions WHERE session_id = ?1",
        params![session_id],
    )
    .map_err(|e| format!("删除分析归档会话失败: {e}"))?;
    Ok(())
}

fn load_fingerprints(conn: &Connection, table: &str) -> Result<HashMap<String, (i64, i64)>, String> {
    let sql = format!("SELECT session_id, updated_at, event_count FROM {table}");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("读取归档指纹失败: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| format!("遍历归档指纹失败: {e}"))?;
    let mut map = HashMap::new();
    for row in rows {
        let (sid, updated_at, count) = row.map_err(|e| format!("解析归档指纹失败: {e}"))?;
        map.insert(sid, (updated_at, count));
    }
    Ok(map)
}
