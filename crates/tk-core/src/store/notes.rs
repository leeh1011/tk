use chrono::Utc;
use rusqlite::{params, Row};

use super::{escape_like, Store};
use crate::error::{Error, Result};
use crate::note::Note;

/// 행(id, body, created_at)을 `Note`로 바꾼다. SELECT 컬럼 순서와 맞아야 한다.
fn row_to_note(row: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        body: row.get(1)?,
        created_at: row.get(2)?,
    })
}

impl Store {
    /// 메모를 저장한다. 앞뒤 공백은 지우고, 비어 있으면 [`Error::EmptyNote`].
    pub fn add_note(&self, body: &str) -> Result<Note> {
        let body = body.trim();
        if body.is_empty() {
            return Err(Error::EmptyNote);
        }
        let created_at = Utc::now();
        self.conn.execute(
            "INSERT INTO notes (body, created_at) VALUES (?1, ?2)",
            params![body, created_at],
        )?;
        Ok(Note {
            id: self.conn.last_insert_rowid(),
            body: body.to_string(),
            created_at,
        })
    }

    /// 최근 메모 `limit`개, 최신순.
    pub fn list_notes(&self, limit: usize) -> Result<Vec<Note>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, body, created_at FROM notes ORDER BY id DESC LIMIT ?1")?;
        let notes = stmt
            .query_map(params![limit as i64], row_to_note)?
            .collect::<rusqlite::Result<Vec<Note>>>()?;
        Ok(notes)
    }

    /// 내용에 `keyword`가 들어간 메모, 최신순. `%`, `_`도 글자 그대로 찾는다.
    pub fn search_notes(&self, keyword: &str) -> Result<Vec<Note>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, body, created_at FROM notes
             WHERE body LIKE ?1 ESCAPE '\\'
             ORDER BY id DESC",
        )?;
        let pattern = format!("%{}%", escape_like(keyword));
        let notes = stmt
            .query_map(params![pattern], row_to_note)?
            .collect::<rusqlite::Result<Vec<Note>>>()?;
        Ok(notes)
    }

    /// 메모를 지운다. 그 id가 없었으면 `false`.
    pub fn delete_note(&self, id: i64) -> Result<bool> {
        let rows = self.conn.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(rows > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_store() -> Store {
        Store::open_in_memory().unwrap()
    }

    fn bodies(notes: &[Note]) -> Vec<&str> {
        notes.iter().map(|n| n.body.as_str()).collect()
    }

    // add_note
    #[test]
    fn add_note_trims_whitespace() {
        let store = new_store();
        assert_eq!(store.add_note("  apple   ").unwrap().body, "apple");
    }

    #[test]
    fn add_note_returns_saved_note() {
        let store = new_store();
        let note = store.add_note("우유 사기").unwrap();
        assert_eq!(note.body, "우유 사기");
        assert_eq!(note.id, 1);
    }

    #[test]
    fn add_note_rejects_empty_and_whitespace() {
        let store = new_store();
        assert!(matches!(store.add_note(""), Err(Error::EmptyNote)));
        assert!(matches!(store.add_note("      "), Err(Error::EmptyNote)));
    }

    #[test]
    fn add_note_assigns_increasing_ids() {
        let store = new_store();
        let a = store.add_note("우유 사기").unwrap();
        let b = store.add_note("과일 사기").unwrap();
        assert!(b.id > a.id);
    }

    #[test]
    fn add_note_and_list_agree() {
        let store = new_store();
        let added = store.add_note("우유 사기").unwrap();
        let listed = &store.list_notes(10).unwrap()[0];
        assert_eq!(listed.id, added.id);
        assert_eq!(listed.body, added.body);
    }

    // list_notes
    #[test]
    fn list_notes_empty_db() {
        assert!(new_store().list_notes(10).unwrap().is_empty());
    }

    #[test]
    fn list_notes_newest_first() {
        let store = new_store();
        for b in ["first", "second", "third"] {
            store.add_note(b).unwrap();
        }
        assert_eq!(
            bodies(&store.list_notes(10).unwrap()),
            ["third", "second", "first"]
        );
    }

    #[test]
    fn list_notes_respects_limit() {
        let store = new_store();
        for b in ["first", "second", "third"] {
            store.add_note(b).unwrap();
        }
        assert_eq!(bodies(&store.list_notes(2).unwrap()), ["third", "second"]);
    }

    // delete_note
    #[test]
    fn delete_note_removes_existing() {
        let store = new_store();
        let note = store.add_note("apple").unwrap();
        assert!(store.delete_note(note.id).unwrap());
        assert!(store.list_notes(10).unwrap().is_empty());
    }

    #[test]
    fn delete_note_missing_returns_false() {
        let store = new_store();
        store.add_note("apple").unwrap();
        assert!(!store.delete_note(100).unwrap());
    }

    #[test]
    fn delete_note_twice() {
        let store = new_store();
        let note = store.add_note("apple").unwrap();
        assert!(store.delete_note(note.id).unwrap());
        assert!(!store.delete_note(note.id).unwrap());
    }

    #[test]
    fn delete_note_keeps_others() {
        let store = new_store();
        store.add_note("first").unwrap();
        let second = store.add_note("second").unwrap();
        store.add_note("third").unwrap();

        store.delete_note(second.id).unwrap();

        let list = store.list_notes(10).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(bodies(&list), ["third", "first"]);
    }

    // search_notes
    #[test]
    fn search_finds_matching() {
        let store = new_store();
        store.add_note("우유 사기").unwrap();
        store.add_note("세금 신고").unwrap();
        assert_eq!(bodies(&store.search_notes("우유").unwrap()), ["우유 사기"]);
    }

    #[test]
    fn search_no_match_returns_empty() {
        let store = new_store();
        store.add_note("우유 사기").unwrap();
        assert!(store.search_notes("커피").unwrap().is_empty());
    }

    #[test]
    fn search_matches_substring() {
        let store = new_store();
        store.add_note("세금 신고").unwrap();
        assert_eq!(bodies(&store.search_notes("금 신").unwrap()), ["세금 신고"]);
    }

    #[test]
    fn search_newest_first() {
        let store = new_store();
        store.add_note("우유 1").unwrap();
        store.add_note("우유 2").unwrap();
        assert_eq!(
            bodies(&store.search_notes("우유").unwrap()),
            ["우유 2", "우유 1"]
        );
    }

    #[test]
    fn search_treats_percent_literally() {
        let store = new_store();
        store.add_note("100% 확인").unwrap();
        store.add_note("1000원 환전").unwrap();
        assert_eq!(bodies(&store.search_notes("100%").unwrap()), ["100% 확인"]);
    }

    #[test]
    fn search_treats_underscore_literally() {
        let store = new_store();
        store.add_note("a_b").unwrap();
        store.add_note("axb").unwrap();
        assert_eq!(bodies(&store.search_notes("a_b").unwrap()), ["a_b"]);
    }
}
