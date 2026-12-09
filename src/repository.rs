use rusqlite::{Connection, Result};
use std::collections::{HashMap, HashSet};

use crate::models::{Category, ExportPackage, Tag};

pub trait Repository {
    fn all_categories(&self) -> Result<Vec<Category>>;
    fn create_category(&self, name: &str, icon: Option<&str>) -> Result<i64>;
    fn create_session(&self, category_id: i64, session_name: Option<&str>) -> Result<i64>;
    fn finish_session(
        &self,
        session_id: i64,
        duration_seconds: i64,
        notes: &str,
        session_name: Option<&str>,
    ) -> Result<()>;
    fn insert_session_record(
        &self,
        category_id: i64,
        session_name: &str,
        started_at: &str,
        ended_at: &str,
        duration_seconds: i64,
        note_markdown: &str,
    ) -> Result<i64>;
    fn category_totals(&self) -> Result<Vec<crate::db::stats::CategoryStats>>;
    fn all_sessions(&self) -> Result<Vec<crate::models::Session>>;
    fn export_data(&self) -> Result<ExportPackage>;
    fn import_data(&self, data: ExportPackage) -> Result<()>;
    fn delete_category(&self, category_id: i64) -> Result<()>;
    fn delete_session(&self, session_id: i64) -> Result<()>;
    fn update_session_notes(&self, session_id: i64, notes: &str) -> Result<()>;

    // Theme persistence
    fn get_theme(&self) -> Result<Option<String>>;
    fn set_theme(&self, theme: &str) -> Result<()>;

    // Tags
    fn all_tags(&self) -> Result<Vec<Tag>>;
    fn create_tag(&self, name: &str) -> Result<i64>;
    fn delete_tag(&self, tag_id: i64) -> Result<()>;
    fn all_session_tags(&self) -> Result<Vec<(i64, i64)>>;
    fn set_session_tags(&self, session_id: i64, tag_ids: &[i64]) -> Result<()>;
}

pub struct SqliteRepository {
    conn: Connection,
}

impl SqliteRepository {
    pub fn new(conn: Connection) -> Self {
        Self { conn }
    }
}

impl Repository for SqliteRepository {
    fn all_categories(&self) -> Result<Vec<Category>> {
        crate::db::categories::all(&self.conn)
    }

    fn create_category(&self, name: &str, icon: Option<&str>) -> Result<i64> {
        crate::db::categories::create(&self.conn, name, icon)
    }

    fn create_session(&self, category_id: i64, session_name: Option<&str>) -> Result<i64> {
        crate::db::sessions::create(&self.conn, category_id, session_name)
    }

    fn finish_session(
        &self,
        session_id: i64,
        duration_seconds: i64,
        notes: &str,
        session_name: Option<&str>,
    ) -> Result<()> {
        crate::db::sessions::finish(
            &self.conn,
            session_id,
            duration_seconds,
            notes,
            session_name,
        )
    }

    fn insert_session_record(
        &self,
        category_id: i64,
        session_name: &str,
        started_at: &str,
        ended_at: &str,
        duration_seconds: i64,
        note_markdown: &str,
    ) -> Result<i64> {
        crate::db::sessions::insert_record(
            &self.conn,
            category_id,
            session_name,
            started_at,
            ended_at,
            duration_seconds,
            note_markdown,
        )
    }

    fn export_data(&self) -> Result<ExportPackage> {
        Ok(ExportPackage {
            categories: self.all_categories()?,
            sessions: self.all_sessions()?,
        })
    }

    fn import_data(&self, data: ExportPackage) -> Result<()> {
        let existing = self.all_categories()?;
        let mut name_to_id = existing
            .into_iter()
            .map(|c| (c.name.clone(), c.id))
            .collect::<HashMap<_, _>>();

        let mut seen_import_names = HashSet::new();
        let categories = data.categories;
        let mut old_to_new_id = HashMap::new();
        for category in categories.iter() {
            if let Some(&existing_id) = name_to_id.get(&category.name) {
                // An existing category already owns this name. Reuse it, but
                // remember this old id so its sessions are not mapped again.
                old_to_new_id.insert(category.id, existing_id);
                continue;
            }
            // Categories inside one import file can also share a name.
            if seen_import_names.contains(&category.name) {
                old_to_new_id.insert(category.id, 0);
                continue;
            }
            seen_import_names.insert(category.name.clone());

            let created_id = self.create_category(&category.name, category.icon.as_deref())?;
            name_to_id.insert(category.name.clone(), created_id);
            old_to_new_id.insert(category.id, created_id);
        }

        let mut existing_sessions = self
            .all_sessions()?
            .into_iter()
            .map(|session| {
                (
                    session.category_id,
                    session.session_name,
                    session.started_at,
                    session.ended_at,
                    session.duration_seconds,
                    session.note_markdown,
                )
            })
            .collect::<HashSet<_>>();

        // Import ignores the ids from the source system: they can clash with
        // ids in the local database and corrupt the mapping of categories.
        // A session that maps to category 0 has no usable category and is
        // skipped.
        for session in data.sessions.into_iter() {
            let Some(category_id) = old_to_new_id.get(&session.category_id).copied() else {
                continue;
            };
            if category_id == 0 {
                continue;
            }

            let session_key = (
                category_id,
                session.session_name.clone(),
                session.started_at.clone(),
                session.ended_at.clone(),
                session.duration_seconds,
                session.note_markdown.clone(),
            );
            if !existing_sessions.insert(session_key) {
                continue;
            }

            let _ = self.insert_session_record(
                category_id,
                &session.session_name,
                &session.started_at,
                &session.ended_at,
                session.duration_seconds,
                &session.note_markdown,
            )?;
        }

        Ok(())
    }

    fn category_totals(&self) -> Result<Vec<crate::db::stats::CategoryStats>> {
        crate::db::stats::category_totals(&self.conn)
    }

    fn all_sessions(&self) -> Result<Vec<crate::models::Session>> {
        crate::db::sessions::all(&self.conn)
    }

    fn delete_category(&self, category_id: i64) -> Result<()> {
        crate::db::categories_delete::delete(&self.conn, category_id)
    }

    fn delete_session(&self, session_id: i64) -> Result<()> {
        crate::db::sessions_delete::delete(&self.conn, session_id)
    }

    fn update_session_notes(&self, session_id: i64, notes: &str) -> Result<()> {
        crate::db::sessions::update_notes(&self.conn, session_id, notes)
    }

    fn all_tags(&self) -> Result<Vec<Tag>> {
        crate::db::tags::all(&self.conn)
    }

    fn create_tag(&self, name: &str) -> Result<i64> {
        crate::db::tags::create(&self.conn, name)
    }

    fn delete_tag(&self, tag_id: i64) -> Result<()> {
        crate::db::tags::delete(&self.conn, tag_id)
    }

    fn all_session_tags(&self) -> Result<Vec<(i64, i64)>> {
        crate::db::tags::all_session_tags(&self.conn)
    }

    fn set_session_tags(&self, session_id: i64, tag_ids: &[i64]) -> Result<()> {
        crate::db::tags::set_session_tags(&self.conn, session_id, tag_ids)
    }

    fn get_theme(&self) -> Result<Option<String>> {
        crate::db::settings::get(&self.conn, "theme")
    }

    fn set_theme(&self, theme: &str) -> Result<()> {
        crate::db::settings::set(&self.conn, "theme", theme)
    }
}
