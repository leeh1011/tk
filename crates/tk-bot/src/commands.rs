//! 봇 명령 정의와 처리.
//!
//! `handle`은 텔레그램과 상관없는 순수 함수다. 명령과 현재 시각을 받아 답장 문자열을 돌려주므로
//! 텔레그램 없이 테스트할 수 있다.

use std::fmt::Display;

use chrono::{DateTime, TimeZone};
use teloxide::utils::command::BotCommands;
use tk_core::{parse_when, time::display, Error, Note, Reminder, Store, Todo};

#[derive(BotCommands, Clone, Debug, PartialEq)]
#[command(
    rename_rule = "lowercase",
    description = "tk 봇 명령어 (명령 없이 보낸 글은 메모로 저장돼요)"
)]
pub enum Command {
    #[command(description = "명령어 보기")]
    Help,
    #[command(description = "시작 안내")]
    Start,
    #[command(description = "메모 저장. 예: /memo 우유 사기")]
    Memo(String),
    #[command(description = "최근 메모. 예: /notes 또는 /notes 20")]
    Notes(String),
    #[command(description = "메모 검색. 예: /search 우유")]
    Search(String),
    #[command(description = "메모 삭제. 예: /delmemo 3")]
    Delmemo(String),
    #[command(description = "할 일 추가. 예: /todo 세금 신고")]
    Todo(String),
    #[command(description = "남은 할 일")]
    Todos,
    #[command(description = "할 일 완료. 예: /done 2")]
    Done(String),
    #[command(description = "할 일 삭제. 예: /deltodo 2")]
    Deltodo(String),
    #[command(description = "리마인더 예약. 예: /remind 30분 뒤 약 먹기, /remind 내일 09:00 회의")]
    Remind(String),
    #[command(description = "예약된 리마인더")]
    Reminders,
    #[command(description = "리마인더 취소. 예: /cancel 4")]
    Cancel(String),
    #[command(description = "이 채팅의 ID 보기")]
    Id,
}

/// 명령을 처리하고 답장할 문장을 돌려준다.
pub fn handle<Tz: TimeZone>(store: &Store, cmd: Command, now: &DateTime<Tz>) -> String
where
    Tz::Offset: Display,
{
    let tz = now.timezone();
    let result = match cmd {
        Command::Help | Command::Start => Ok(Command::descriptions().to_string()),
        Command::Id => Ok("이 명령은 채팅 ID를 확인할 때 써요".to_string()),

        Command::Memo(text) => save_memo(store, &text),
        Command::Notes(arg) => match parse_limit(&arg) {
            Ok(limit) => store
                .list_notes(limit)
                .map(|notes| list_or(&notes, "메모가 없어요", |n| note_line(n, &tz))),
            Err(msg) => return msg,
        },
        Command::Search(keyword) => {
            let keyword = keyword.trim();
            if keyword.is_empty() {
                return "찾을 키워드를 입력해 주세요. 예: /search 우유".to_string();
            }
            store.search_notes(keyword).map(|notes| {
                list_or(
                    &notes,
                    &format!("\"{keyword}\"가 들어간 메모가 없어요"),
                    |n| note_line(n, &tz),
                )
            })
        }
        Command::Delmemo(arg) => match parse_id(&arg, "/delmemo") {
            Ok(id) => store
                .delete_note(id)
                .map(|ok| deleted(ok, id, "삭제했어요", "메모가 없어요")),
            Err(msg) => return msg,
        },

        Command::Todo(text) => store
            .add_todo(&text)
            .map(|t| format!("할 일을 추가했어요 (#{})", t.id)),
        Command::Todos => store
            .list_todos(false)
            .map(|todos| list_or(&todos, "남은 할 일이 없어요", todo_line)),
        Command::Done(arg) => match parse_id(&arg, "/done") {
            Ok(id) => store.complete_todo(id).map(|ok| {
                if ok {
                    format!("✅ 완료했어요 (#{id})")
                } else {
                    format!("#{id}는 없거나 이미 완료한 할 일이에요")
                }
            }),
            Err(msg) => return msg,
        },
        Command::Deltodo(arg) => match parse_id(&arg, "/deltodo") {
            Ok(id) => store
                .delete_todo(id)
                .map(|ok| deleted(ok, id, "삭제했어요", "할 일이 없어요")),
            Err(msg) => return msg,
        },

        Command::Remind(text) => parse_when(&text, now).and_then(|(at, body)| {
            store.add_reminder(&body, at).map(|r| {
                format!(
                    "⏰ {}에 알려드릴게요 (#{})",
                    display(r.remind_at, &tz),
                    r.id
                )
            })
        }),
        Command::Reminders => store.list_reminders(false).map(|rs| {
            list_or(&rs, "예약된 리마인더가 없어요", |r| {
                reminder_line(r, &tz)
            })
        }),
        Command::Cancel(arg) => match parse_id(&arg, "/cancel") {
            Ok(id) => store
                .delete_reminder(id)
                .map(|ok| deleted(ok, id, "취소했어요", "리마인더가 없어요")),
            Err(msg) => return msg,
        },
    };

    result.unwrap_or_else(|e| error_message(&e))
}

/// 명령 없이 보낸 글을 메모로 저장한다.
pub fn save_memo(store: &Store, text: &str) -> tk_core::Result<String> {
    store
        .add_note(text)
        .map(|n| format!("메모를 저장했어요 (#{})", n.id))
}

pub fn error_message(e: &Error) -> String {
    match e {
        Error::Db(_) | Error::SchemaTooNew { .. } => {
            log::error!("{e}");
            "⚠️ 서버에서 문제가 생겼어요. 로그를 확인해 주세요".to_string()
        }
        other => format!("⚠️ {other}"),
    }
}

fn parse_limit(arg: &str) -> Result<usize, String> {
    let arg = arg.trim();
    if arg.is_empty() {
        return Ok(10);
    }
    match arg.parse::<usize>() {
        Ok(n) if (1..=100).contains(&n) => Ok(n),
        _ => Err("개수는 1~100 사이 숫자로 입력해 주세요. 예: /notes 20".to_string()),
    }
}

fn parse_id(arg: &str, cmd: &str) -> Result<i64, String> {
    let arg = arg.trim().trim_start_matches('#');
    arg.parse::<i64>()
        .map_err(|_| format!("번호를 입력해 주세요. 예: {cmd} 3"))
}

fn deleted(ok: bool, id: i64, done: &str, missing: &str) -> String {
    if ok {
        format!("{done} (#{id})")
    } else {
        format!("#{id} {missing}")
    }
}

fn list_or<T>(items: &[T], empty: &str, line: impl Fn(&T) -> String) -> String {
    if items.is_empty() {
        empty.to_string()
    } else {
        items.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

fn note_line<Tz: TimeZone>(n: &Note, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    format!("#{} · {}\n{}", n.id, display(n.created_at, tz), n.body)
}

fn todo_line(t: &Todo) -> String {
    format!("☐ #{} {}", t.id, t.title)
}

fn reminder_line<Tz: TimeZone>(r: &Reminder, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    format!("#{} · {} · {}", r.id, display(r.remind_at, tz), r.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Asia::Seoul;

    fn now() -> DateTime<chrono_tz::Tz> {
        Seoul.with_ymd_and_hms(2026, 12, 23, 14, 0, 0).unwrap()
    }

    fn run(store: &Store, cmd: Command) -> String {
        handle(store, cmd, &now())
    }

    fn parse(text: &str) -> Command {
        Command::parse(text, "tk_bot").unwrap()
    }

    #[test]
    fn parses_commands_with_arguments() {
        assert_eq!(parse("/memo 우유 사기"), Command::Memo("우유 사기".into()));
        assert_eq!(
            parse("/remind 30분 뒤 약"),
            Command::Remind("30분 뒤 약".into())
        );
        assert_eq!(parse("/notes"), Command::Notes("".into()));
        assert_eq!(parse("/todos@tk_bot"), Command::Todos);
    }

    #[test]
    fn memo_search_and_delete() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            run(&store, Command::Memo("우유 사기".into())),
            "메모를 저장했어요 (#1)"
        );
        let found = run(&store, Command::Search("우유".into()));
        assert!(found.contains("#1") && found.contains("우유 사기"));
        assert_eq!(run(&store, Command::Delmemo("1".into())), "삭제했어요 (#1)");
        assert_eq!(
            run(&store, Command::Delmemo("#1".into())),
            "#1 메모가 없어요"
        );
        assert_eq!(run(&store, Command::Notes("".into())), "메모가 없어요");
    }

    #[test]
    fn empty_memo_shows_core_error() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            run(&store, Command::Memo("  ".into())),
            "⚠️ 메모 내용이 비어 있어요"
        );
    }

    #[test]
    fn todo_flow() {
        let store = Store::open_in_memory().unwrap();
        run(&store, Command::Todo("세금 신고".into()));
        run(&store, Command::Todo("청소".into()));
        assert_eq!(run(&store, Command::Done("1".into())), "✅ 완료했어요 (#1)");
        assert_eq!(run(&store, Command::Todos), "☐ #2 청소");
        assert!(run(&store, Command::Done("abc".into())).contains("번호를 입력해 주세요"));
    }

    #[test]
    fn remind_uses_bot_timezone() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            run(&store, Command::Remind("내일 09:00 회의".into())),
            "⏰ 2026-12-24(목) 09:00에 알려드릴게요 (#1)"
        );
        assert_eq!(
            run(&store, Command::Reminders),
            "#1 · 2026-12-24(목) 09:00 · 회의"
        );
        assert_eq!(run(&store, Command::Cancel("1".into())), "취소했어요 (#1)");
    }

    #[test]
    fn remind_bad_time_is_explained() {
        let store = Store::open_in_memory().unwrap();
        assert!(run(&store, Command::Remind("언젠가 청소".into()))
            .starts_with("⚠️ 시간을 알아들을 수 없어요"));
    }

    #[test]
    fn notes_limit_validation() {
        let store = Store::open_in_memory().unwrap();
        assert!(run(&store, Command::Notes("0".into())).contains("1~100"));
        assert!(run(&store, Command::Notes("many".into())).contains("1~100"));
    }
}
