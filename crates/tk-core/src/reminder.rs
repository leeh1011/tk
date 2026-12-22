use chrono::{DateTime, Utc};

/// 리마인더 한 개. `sent_at`이 있으면 이미 알림을 보낸 것.
#[derive(Debug, Clone, PartialEq)]
pub struct Reminder {
    pub id: i64,
    pub body: String,
    pub remind_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

impl Reminder {
    pub fn is_sent(&self) -> bool {
        self.sent_at.is_some()
    }
}
