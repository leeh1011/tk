//! tk의 핵심 로직: SQLite 저장소, 메모/할 일/리마인더, 시간 파싱, 주기 작업.
//!
//! CLI(`tk-cli`)와 텔레그램 봇(`tk-bot`)은 이 크레이트만 사용하고 SQL은 알지 못한다.

mod error;
pub mod job;
mod note;
pub mod paths;
mod reminder;
mod store;
pub mod time;
mod todo;

pub use error::{Error, Result};
pub use job::{run_jobs, Job, Notifier, Outgoing, ReminderJob, RunReport};
pub use note::Note;
pub use paths::default_db_path;
pub use reminder::Reminder;
pub use store::Store;
pub use time::parse_when;
pub use todo::Todo;
