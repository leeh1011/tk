//! SQLite 저장소.
//!
//! `Store`는 DB 연결을 비공개 필드로 감싸서, 바깥 코드(CLI, 봇)가 SQL을 직접 다루지 못하게 한다.
//! 기능별 메서드는 하위 모듈(`notes`, `todos`, `reminders`)의 `impl Store` 블록에 나눠 둔다.

mod notes;
mod reminders;
mod todos;

use rusqlite::Connection;
use std::path::Path;

use crate::error::{Error, Result};

pub struct Store {
    conn: Connection,
}

/// 스키마 변천사. 인덱스 i의 SQL을 적용하면 `user_version`이 i + 1이 된다.
///
/// 이미 배포한 항목은 절대 고치지 말고, 바뀐 내용은 새 항목으로 뒤에 추가한다.
const MIGRATIONS: &[&str] = &[
    // v1: 메모
    "CREATE TABLE notes(
        id INTEGER PRIMARY KEY,
        body TEXT NOT NULL,
        created_at TEXT NOT NULL
    );",
    // v2: 할 일
    "CREATE TABLE todos(
        id INTEGER PRIMARY KEY,
        title TEXT NOT NULL,
        created_at TEXT NOT NULL,
        done_at TEXT
    );",
    // v3: 리마인더
    "CREATE TABLE reminders(
        id INTEGER PRIMARY KEY,
        body TEXT NOT NULL,
        remind_at TEXT NOT NULL,
        created_at TEXT NOT NULL,
        sent_at TEXT
    );
    CREATE INDEX reminders_pending ON reminders(sent_at, remind_at);",
];

impl Store {
    /// 파일 DB를 연다. 파일이 없으면 만들고, 스키마를 최신으로 맞춘다.
    /// 상위 폴더는 이미 있어야 한다.
    pub fn open(path: impl AsRef<Path>) -> Result<Store> {
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    /// 메모리 DB를 연다. 테스트용.
    pub fn open_in_memory() -> Result<Store> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    fn from_connection(mut conn: Connection) -> Result<Store> {
        // CLI와 봇이 같은 파일을 동시에 열 때 잠깐 기다리게 한다.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        Ok(Store { conn })
    }

    /// 현재 DB의 스키마 버전.
    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let latest = MIGRATIONS.len() as i64;
    if current > latest {
        return Err(Error::SchemaTooNew {
            db: current,
            app: latest,
        });
    }

    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// LIKE 패턴에서 특수 문자(`\`, `%`, `_`)를 글자 그대로 찾도록 이스케이프한다.
/// SQL 쪽에는 `ESCAPE '\'`를 함께 써야 한다.
fn escape_like(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            result.push('\\');
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_db_is_latest_version() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn reopen_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");

        {
            let store = Store::open(&path).unwrap();
            store.add_note("우유 사기").unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.list_notes(10).unwrap().len(), 1);
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn upgrades_v1_db_without_losing_notes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");

        // 1단계 때 만들어진 DB를 흉내 낸다: v1만 적용된 상태
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute(
                "INSERT INTO notes (body, created_at) VALUES (?1, ?2)",
                ["예전 메모", "2026-10-06 01:00:00+00:00"],
            )
            .unwrap();
        }

        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(store.list_notes(10).unwrap()[0].body, "예전 메모");
        store.add_todo("새 할 일").unwrap();
    }

    #[test]
    fn rejects_db_from_newer_program() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("future.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
        }
        assert!(matches!(
            Store::open(&path),
            Err(Error::SchemaTooNew { db: 99, .. })
        ));
    }

    #[test]
    fn escape_like_escapes_special_chars() {
        assert_eq!(escape_like("abc"), "abc");
        assert_eq!(escape_like("100%"), r"100\%");
        assert_eq!(escape_like("a_b"), r"a\_b");
        assert_eq!(escape_like(r"a\b"), r"a\\b");
        assert_eq!(escape_like(r"abc_%\"), r"abc\_\%\\");
    }
}
