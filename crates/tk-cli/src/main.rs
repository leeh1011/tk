//! tk: 터미널에서 쓰는 메모, 할 일, 리마인더.
//!
//! 이 파일은 인자를 해석하고 결과를 출력하는 일만 한다. 로직은 전부 `tk-core`에 있다.

mod output;

use std::path::PathBuf;

use anyhow::Context;
use chrono::Local;
use clap::{Parser, Subcommand};
use tk_core::{default_db_path, parse_when, Store};

#[derive(Parser, Debug)]
#[command(
    name = "tk",
    version,
    about = "메모, 할 일, 리마인더를 관리하는 개인 툴킷"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,

    /// DB 파일 경로 (기본값: OS 데이터 폴더/tk.db)
    #[arg(long, env = "TK_DB", global = true)]
    db: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// 메모 관리
    Note {
        #[command(subcommand)]
        action: NoteAction,
    },
    /// 할 일 관리
    Todo {
        #[command(subcommand)]
        action: TodoAction,
    },
    /// 리마인더 관리 (알림은 텔레그램 봇이 보내요)
    Remind {
        #[command(subcommand)]
        action: RemindAction,
    },
    /// 사용 중인 DB 파일 경로 보기
    Path,
}

#[derive(Subcommand, Debug)]
enum NoteAction {
    /// 메모 추가
    Add {
        /// 메모 내용 (따옴표 없이 여러 단어 가능)
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// 최근 메모 보기
    List {
        /// 보여줄 개수
        #[arg(short, long, default_value_t = 10)]
        limit: usize,
    },
    /// 내용으로 메모 검색
    Search {
        /// 찾을 키워드
        keyword: String,
    },
    /// 메모 삭제
    Rm {
        /// 삭제할 메모 번호
        id: i64,
    },
}

#[derive(Subcommand, Debug)]
enum TodoAction {
    /// 할 일 추가
    Add {
        /// 할 일 내용
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// 남은 할 일 보기
    List {
        /// 완료한 것도 함께 보기
        #[arg(short, long)]
        all: bool,
    },
    /// 완료 처리
    Done {
        /// 완료할 할 일 번호
        id: i64,
    },
    /// 할 일 삭제
    Rm {
        /// 삭제할 할 일 번호
        id: i64,
    },
}

#[derive(Subcommand, Debug)]
enum RemindAction {
    /// 리마인더 예약. 예: tk remind add 30분 뒤 약 먹기 / tk remind add 내일 09:00 회의 준비
    Add {
        /// 시간 + 내용
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// 예약된 리마인더 보기
    List {
        /// 이미 보낸 것도 함께 보기
        #[arg(short, long)]
        all: bool,
    },
    /// 리마인더 취소
    Rm {
        /// 취소할 리마인더 번호
        id: i64,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let db_path = match cli.db {
        Some(path) => path,
        None => default_db_path()?,
    };

    if let Command::Path = cli.command {
        println!("{}", db_path.display());
        return Ok(());
    }

    let store = Store::open(&db_path)
        .with_context(|| format!("DB를 열 수 없어요: {}", db_path.display()))?;

    match cli.command {
        Command::Note { action } => run_note(&store, action),
        Command::Todo { action } => run_todo(&store, action),
        Command::Remind { action } => run_remind(&store, action),
        Command::Path => unreachable!("위에서 처리함"),
    }
}

fn run_note(store: &Store, action: NoteAction) -> anyhow::Result<()> {
    match action {
        NoteAction::Add { text } => {
            let note = store.add_note(&text.join(" "))?;
            println!("저장했어요 (#{})", note.id);
        }
        NoteAction::List { limit } => {
            output::print_notes(&store.list_notes(limit)?, "메모가 없어요");
        }
        NoteAction::Search { keyword } => {
            let empty = format!("\"{keyword}\"가 들어간 메모가 없어요");
            output::print_notes(&store.search_notes(&keyword)?, &empty);
        }
        NoteAction::Rm { id } => {
            if store.delete_note(id)? {
                println!("삭제했어요 (#{id})");
            } else {
                println!("#{id} 메모가 없어요");
            }
        }
    }
    Ok(())
}

fn run_todo(store: &Store, action: TodoAction) -> anyhow::Result<()> {
    match action {
        TodoAction::Add { text } => {
            let todo = store.add_todo(&text.join(" "))?;
            println!("추가했어요 (#{})", todo.id);
        }
        TodoAction::List { all } => {
            let empty = if all {
                "할 일이 없어요"
            } else {
                "남은 할 일이 없어요"
            };
            output::print_todos(&store.list_todos(all)?, empty);
        }
        TodoAction::Done { id } => {
            if store.complete_todo(id)? {
                println!("완료했어요 (#{id})");
            } else {
                println!("#{id}는 없거나 이미 완료한 할 일이에요");
            }
        }
        TodoAction::Rm { id } => {
            if store.delete_todo(id)? {
                println!("삭제했어요 (#{id})");
            } else {
                println!("#{id} 할 일이 없어요");
            }
        }
    }
    Ok(())
}

fn run_remind(store: &Store, action: RemindAction) -> anyhow::Result<()> {
    match action {
        RemindAction::Add { text } => {
            let (at, body) = parse_when(&text.join(" "), &Local::now())?;
            let reminder = store.add_reminder(&body, at)?;
            println!(
                "{}에 알려드릴게요 (#{})",
                output::local_time(reminder.remind_at),
                reminder.id
            );
        }
        RemindAction::List { all } => {
            let empty = if all {
                "리마인더가 없어요"
            } else {
                "예약된 리마인더가 없어요"
            };
            output::print_reminders(&store.list_reminders(all)?, empty);
        }
        RemindAction::Rm { id } => {
            if store.delete_reminder(id)? {
                println!("취소했어요 (#{id})");
            } else {
                println!("#{id} 리마인더가 없어요");
            }
        }
    }
    Ok(())
}
