//! 터미널 출력 형식. 시간은 UTC로 저장돼 있으니 여기서만 컴퓨터의 로컬 시간으로 바꾼다.

use chrono::{DateTime, Local, Utc};
use tk_core::{Note, Reminder, Todo};

/// `2026-12-24(목) 09:00` 형식의 로컬 시각.
pub fn local_time(t: DateTime<Utc>) -> String {
    tk_core::time::display(t, &Local)
}

pub fn print_notes(notes: &[Note], empty_message: &str) {
    if notes.is_empty() {
        println!("{empty_message}");
        return;
    }
    for note in notes {
        println!(
            "{:>4}  {}  {}",
            format!("#{}", note.id),
            local_time(note.created_at),
            note.body
        );
    }
}

pub fn print_todos(todos: &[Todo], empty_message: &str) {
    if todos.is_empty() {
        println!("{empty_message}");
        return;
    }
    for todo in todos {
        let mark = if todo.is_done() { "[x]" } else { "[ ]" };
        println!("{:>4}  {mark} {}", format!("#{}", todo.id), todo.title);
    }
}

pub fn print_reminders(reminders: &[Reminder], empty_message: &str) {
    if reminders.is_empty() {
        println!("{empty_message}");
        return;
    }
    for r in reminders {
        let state = if r.is_sent() { "  (보냄)" } else { "" };
        println!(
            "{:>4}  {}  {}{state}",
            format!("#{}", r.id),
            local_time(r.remind_at),
            r.body
        );
    }
}
