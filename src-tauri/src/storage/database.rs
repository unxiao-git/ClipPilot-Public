use std::{path::Path, time::Duration};

use rusqlite::Connection;

pub fn open_connection(database_path: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open(database_path)?;
    connection.busy_timeout(Duration::from_secs(3))?;
    connection.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;",
    )?;
    Ok(connection)
}

pub fn initialize(database_path: &Path) -> rusqlite::Result<()> {
    let connection = open_connection(database_path)?;

    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS clipboard_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL CHECK(kind IN ('text', 'image')),
            content TEXT,
            image_path TEXT,
            preview TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );

        CREATE INDEX IF NOT EXISTS idx_clipboard_items_created_at
            ON clipboard_items(created_at DESC);

        CREATE INDEX IF NOT EXISTS idx_clipboard_items_content_hash
            ON clipboard_items(content_hash);

        CREATE TABLE IF NOT EXISTS favorite_tags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE COLLATE NOCASE,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );

        CREATE INDEX IF NOT EXISTS idx_favorite_tags_name
            ON favorite_tags(name COLLATE NOCASE);

        CREATE TABLE IF NOT EXISTS favorite_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content TEXT NOT NULL,
            preview TEXT NOT NULL,
            source_history_id INTEGER,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            last_used_at TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_favorite_items_updated_at
            ON favorite_items(updated_at DESC, id DESC);

        CREATE TABLE IF NOT EXISTS favorite_item_tags (
            favorite_id INTEGER NOT NULL,
            tag_id INTEGER NOT NULL,
            PRIMARY KEY (favorite_id, tag_id)
        );

        CREATE INDEX IF NOT EXISTS idx_favorite_item_tags_tag_id
            ON favorite_item_tags(tag_id);

        CREATE TABLE IF NOT EXISTS blackboard_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content TEXT NOT NULL,
            preview TEXT NOT NULL,
            board_date TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'active' CHECK(status IN ('active', 'expired')),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            last_used_at TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_blackboard_items_active_date
            ON blackboard_items(status, board_date DESC, id DESC);

        CREATE TABLE IF NOT EXISTS blackboard_workspaces (
            board_date TEXT PRIMARY KEY,
            content TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );

        CREATE TABLE IF NOT EXISTS blackboard_stream_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content TEXT NOT NULL,
            preview TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'clipboard' CHECK(source IN ('clipboard', 'history', 'favorite', 'manual')),
            board_date TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            last_used_at TEXT
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_blackboard_stream_items_date_hash
            ON blackboard_stream_items(board_date, content_hash);

        CREATE INDEX IF NOT EXISTS idx_blackboard_stream_items_date_updated
            ON blackboard_stream_items(board_date DESC, updated_at DESC, id DESC);
        ",
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::open_connection;

    #[test]
    fn open_connection_applies_runtime_pragmas() {
        let path = std::env::temp_dir().join(format!(
            "clippilot-connection-{}-{}.db",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let connection = open_connection(&path).expect("open connection");
        let foreign_keys: i64 = connection
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("foreign keys");
        let busy_timeout: i64 = connection
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .expect("busy timeout");

        assert_eq!(foreign_keys, 1);
        assert!(busy_timeout >= 2000);

        drop(connection);
        let _ = fs::remove_file(path);
    }
}
