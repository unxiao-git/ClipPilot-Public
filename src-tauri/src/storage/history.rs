use crate::storage::database;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const MAX_PREVIEW_CHARS: usize = 160;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardItemKind {
    Text,
    Image,
}

impl ClipboardItemKind {
    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text)
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "image" => Self::Image,
            _ => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryItem {
    pub id: i64,
    pub kind: ClipboardItemKind,
    pub content: Option<String>,
    pub image_path: Option<String>,
    pub preview: String,
    pub content_hash: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NewClipboardHistoryItem {
    pub kind: ClipboardItemKind,
    pub content: Option<String>,
    pub image_path: Option<String>,
    pub preview: String,
    pub content_hash: String,
}

#[derive(Debug, Clone)]
pub struct InsertResult {
    pub id: i64,
    pub removed_image_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DeleteResult {
    pub deleted: bool,
    pub removed_image_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ClearResult {
    pub deleted_count: usize,
    pub removed_image_paths: Vec<String>,
}

pub fn new_text_item(content: String) -> NewClipboardHistoryItem {
    NewClipboardHistoryItem {
        kind: ClipboardItemKind::Text,
        preview: preview_text(&content),
        content_hash: text_hash(&content),
        content: Some(content),
        image_path: None,
    }
}

pub fn new_image_item(
    image_path: String,
    width: u32,
    height: u32,
    content_hash: String,
) -> NewClipboardHistoryItem {
    NewClipboardHistoryItem {
        kind: ClipboardItemKind::Image,
        preview: format!("\u{56fe}\u{7247} {width}\u{00d7}{height}"),
        content_hash,
        content: None,
        image_path: Some(image_path),
    }
}

pub fn list(
    database_path: &Path,
    query: Option<&str>,
    limit: usize,
) -> rusqlite::Result<Vec<ClipboardHistoryItem>> {
    let connection = database::open_connection(database_path)?;
    let limit = limit.max(1) as i64;
    let keyword = query.map(str::trim).filter(|value| !value.is_empty());

    if let Some(keyword) = keyword {
        let pattern = format!("%{keyword}%");
        let mut statement = connection.prepare(
            "
            SELECT id, kind, content, image_path, preview, content_hash, created_at
            FROM clipboard_items
            WHERE preview LIKE ?1 OR content LIKE ?1
            ORDER BY created_at DESC, id DESC
            LIMIT ?2
            ",
        )?;
        let items = statement
            .query_map(params![pattern, limit], map_history_item)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        return Ok(items);
    }

    let mut statement = connection.prepare(
        "
        SELECT id, kind, content, image_path, preview, content_hash, created_at
        FROM clipboard_items
        ORDER BY created_at DESC, id DESC
        LIMIT ?1
        ",
    )?;
    let items = statement
        .query_map(params![limit], map_history_item)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(items)
}

pub fn get(database_path: &Path, id: i64) -> rusqlite::Result<Option<ClipboardHistoryItem>> {
    let connection = database::open_connection(database_path)?;

    connection
        .query_row(
            "
            SELECT id, kind, content, image_path, preview, content_hash, created_at
            FROM clipboard_items
            WHERE id = ?1
            LIMIT 1
            ",
            params![id],
            map_history_item,
        )
        .optional()
}

pub fn touch(database_path: &Path, id: i64) -> rusqlite::Result<()> {
    let connection = database::open_connection(database_path)?;

    connection.execute(
        "
        UPDATE clipboard_items
        SET created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1
        ",
        params![id],
    )?;

    Ok(())
}

pub fn insert(
    database_path: &Path,
    item: &NewClipboardHistoryItem,
    max_history_items: usize,
) -> rusqlite::Result<InsertResult> {
    let connection = database::open_connection(database_path)?;

    if let Some(existing_id) = find_existing_id(&connection, &item.content_hash)? {
        connection.execute(
            "
            UPDATE clipboard_items
            SET created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            WHERE id = ?1
            ",
            params![existing_id],
        )?;
        return Ok(InsertResult {
            id: existing_id,
            removed_image_paths: Vec::new(),
        });
    }

    connection.execute(
        "
        INSERT INTO clipboard_items (kind, content, image_path, preview, content_hash, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ",
        params![
            item.kind.as_str(),
            item.content.as_deref(),
            item.image_path.as_deref(),
            item.preview.as_str(),
            item.content_hash.as_str()
        ],
    )?;

    let inserted_id = connection.last_insert_rowid();
    let removed_image_paths = prune(&connection, max_history_items)?;

    Ok(InsertResult {
        id: inserted_id,
        removed_image_paths,
    })
}

pub fn enforce_limit(
    database_path: &Path,
    max_history_items: usize,
) -> rusqlite::Result<Vec<String>> {
    let connection = database::open_connection(database_path)?;
    prune(&connection, max_history_items)
}

pub fn delete(database_path: &Path, id: i64) -> rusqlite::Result<DeleteResult> {
    let connection = database::open_connection(database_path)?;
    let image_paths = image_paths_for_ids(&connection, &[id])?;
    let changed = connection.execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])?;
    let removed_image_paths = unreferenced_image_paths(&connection, image_paths)?;

    Ok(DeleteResult {
        deleted: changed > 0,
        removed_image_paths,
    })
}

pub fn clear(database_path: &Path) -> rusqlite::Result<ClearResult> {
    let connection = database::open_connection(database_path)?;
    let image_paths = all_image_paths(&connection)?;
    let deleted_count = connection.execute("DELETE FROM clipboard_items", [])?;

    Ok(ClearResult {
        deleted_count,
        removed_image_paths: image_paths,
    })
}

fn find_existing_id(connection: &Connection, content_hash: &str) -> rusqlite::Result<Option<i64>> {
    connection
        .query_row(
            "SELECT id FROM clipboard_items WHERE content_hash = ?1 LIMIT 1",
            params![content_hash],
            |row| row.get(0),
        )
        .optional()
}

fn prune(connection: &Connection, max_history_items: usize) -> rusqlite::Result<Vec<String>> {
    let max_history_items = max_history_items.max(1) as i64;
    let removed_ids = pruned_ids(connection, max_history_items)?;
    let image_paths = image_paths_for_ids(connection, &removed_ids)?;

    connection.execute(
        "
        DELETE FROM clipboard_items
        WHERE id IN (
            SELECT id
            FROM clipboard_items
            ORDER BY created_at DESC, id DESC
            LIMIT -1 OFFSET ?1
        )
        ",
        params![max_history_items],
    )?;

    unreferenced_image_paths(connection, image_paths)
}

fn pruned_ids(connection: &Connection, max_history_items: i64) -> rusqlite::Result<Vec<i64>> {
    let mut statement = connection.prepare(
        "
        SELECT id
        FROM clipboard_items
        ORDER BY created_at DESC, id DESC
        LIMIT -1 OFFSET ?1
        ",
    )?;

    let ids = statement
        .query_map(params![max_history_items], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(ids)
}

fn image_paths_for_ids(connection: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<String>> {
    let mut image_paths = Vec::new();

    for id in ids {
        if let Some(image_path) = connection
            .query_row(
                "SELECT image_path FROM clipboard_items WHERE id = ?1 AND image_path IS NOT NULL",
                params![id],
                |row| row.get::<_, String>(0),
            )
            .optional()?
        {
            image_paths.push(image_path);
        }
    }

    Ok(image_paths)
}

fn all_image_paths(connection: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(
        "
        SELECT image_path
        FROM clipboard_items
        WHERE image_path IS NOT NULL
        ",
    )?;

    let image_paths = statement
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(image_paths)
}

fn unreferenced_image_paths(
    connection: &Connection,
    image_paths: Vec<String>,
) -> rusqlite::Result<Vec<String>> {
    let mut unreferenced = Vec::new();

    for image_path in image_paths {
        let reference_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM clipboard_items WHERE image_path = ?1",
            params![image_path],
            |row| row.get(0),
        )?;

        if reference_count == 0 {
            unreferenced.push(image_path);
        }
    }

    Ok(unreferenced)
}

fn map_history_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClipboardHistoryItem> {
    let kind: String = row.get(1)?;

    Ok(ClipboardHistoryItem {
        id: row.get(0)?,
        kind: ClipboardItemKind::from_str(&kind),
        content: row.get(2)?,
        image_path: row.get(3)?,
        preview: row.get(4)?,
        content_hash: row.get(5)?,
        created_at: row.get(6)?,
    })
}

fn preview_text(content: &str) -> String {
    let mut preview: String = content.chars().take(MAX_PREVIEW_CHARS).collect();

    if content.chars().count() > MAX_PREVIEW_CHARS {
        preview.push('\u{2026}');
    }

    preview
}

fn text_hash(content: &str) -> String {
    let hash = stable_hash(content.as_bytes());
    format!("text:{hash:016x}")
}

pub fn image_hash(rgba: &[u8], width: u32, height: u32) -> String {
    let mut bytes = Vec::with_capacity(rgba.len() + 8);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rgba);
    format!("image:{:016x}", stable_hash(&bytes))
}

fn stable_hash(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(14_695_981_039_346_656_037u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(1_099_511_628_211)
        })
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use crate::storage::database;

    use super::{enforce_limit, insert, list, new_image_item, new_text_item};

    fn test_database_path(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();

        std::env::temp_dir().join(format!("clippilot-{name}-{unique}.db"))
    }

    #[test]
    fn enforce_limit_prunes_old_text_records() {
        let database_path = test_database_path("history-prune-text");
        database::initialize(&database_path).expect("initialize database");

        insert(&database_path, &new_text_item("alpha".to_string()), 10).expect("insert alpha");
        insert(&database_path, &new_text_item("beta".to_string()), 10).expect("insert beta");
        insert(&database_path, &new_text_item("gamma".to_string()), 10).expect("insert gamma");

        let removed = enforce_limit(&database_path, 2).expect("enforce limit");
        let items = list(&database_path, None, 10).expect("list items");

        assert!(removed.is_empty());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].preview, "gamma");
        assert_eq!(items[1].preview, "beta");

        let _ = fs::remove_file(database_path);
    }

    #[test]
    fn enforce_limit_returns_unreferenced_image_paths() {
        let database_path = test_database_path("history-prune-image");
        database::initialize(&database_path).expect("initialize database");

        insert(
            &database_path,
            &new_image_item(
                "clipboard-images/a.png".to_string(),
                10,
                10,
                "image:a".to_string(),
            ),
            10,
        )
        .expect("insert image a");
        insert(
            &database_path,
            &new_image_item(
                "clipboard-images/b.png".to_string(),
                20,
                20,
                "image:b".to_string(),
            ),
            10,
        )
        .expect("insert image b");

        let removed = enforce_limit(&database_path, 1).expect("enforce limit");
        let items = list(&database_path, None, 10).expect("list items");

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].preview, "\u{56fe}\u{7247} 20\u{00d7}20");
        assert_eq!(
            removed,
            vec!["clipboard-images/a.png".to_string()]
        );

        let _ = fs::remove_file(database_path);
    }
}
