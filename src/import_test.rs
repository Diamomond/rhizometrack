use crate::db;
use crate::models::{Category, ExportPackage, Session};
use crate::repository::{Repository, SqliteRepository};

fn fresh_repo() -> SqliteRepository {
    let conn = db::open_database(std::path::Path::new(":memory:")).expect("open db");
    SqliteRepository::new(conn)
}

#[test]
fn import_remaps_overlapping_category_ids() {
    let repo = fresh_repo();

    // Local state: category 1 exists with a different id than in the import.
    repo.create_category("study", None).unwrap();
    let local_id = repo
        .all_categories()
        .unwrap()
        .into_iter()
        .find(|c| c.name == "study")
        .unwrap()
        .id;
    assert_eq!(local_id, 1);

    // Import package: ids clash or are missing locally.
    let data = ExportPackage {
        categories: vec![
            Category {
                id: 1, // clash with the local category, same name -> reuse
                name: "study".to_string(),
                icon: None,
                created_at: "2025-01-01T00:00:00+00:00".to_string(),
            },
            Category {
                id: 5, // new category
                name: "reading".to_string(),
                icon: None,
                created_at: "2025-01-01T00:00:00+00:00".to_string(),
            },
            Category {
                id: 9, // unknown category in the file
                name: "music".to_string(),
                icon: None,
                created_at: "2025-01-01T00:00:00+00:00".to_string(),
            },
        ],
        sessions: vec![
            Session {
                id: 13,
                category_id: 1,
                session_name: "old study".to_string(),
                started_at: "2025-01-02T10:00:00+00:00".to_string(),
                ended_at: "2025-01-02T11:00:00+00:00".to_string(),
                duration_seconds: 3600,
                note_markdown: String::new(),
            },
            Session {
                id: 2,
                category_id: 5,
                session_name: "old reading".to_string(),
                started_at: "2025-01-03T10:00:00+00:00".to_string(),
                ended_at: "2025-01-03T11:00:00+00:00".to_string(),
                duration_seconds: 3600,
                note_markdown: String::new(),
            },
            Session {
                id: 3,
                category_id: 9,
                session_name: "old music".to_string(),
                started_at: "2025-01-04T10:00:00+00:00".to_string(),
                ended_at: "2025-01-04T11:00:00+00:00".to_string(),
                duration_seconds: 3600,
                note_markdown: String::new(),
            },
        ],
    };

    repo.import_data(data).unwrap();

    let categories = repo.all_categories().unwrap();
    assert_eq!(categories.len(), 3, "no duplicate 'study' category");

    let by_name: std::collections::HashMap<String, i64> =
        categories.iter().map(|c| (c.name.clone(), c.id)).collect();

    let sessions = repo.all_sessions().unwrap();
    assert_eq!(sessions.len(), 3, "all sessions imported");

    for session in &sessions {
        assert!(
            by_name.contains_key(&category_lookup(&categories, session.category_id)),
            "session maps to a valid local category"
        );
    }

    let study_session = sessions
        .iter()
        .find(|s| s.session_name == "old study")
        .unwrap();
    assert_eq!(
        study_session.category_id, by_name["study"],
        "clashing id maps to the existing local category"
    );
}

fn category_lookup(categories: &[Category], id: i64) -> String {
    categories
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "BROKEN".to_string())
}