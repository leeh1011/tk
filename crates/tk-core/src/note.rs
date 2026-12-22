use chrono::{DateTime, Utc};

/// 메모 한 개.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub id: i64,
    pub body: String,
    pub created_at: DateTime<Utc>,
}
