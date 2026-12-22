use chrono::Utc;
use rusqlite::{params, Row};

use super::Store;
use crate::error::{Error, Result};
use crate::todo::Todo;

/// 행(id, title, created_at, done_at)을 `Todo`로 바꾼다.
fn row_to_todo(row: &Row) -> rusqlite::Result<Todo> {
    Ok(Todo {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        done_at: row.get(3)?,
    })
}

impl Store {
    /// 할 일을 추가한다. 비어 있으면 [`Error::EmptyTodo`].
    pub fn add_todo(&self, title: &str) -> Result<Todo> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::EmptyTodo);
        }
        let created_at = Utc::now();
        self.conn.execute(
            "INSERT INTO todos (title, created_at) VALUES (?1, ?2)",
            params![title, created_at],
        )?;
        Ok(Todo {
            id: self.conn.last_insert_rowid(),
            title: title.to_string(),
            created_at,
            done_at: None,
        })
    }

    /// 할 일 목록. 남은 것이 먼저(오래된 순), 그다음 완료한 것(최근 완료 순).
    /// `include_done`이 `false`면 남은 것만.
    pub fn list_todos(&self, include_done: bool) -> Result<Vec<Todo>> {
        let sql = if include_done {
            "SELECT id, title, created_at, done_at FROM todos
             ORDER BY done_at IS NOT NULL, done_at DESC, id ASC"
        } else {
            "SELECT id, title, created_at, done_at FROM todos
             WHERE done_at IS NULL ORDER BY id ASC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let todos = stmt
            .query_map([], row_to_todo)?
            .collect::<rusqlite::Result<Vec<Todo>>>()?;
        Ok(todos)
    }

    /// 할 일을 완료로 표시한다. 없는 id이거나 이미 완료했으면 `false`.
    pub fn complete_todo(&self, id: i64) -> Result<bool> {
        let rows = self.conn.execute(
            "UPDATE todos SET done_at = ?1 WHERE id = ?2 AND done_at IS NULL",
            params![Utc::now(), id],
        )?;
        Ok(rows > 0)
    }

    /// 할 일을 지운다. 그 id가 없었으면 `false`.
    pub fn delete_todo(&self, id: i64) -> Result<bool> {
        let rows = self.conn.execute("DELETE FROM todos WHERE id = ?1", [id])?;
        Ok(rows > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_store() -> Store {
        Store::open_in_memory().unwrap()
    }

    fn titles(todos: &[Todo]) -> Vec<&str> {
        todos.iter().map(|t| t.title.as_str()).collect()
    }

    #[test]
    fn add_todo_trims_and_starts_open() {
        let store = new_store();
        let todo = store.add_todo("  세금 신고 ").unwrap();
        assert_eq!(todo.title, "세금 신고");
        assert!(!todo.is_done());
    }

    #[test]
    fn add_todo_rejects_empty() {
        assert!(matches!(new_store().add_todo("   "), Err(Error::EmptyTodo)));
    }

    #[test]
    fn list_todos_oldest_first() {
        let store = new_store();
        for t in ["a", "b", "c"] {
            store.add_todo(t).unwrap();
        }
        assert_eq!(titles(&store.list_todos(false).unwrap()), ["a", "b", "c"]);
    }

    #[test]
    fn complete_hides_from_open_list() {
        let store = new_store();
        let a = store.add_todo("a").unwrap();
        store.add_todo("b").unwrap();

        assert!(store.complete_todo(a.id).unwrap());

        assert_eq!(titles(&store.list_todos(false).unwrap()), ["b"]);
        let all = store.list_todos(true).unwrap();
        assert_eq!(titles(&all), ["b", "a"]);
        assert!(all[1].is_done());
    }

    #[test]
    fn complete_twice_or_missing_returns_false() {
        let store = new_store();
        let a = store.add_todo("a").unwrap();
        assert!(store.complete_todo(a.id).unwrap());
        assert!(!store.complete_todo(a.id).unwrap());
        assert!(!store.complete_todo(999).unwrap());
    }

    #[test]
    fn delete_todo_removes_only_that_one() {
        let store = new_store();
        let a = store.add_todo("a").unwrap();
        store.add_todo("b").unwrap();
        assert!(store.delete_todo(a.id).unwrap());
        assert!(!store.delete_todo(a.id).unwrap());
        assert_eq!(titles(&store.list_todos(true).unwrap()), ["b"]);
    }

    #[test]
    fn todos_and_notes_are_independent() {
        let store = new_store();
        store.add_note("메모").unwrap();
        let todo = store.add_todo("할 일").unwrap();
        assert_eq!(todo.id, 1);
        assert_eq!(store.list_notes(10).unwrap().len(), 1);
    }
}
