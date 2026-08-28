use crate::storage::database;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteTag {
    pub id: i64,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list(database_path: &Path) -> rusqlite::Result<Vec<FavoriteTag>> {
    let connection = database::open_connection(database_path)?;
    let mut statement = connection.prepare(
        "
        SELECT id, name, created_at, updated_at
        FROM favorite_tags
        ORDER BY name COLLATE NOCASE ASC, id ASC
        ",
    )?;
    let tags = statement
        .query_map([], map_tag)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(tags)
}

pub fn create(database_path: &Path, name: &str) -> rusqlite::Result<FavoriteTag> {
    let name = normalize_name(name)?;
    let connection = database::open_connection(database_path)?;

    connection.execute(
        "
        INSERT INTO favorite_tags (name, created_at, updated_at)
        VALUES (?1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        ",
        params![name],
    )?;

    get(&connection, connection.last_insert_rowid())
}

pub fn rename(database_path: &Path, id: i64, name: &str) -> rusqlite::Result<FavoriteTag> {
    let name = normalize_name(name)?;
    let connection = database::open_connection(database_path)?;
    let changed = connection.execute(
        "
        UPDATE favorite_tags
        SET name = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?2
        ",
        params![name, id],
    )?;

    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }

    get(&connection, id)
}

pub fn delete(database_path: &Path, id: i64) -> rusqlite::Result<bool> {
    let mut connection = database::open_connection(database_path)?;
    let transaction = connection.transaction()?;
    transaction.execute(
        "DELETE FROM favorite_item_tags WHERE tag_id = ?1",
        params![id],
    )?;
    let changed = transaction.execute("DELETE FROM favorite_tags WHERE id = ?1", params![id])?;
    transaction.commit()?;

    Ok(changed > 0)
}

fn get(connection: &Connection, id: i64) -> rusqlite::Result<FavoriteTag> {
    connection.query_row(
        "
        SELECT id, name, created_at, updated_at
        FROM favorite_tags
        WHERE id = ?1
        ",
        params![id],
        map_tag,
    )
}

pub fn existing_ids(connection: &Connection, tag_ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let mut ids = Vec::new();

    for tag_id in tag_ids {
        if connection
            .query_row(
                "SELECT id FROM favorite_tags WHERE id = ?1",
                params![tag_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
            .is_some()
            && !ids.contains(tag_id)
        {
            ids.push(*tag_id);
        }
    }

    Ok(ids)
}

fn normalize_name(name: &str) -> rusqlite::Result<String> {
    let normalized = name.trim();

    if normalized.is_empty() {
        return Err(rusqlite::Error::InvalidParameterName(
            "tag name is empty".to_string(),
        ));
    }

    Ok(normalized.chars().take(40).collect())
}

fn map_tag(row: &rusqlite::Row<'_>) -> rusqlite::Result<FavoriteTag> {
    Ok(FavoriteTag {
        id: row.get(0)?,
        name: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
    })
}
