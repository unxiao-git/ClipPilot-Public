use crate::storage::database;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::storage::{history, tags, ClipboardItemKind};

const MAX_PREVIEW_CHARS: usize = 160;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteItem {
    pub id: i64,
    pub content: String,
    pub preview: String,
    pub source_history_id: Option<i64>,
    pub tags: Vec<tags::FavoriteTag>,
    pub created_at: String,
    pub updated_at: String,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FavoriteFilters<'a> {
    pub query: Option<&'a str>,
    pub tag_id: Option<i64>,
}

pub fn list(
    database_path: &Path,
    filters: FavoriteFilters<'_>,
) -> rusqlite::Result<Vec<FavoriteItem>> {
    let connection = database::open_connection(database_path)?;
    let query = filters
        .query
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut items = if let Some(query) = query {
        let pattern = format!("%{query}%");

        if let Some(tag_id) = filters.tag_id {
            let mut statement = connection.prepare(
                "
                SELECT DISTINCT f.id, f.content, f.preview, f.source_history_id,
                       f.created_at, f.updated_at, f.last_used_at
                FROM favorite_items f
                INNER JOIN favorite_item_tags fit ON fit.favorite_id = f.id
                INNER JOIN favorite_tags t ON t.id = fit.tag_id
                WHERE t.id = ?1 AND (f.content LIKE ?2 OR f.preview LIKE ?2)
                ORDER BY COALESCE(f.last_used_at, f.updated_at) DESC, f.id DESC
                ",
            )?;
            let rows = statement.query_map(params![tag_id, pattern], map_favorite_base)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            let mut statement = connection.prepare(
                "
                SELECT id, content, preview, source_history_id, created_at, updated_at, last_used_at
                FROM favorite_items
                WHERE content LIKE ?1 OR preview LIKE ?1
                ORDER BY COALESCE(last_used_at, updated_at) DESC, id DESC
                ",
            )?;
            let rows = statement.query_map(params![pattern], map_favorite_base)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        }
    } else if let Some(tag_id) = filters.tag_id {
        let mut statement = connection.prepare(
            "
            SELECT f.id, f.content, f.preview, f.source_history_id,
                   f.created_at, f.updated_at, f.last_used_at
            FROM favorite_items f
            INNER JOIN favorite_item_tags fit ON fit.favorite_id = f.id
            INNER JOIN favorite_tags t ON t.id = fit.tag_id
            WHERE t.id = ?1
            ORDER BY COALESCE(f.last_used_at, f.updated_at) DESC, f.id DESC
            ",
        )?;
        let rows = statement.query_map(params![tag_id], map_favorite_base)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    } else {
        let mut statement = connection.prepare(
            "
            SELECT id, content, preview, source_history_id, created_at, updated_at, last_used_at
            FROM favorite_items
            ORDER BY COALESCE(last_used_at, updated_at) DESC, id DESC
            ",
        )?;
        let rows = statement.query_map([], map_favorite_base)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    attach_tags(&connection, &mut items)?;
    Ok(items)
}
pub fn create_from_history(
    database_path: &Path,
    history_id: i64,
    tag_ids: &[i64],
) -> rusqlite::Result<FavoriteItem> {
    let history_item =
        history::get(database_path, history_id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;

    if history_item.kind != ClipboardItemKind::Text {
        return Err(rusqlite::Error::InvalidParameterName(
            "only text history can be favorited".to_string(),
        ));
    }

    let content = history_item
        .content
        .ok_or(rusqlite::Error::InvalidParameterName(
            "text history item has no content".to_string(),
        ))?;

    create(database_path, &content, Some(history_id), tag_ids)
}

pub fn create(
    database_path: &Path,
    content: &str,
    source_history_id: Option<i64>,
    tag_ids: &[i64],
) -> rusqlite::Result<FavoriteItem> {
    let content = normalize_content(content)?;
    let preview = preview_text(&content);
    let mut connection = database::open_connection(database_path)?;
    let transaction = connection.transaction()?;
    let tag_ids = tags::existing_ids(&transaction, tag_ids)?;

    if let Some(existing_id) = find_by_content(&transaction, &content)? {
        merge_tags(&transaction, existing_id, &tag_ids)?;
        transaction.execute(
            "
            UPDATE favorite_items
            SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            WHERE id = ?1
            ",
            params![existing_id],
        )?;
        transaction.commit()?;
        return get(database_path, existing_id);
    }

    transaction.execute(
        "
        INSERT INTO favorite_items (content, preview, source_history_id, created_at, updated_at)
        VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ",
        params![content, preview, source_history_id],
    )?;

    let id = transaction.last_insert_rowid();
    replace_tags(&transaction, id, &tag_ids)?;
    transaction.commit()?;

    get(database_path, id)
}

pub fn update(
    database_path: &Path,
    id: i64,
    content: &str,
    tag_ids: &[i64],
) -> rusqlite::Result<FavoriteItem> {
    let content = normalize_content(content)?;
    let preview = preview_text(&content);
    let mut connection = database::open_connection(database_path)?;
    let transaction = connection.transaction()?;
    let tag_ids = tags::existing_ids(&transaction, tag_ids)?;
    let changed = transaction.execute(
        "
        UPDATE favorite_items
        SET content = ?1,
            preview = ?2,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?3
        ",
        params![content, preview, id],
    )?;

    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }

    replace_tags(&transaction, id, &tag_ids)?;
    transaction.commit()?;

    get(database_path, id)
}

pub fn delete(database_path: &Path, id: i64) -> rusqlite::Result<bool> {
    let mut connection = database::open_connection(database_path)?;
    let transaction = connection.transaction()?;
    transaction.execute(
        "DELETE FROM favorite_item_tags WHERE favorite_id = ?1",
        params![id],
    )?;
    let changed = transaction.execute("DELETE FROM favorite_items WHERE id = ?1", params![id])?;
    transaction.commit()?;

    Ok(changed > 0)
}

pub fn get(database_path: &Path, id: i64) -> rusqlite::Result<FavoriteItem> {
    let connection = database::open_connection(database_path)?;
    let mut item = connection.query_row(
        "
        SELECT id, content, preview, source_history_id, created_at, updated_at, last_used_at
        FROM favorite_items
        WHERE id = ?1
        ",
        params![id],
        map_favorite_base,
    )?;

    attach_tags(&connection, std::slice::from_mut(&mut item))?;
    Ok(item)
}

pub fn content(database_path: &Path, id: i64) -> rusqlite::Result<Option<String>> {
    let connection = database::open_connection(database_path)?;
    connection
        .query_row(
            "SELECT content FROM favorite_items WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
}

pub fn touch(database_path: &Path, id: i64) -> rusqlite::Result<()> {
    let connection = database::open_connection(database_path)?;
    connection.execute(
        "
        UPDATE favorite_items
        SET last_used_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1
        ",
        params![id],
    )?;

    Ok(())
}

fn replace_tags(
    connection: &Connection,
    favorite_id: i64,
    tag_ids: &[i64],
) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM favorite_item_tags WHERE favorite_id = ?1",
        params![favorite_id],
    )?;

    for tag_id in tag_ids {
        connection.execute(
            "
            INSERT OR IGNORE INTO favorite_item_tags (favorite_id, tag_id)
            VALUES (?1, ?2)
            ",
            params![favorite_id, tag_id],
        )?;
    }

    Ok(())
}

fn merge_tags(connection: &Connection, favorite_id: i64, tag_ids: &[i64]) -> rusqlite::Result<()> {
    for tag_id in tag_ids {
        connection.execute(
            "
            INSERT OR IGNORE INTO favorite_item_tags (favorite_id, tag_id)
            VALUES (?1, ?2)
            ",
            params![favorite_id, tag_id],
        )?;
    }

    Ok(())
}

fn find_by_content(connection: &Connection, content: &str) -> rusqlite::Result<Option<i64>> {
    connection
        .query_row(
            "
            SELECT id
            FROM favorite_items
            WHERE content = ?1
            ORDER BY id ASC
            LIMIT 1
            ",
            params![content],
            |row| row.get(0),
        )
        .optional()
}

fn attach_tags(connection: &Connection, items: &mut [FavoriteItem]) -> rusqlite::Result<()> {
    for item in items {
        let mut statement = connection.prepare(
            "
            SELECT t.id, t.name, t.created_at, t.updated_at
            FROM favorite_tags t
            INNER JOIN favorite_item_tags fit ON fit.tag_id = t.id
            WHERE fit.favorite_id = ?1
            ORDER BY t.name COLLATE NOCASE ASC, t.id ASC
            ",
        )?;
        item.tags = statement
            .query_map(params![item.id], |row| {
                Ok(tags::FavoriteTag {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
    }

    Ok(())
}

fn normalize_content(content: &str) -> rusqlite::Result<String> {
    let normalized = content.trim();

    if normalized.is_empty() {
        return Err(rusqlite::Error::InvalidParameterName(
            "favorite content is empty".to_string(),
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

fn map_favorite_base(row: &rusqlite::Row<'_>) -> rusqlite::Result<FavoriteItem> {
    Ok(FavoriteItem {
        id: row.get(0)?,
        content: row.get(1)?,
        preview: row.get(2)?,
        source_history_id: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        last_used_at: row.get(6)?,
        tags: Vec::new(),
    })
}
