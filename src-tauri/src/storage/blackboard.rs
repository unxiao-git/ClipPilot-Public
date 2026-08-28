use crate::storage::database;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

const MAX_PREVIEW_CHARS: usize = 160;
const ACTIVE_STATUS: &str = "active";
const EXPIRED_STATUS: &str = "expired";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlackboardItem {
    pub id: i64,
    pub content: String,
    pub preview: String,
    pub board_date: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlackboardWorkspace {
    pub board_date: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlackboardStreamItem {
    pub id: i64,
    pub content: String,
    pub preview: String,
    pub content_hash: String,
    pub source: String,
    pub board_date: String,
    pub created_at: String,
    pub updated_at: String,
    pub last_used_at: Option<String>,
}

pub fn today_workspace(database_path: &Path) -> rusqlite::Result<BlackboardWorkspace> {
    let connection = database::open_connection(database_path)?;
    connection.execute(
        "
        INSERT OR IGNORE INTO blackboard_workspaces (board_date, content, created_at, updated_at)
        VALUES (date('now', 'localtime'), '', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ",
        [],
    )?;
    get_workspace(&connection)
}

pub fn save_today_workspace(
    database_path: &Path,
    content: &str,
) -> rusqlite::Result<BlackboardWorkspace> {
    let connection = database::open_connection(database_path)?;
    connection.execute(
        "
        INSERT INTO blackboard_workspaces (board_date, content, created_at, updated_at)
        VALUES (date('now', 'localtime'), ?1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ON CONFLICT(board_date) DO UPDATE SET
            content = excluded.content,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        ",
        params![content],
    )?;
    get_workspace(&connection)
}

pub fn clear_today_workspace(database_path: &Path) -> rusqlite::Result<BlackboardWorkspace> {
    save_today_workspace(database_path, "")
}

pub fn list_today_stream(database_path: &Path) -> rusqlite::Result<Vec<BlackboardStreamItem>> {
    let connection = database::open_connection(database_path)?;
    let mut statement = connection.prepare(
        "
        SELECT id, content, preview, content_hash, source, board_date, created_at, updated_at, last_used_at
        FROM blackboard_stream_items
        WHERE board_date = date('now', 'localtime')
        ORDER BY COALESCE(last_used_at, updated_at) DESC, id DESC
        ",
    )?;
    let items = statement
        .query_map([], map_stream_item)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(items)
}

pub fn add_today_stream_item(
    database_path: &Path,
    content: &str,
    source: &str,
) -> rusqlite::Result<BlackboardStreamItem> {
    let content = normalize_stream_content(content)?;
    let preview = preview_text(&content);
    let content_hash = text_hash(&content);
    let normalized_source = normalize_source(source);
    let connection = database::open_connection(database_path)?;

    connection.execute(
        "
        INSERT INTO blackboard_stream_items (content, preview, content_hash, source, board_date, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, date('now', 'localtime'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ON CONFLICT(board_date, content_hash) DO UPDATE SET
            content = excluded.content,
            preview = excluded.preview,
            source = excluded.source,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        ",
        params![content, preview, content_hash, normalized_source],
    )?;

    get_stream_item_by_hash(&connection, &content_hash)
}

pub fn stream_content(database_path: &Path, id: i64) -> rusqlite::Result<Option<String>> {
    let connection = database::open_connection(database_path)?;
    connection
        .query_row(
            "SELECT content FROM blackboard_stream_items WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
}

pub fn touch_stream_item(database_path: &Path, id: i64) -> rusqlite::Result<()> {
    let connection = database::open_connection(database_path)?;
    connection.execute(
        "
        UPDATE blackboard_stream_items
        SET last_used_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1
        ",
        params![id],
    )?;

    Ok(())
}

pub fn remove_stream_item(database_path: &Path, id: i64) -> rusqlite::Result<bool> {
    let connection = database::open_connection(database_path)?;
    let changed = connection.execute(
        "DELETE FROM blackboard_stream_items WHERE id = ?1",
        params![id],
    )?;

    Ok(changed > 0)
}

pub fn list_active(database_path: &Path) -> rusqlite::Result<Vec<BlackboardItem>> {
    let connection = database::open_connection(database_path)?;
    let mut statement = connection.prepare(
        "
        SELECT id, content, preview, board_date, status, created_at, updated_at, last_used_at
        FROM blackboard_items
        WHERE status = 'active'
        ORDER BY board_date DESC, COALESCE(last_used_at, updated_at) DESC, id DESC
        ",
    )?;
    let items = statement
        .query_map([], map_blackboard_item)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(items)
}

pub fn list_expired_candidates(database_path: &Path) -> rusqlite::Result<Vec<BlackboardItem>> {
    let connection = database::open_connection(database_path)?;
    let mut statement = connection.prepare(
        "
        SELECT id, content, preview, board_date, status, created_at, updated_at, last_used_at
        FROM blackboard_items
        WHERE status = 'active' AND board_date < date('now', 'localtime')
        ORDER BY board_date DESC, id DESC
        ",
    )?;
    let items = statement
        .query_map([], map_blackboard_item)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(items)
}

pub fn create(database_path: &Path, content: &str) -> rusqlite::Result<BlackboardItem> {
    let content = normalize_content(content)?;
    let preview = preview_text(&content);
    let connection = database::open_connection(database_path)?;

    connection.execute(
        "
        INSERT INTO blackboard_items (content, preview, board_date, status, created_at, updated_at)
        VALUES (?1, ?2, date('now', 'localtime'), 'active', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ",
        params![content, preview],
    )?;

    get(database_path, connection.last_insert_rowid())
}

pub fn update(database_path: &Path, id: i64, content: &str) -> rusqlite::Result<BlackboardItem> {
    let content = normalize_content(content)?;
    let preview = preview_text(&content);
    let connection = database::open_connection(database_path)?;
    let changed = connection.execute(
        "
        UPDATE blackboard_items
        SET content = ?1,
            preview = ?2,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?3 AND status = 'active'
        ",
        params![content, preview, id],
    )?;

    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }

    get(database_path, id)
}

pub fn expire(database_path: &Path, id: i64) -> rusqlite::Result<bool> {
    let connection = database::open_connection(database_path)?;
    let changed = connection.execute(
        "
        UPDATE blackboard_items
        SET status = ?1,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?2
        ",
        params![EXPIRED_STATUS, id],
    )?;

    Ok(changed > 0)
}

pub fn expire_many(database_path: &Path, ids: &[i64]) -> rusqlite::Result<usize> {
    let connection = database::open_connection(database_path)?;
    let mut changed = 0;

    for id in ids {
        changed += connection.execute(
            "
            UPDATE blackboard_items
            SET status = ?1,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            WHERE id = ?2
            ",
            params![EXPIRED_STATUS, id],
        )?;
    }

    Ok(changed)
}

pub fn keep_today(database_path: &Path, ids: &[i64]) -> rusqlite::Result<usize> {
    let connection = database::open_connection(database_path)?;
    let mut changed = 0;

    for id in ids {
        changed += connection.execute(
            "
            UPDATE blackboard_items
            SET board_date = date('now', 'localtime'),
                status = ?1,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            WHERE id = ?2
            ",
            params![ACTIVE_STATUS, id],
        )?;
    }

    Ok(changed)
}

pub fn content(database_path: &Path, id: i64) -> rusqlite::Result<Option<String>> {
    let connection = database::open_connection(database_path)?;
    connection
        .query_row(
            "SELECT content FROM blackboard_items WHERE id = ?1 AND status = 'active'",
            params![id],
            |row| row.get(0),
        )
        .optional()
}

pub fn touch(database_path: &Path, id: i64) -> rusqlite::Result<()> {
    let connection = database::open_connection(database_path)?;
    connection.execute(
        "
        UPDATE blackboard_items
        SET last_used_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1
        ",
        params![id],
    )?;

    Ok(())
}

fn get(database_path: &Path, id: i64) -> rusqlite::Result<BlackboardItem> {
    let connection = database::open_connection(database_path)?;
    connection.query_row(
        "
        SELECT id, content, preview, board_date, status, created_at, updated_at, last_used_at
        FROM blackboard_items
        WHERE id = ?1
        ",
        params![id],
        map_blackboard_item,
    )
}

fn get_workspace(connection: &Connection) -> rusqlite::Result<BlackboardWorkspace> {
    connection.query_row(
        "
        SELECT board_date, content, created_at, updated_at
        FROM blackboard_workspaces
        WHERE board_date = date('now', 'localtime')
        LIMIT 1
        ",
        [],
        |row| {
            Ok(BlackboardWorkspace {
                board_date: row.get(0)?,
                content: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
            })
        },
    )
}

fn get_stream_item_by_hash(
    connection: &Connection,
    content_hash: &str,
) -> rusqlite::Result<BlackboardStreamItem> {
    connection.query_row(
        "
        SELECT id, content, preview, content_hash, source, board_date, created_at, updated_at, last_used_at
        FROM blackboard_stream_items
        WHERE board_date = date('now', 'localtime') AND content_hash = ?1
        LIMIT 1
        ",
        params![content_hash],
        map_stream_item,
    )
}

fn normalize_content(content: &str) -> rusqlite::Result<String> {
    let normalized = content.trim();

    if normalized.is_empty() {
        return Err(rusqlite::Error::InvalidParameterName(
            "blackboard content is empty".to_string(),
        ));
    }

    Ok(normalized.to_string())
}

fn preview_text(content: &str) -> String {
    let normalized = content.trim().replace('\n', " ");
    let mut preview: String = normalized.chars().take(MAX_PREVIEW_CHARS).collect();

    if normalized.chars().count() > MAX_PREVIEW_CHARS {
        preview.push_str("...");
    }

    preview
}

fn normalize_stream_content(content: &str) -> rusqlite::Result<String> {
    let normalized = content.trim();

    if normalized.is_empty() {
        return Err(rusqlite::Error::InvalidParameterName(
            "blackboard stream content is empty".to_string(),
        ));
    }

    Ok(normalized.to_string())
}

fn normalize_source(source: &str) -> &'static str {
    match source {
        "history" => "history",
        "favorite" => "favorite",
        "manual" => "manual",
        _ => "clipboard",
    }
}

fn text_hash(content: &str) -> String {
    let hash = stable_hash(content.as_bytes());
    format!("text:{hash:016x}")
}

fn stable_hash(bytes: &[u8]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    bytes.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

fn map_blackboard_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<BlackboardItem> {
    Ok(BlackboardItem {
        id: row.get(0)?,
        content: row.get(1)?,
        preview: row.get(2)?,
        board_date: row.get(3)?,
        status: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        last_used_at: row.get(7)?,
    })
}

fn map_stream_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<BlackboardStreamItem> {
    Ok(BlackboardStreamItem {
        id: row.get(0)?,
        content: row.get(1)?,
        preview: row.get(2)?,
        content_hash: row.get(3)?,
        source: row.get(4)?,
        board_date: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        last_used_at: row.get(8)?,
    })
}
