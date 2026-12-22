use chrono::{DateTime, Utc};
use rusqlite::{params, Row};

use super::Store;
use crate::error::{Error, Result};
use crate::reminder::Reminder;
use crate::time::truncate_to_second;

/// 행(id, body, remind_at, created_at, sent_at)을 `Reminder`로 바꾼다.
fn row_to_reminder(row: &Row) -> rusqlite::Result<Reminder> {
    Ok(Reminder {
        id: row.get(0)?,
        body: row.get(1)?,
        remind_at: row.get(2)?,
        created_at: row.get(3)?,
        sent_at: row.get(4)?,
    })
}

const COLUMNS: &str = "id, body, remind_at, created_at, sent_at";

impl Store {
    /// 리마인더를 예약한다. 비어 있으면 [`Error::EmptyReminder`].
    ///
    /// 시각은 초 단위로 잘라서 저장한다. DB에는 문자열로 저장되고
    /// `due_reminders`가 문자열 비교를 하기 때문에, 형식을 일정하게 맞춰 둔다.
    pub fn add_reminder(&self, body: &str, remind_at: DateTime<Utc>) -> Result<Reminder> {
        let body = body.trim();
        if body.is_empty() {
            return Err(Error::EmptyReminder);
        }
        let remind_at = truncate_to_second(remind_at);
        let created_at = Utc::now();
        self.conn.execute(
            "INSERT INTO reminders (body, remind_at, created_at) VALUES (?1, ?2, ?3)",
            params![body, remind_at, created_at],
        )?;
        Ok(Reminder {
            id: self.conn.last_insert_rowid(),
            body: body.to_string(),
            remind_at,
            created_at,
            sent_at: None,
        })
    }

    /// 리마인더 목록, 알림 시각순. `include_sent`가 `false`면 아직 안 보낸 것만.
    pub fn list_reminders(&self, include_sent: bool) -> Result<Vec<Reminder>> {
        let sql = if include_sent {
            format!("SELECT {COLUMNS} FROM reminders ORDER BY remind_at ASC, id ASC")
        } else {
            format!(
                "SELECT {COLUMNS} FROM reminders WHERE sent_at IS NULL
                 ORDER BY remind_at ASC, id ASC"
            )
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let reminders = stmt
            .query_map([], row_to_reminder)?
            .collect::<rusqlite::Result<Vec<Reminder>>>()?;
        Ok(reminders)
    }

    /// `now` 시점에 보낼 때가 된(그리고 아직 안 보낸) 리마인더, 오래된 것부터.
    pub fn due_reminders(&self, now: DateTime<Utc>) -> Result<Vec<Reminder>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM reminders
             WHERE sent_at IS NULL AND remind_at <= ?1
             ORDER BY remind_at ASC, id ASC"
        ))?;
        let reminders = stmt
            .query_map(params![truncate_to_second(now)], row_to_reminder)?
            .collect::<rusqlite::Result<Vec<Reminder>>>()?;
        Ok(reminders)
    }

    /// 보낸 것으로 기록한다. 없는 id이거나 이미 보냈으면 `false`.
    pub fn mark_reminder_sent(&self, id: i64, at: DateTime<Utc>) -> Result<bool> {
        let rows = self.conn.execute(
            "UPDATE reminders SET sent_at = ?1 WHERE id = ?2 AND sent_at IS NULL",
            params![at, id],
        )?;
        Ok(rows > 0)
    }

    /// 리마인더를 지운다(예약 취소). 그 id가 없었으면 `false`.
    pub fn delete_reminder(&self, id: i64) -> Result<bool> {
        let rows = self
            .conn
            .execute("DELETE FROM reminders WHERE id = ?1", [id])?;
        Ok(rows > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    fn new_store() -> Store {
        Store::open_in_memory().unwrap()
    }

    fn t(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, h, m, 0).unwrap()
    }

    fn bodies(rs: &[Reminder]) -> Vec<&str> {
        rs.iter().map(|r| r.body.as_str()).collect()
    }

    #[test]
    fn add_reminder_truncates_seconds_and_rejects_empty() {
        let store = new_store();
        let r = store
            .add_reminder(" 약 먹기 ", t(9, 0) + Duration::milliseconds(1500))
            .unwrap();
        assert_eq!(r.body, "약 먹기");
        assert_eq!(r.remind_at, t(9, 0) + Duration::seconds(1));
        assert!(matches!(
            store.add_reminder("  ", t(9, 0)),
            Err(Error::EmptyReminder)
        ));
    }

    #[test]
    fn due_reminders_uses_now() {
        let store = new_store();
        store.add_reminder("늦은 것", t(10, 0)).unwrap();
        store.add_reminder("이른 것", t(9, 0)).unwrap();

        assert!(store.due_reminders(t(8, 59)).unwrap().is_empty());
        assert_eq!(bodies(&store.due_reminders(t(9, 0)).unwrap()), ["이른 것"]);
        assert_eq!(
            bodies(&store.due_reminders(t(12, 0)).unwrap()),
            ["이른 것", "늦은 것"]
        );
    }

    #[test]
    fn due_reminders_handles_subsecond_now() {
        let store = new_store();
        store.add_reminder("정각", t(9, 0)).unwrap();
        let now = t(9, 0) + Duration::milliseconds(400);
        assert_eq!(store.due_reminders(now).unwrap().len(), 1);
    }

    #[test]
    fn sent_reminders_are_not_due_again() {
        let store = new_store();
        let r = store.add_reminder("약", t(9, 0)).unwrap();

        assert!(store.mark_reminder_sent(r.id, t(9, 1)).unwrap());
        assert!(!store.mark_reminder_sent(r.id, t(9, 2)).unwrap());

        assert!(store.due_reminders(t(12, 0)).unwrap().is_empty());
        assert!(store.list_reminders(false).unwrap().is_empty());
        let all = store.list_reminders(true).unwrap();
        assert_eq!(all[0].sent_at, Some(t(9, 1)));
    }

    #[test]
    fn list_reminders_sorted_by_time() {
        let store = new_store();
        store.add_reminder("b", t(11, 0)).unwrap();
        store.add_reminder("a", t(10, 0)).unwrap();
        assert_eq!(bodies(&store.list_reminders(false).unwrap()), ["a", "b"]);
    }

    #[test]
    fn delete_reminder_cancels_it() {
        let store = new_store();
        let r = store.add_reminder("취소할 것", t(9, 0)).unwrap();
        assert!(store.delete_reminder(r.id).unwrap());
        assert!(!store.delete_reminder(r.id).unwrap());
        assert!(store.due_reminders(t(12, 0)).unwrap().is_empty());
    }
}
