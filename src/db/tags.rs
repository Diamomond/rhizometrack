use chrono::Utc;
use rusqlite::{Connection, Result, params};

use crate::models::Tag;

pub fn all(conn: &Connection) -> Result<Vec<Tag>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, name, created_at FROM tags ORDER BY name COLLATE NOCASE"#,
    )?;

    let tags = stmt
        .query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
            })
        })?
        .filter_map(Result::ok)
        .collect();

    Ok(tags)
}

/// Creates a tag. If the name already exists, the existing id is returned.
pub fn create(conn: &Connection, name: &str) -> Result<i64> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(0);
    }

    if let Some(id) = find_by_name(conn, name)? {
        return Ok(id);
    }

    conn.execute(
        r#"INSERT INTO tags(name, created_at) VALUES(?1, ?2)"#,
        params![name, Utc::now().to_rfc3339()],
    )?;

    Ok(conn.last_insert_rowid())
}

pub fn find_by_name(conn: &Connection, name: &str) -> Result<Option<i64>> {
    let mut stmt =
        conn.prepare(r#"SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE"#)?;
    let mut rows = stmt.query_map(params![name], |row| row.get::<_, i64>(0))?;
    Ok(rows.next().and_then(Result::ok))
}

pub fn delete(conn: &Connection, tag_id: i64) -> Result<()> {
    conn.execute(r#"DELETE FROM tags WHERE id = ?1"#, params![tag_id])?;
    Ok(())
}

/// All (session_id, tag_id) pairs of the database.
pub fn all_session_tags(conn: &Connection) -> Result<Vec<(i64, i64)>> {
    let mut stmt =
        conn.prepare(r#"SELECT session_id, tag_id FROM session_tags"#)?;

    let pairs = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .filter_map(Result::ok)
        .collect();

    Ok(pairs)
}

/// Replaces the tags of one session with the given list of tag ids.
pub fn set_session_tags(conn: &Connection, session_id: i64, tag_ids: &[i64]) -> Result<()> {
    conn.execute(
        r#"DELETE FROM session_tags WHERE session_id = ?1"#,
        params![session_id],
    )?;

    for tag_id in tag_ids {
        conn.execute(
            r#"INSERT OR IGNORE INTO session_tags(session_id, tag_id) VALUES(?1, ?2)"#,
            params![session_id, tag_id],
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch(crate::db::schema::SCHEMA)
            .expect("create schema");
        conn
    }

    #[test]
    fn create_reuses_existing_name() {
        let conn = memory_db();
        let first = create(&conn, "visual novel").expect("create tag");
        let second = create(&conn, "Visual Novel").expect("create tag again");
        assert_eq!(first, second);
        assert_eq!(all(&conn).expect("all tags").len(), 1);
    }

    #[test]
    fn session_tags_round_trip() {
        let conn = memory_db();
        let tag_a = create(&conn, "speedrun").expect("create tag a");
        let tag_b = create(&conn, "blind").expect("create tag b");
        let category_id =
            crate::db::categories::create(&conn, "reading", None).expect("create category");
        let session_id = crate::db::sessions::create(&conn, category_id, None)
            .expect("create session");

        set_session_tags(&conn, session_id, &[tag_a, tag_b]).expect("set tags");
        let mut pairs = all_session_tags(&conn).expect("load pairs");
        pairs.sort();
        let mut expected = vec![(session_id, tag_a), (session_id, tag_b)];
        expected.sort();
        assert_eq!(pairs, expected);

        // Setting the tags again replaces the old list.
        set_session_tags(&conn, session_id, &[tag_b]).expect("set tags again");
        let pairs = all_session_tags(&conn).expect("load pairs");
        assert_eq!(pairs, vec![(session_id, tag_b)]);
    }
}