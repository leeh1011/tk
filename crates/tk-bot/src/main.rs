//! tk 텔레그램 봇.
//!
//! - 허용된 채팅(`TK_ALLOWED_CHAT_ID`)의 명령만 처리한다.
//! - `TK_ALLOWED_CHAT_ID`가 없으면 설정 모드: 누가 말을 걸든 그 채팅의 ID만 알려준다.
//! - 백그라운드에서 `TK_POLL_SECONDS`마다 리마인더를 확인해서 보낸다.

mod commands;
mod config;

use std::sync::{Arc, Mutex};

use chrono::Utc;
use chrono_tz::Tz;
use commands::Command;
use config::Config;
use teloxide::prelude::*;
use teloxide::utils::command::BotCommands;
use tk_core::{run_jobs, Job, Notifier, ReminderJob, Store};

/// 핸들러들이 함께 쓰는 상태.
struct App {
    config: Config,
    store: Mutex<Store>,
}

impl App {
    fn now(&self) -> chrono::DateTime<Tz> {
        Utc::now().with_timezone(&self.config.timezone)
    }

    /// 잠금을 이 함수 안에서만 잡는다. 잠금을 쥔 채로 `await`하지 않기 위해서다.
    fn with_store<T>(&self, f: impl FnOnce(&Store) -> T) -> T {
        let guard = self.store.lock().unwrap_or_else(|p| p.into_inner());
        f(&guard)
    }
}

/// 리마인더를 텔레그램 메시지로 보내는 `Notifier`.
struct TelegramNotifier {
    bot: Bot,
    chat: ChatId,
}

impl Notifier for TelegramNotifier {
    async fn send(&self, text: &str) -> anyhow::Result<()> {
        self.bot.send_message(self.chat, text).await?;
        Ok(())
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = Config::from_env()?;
    let store = Store::open(&config.db)
        .map_err(|e| anyhow::anyhow!("DB를 열 수 없어요 ({}): {e}", config.db.display()))?;
    log::info!(
        "DB: {}, 시간대: {}, 확인 주기: {}초",
        config.db.display(),
        config.timezone,
        config.poll_interval.as_secs()
    );

    let bot = Bot::new(config.token.clone());
    let app = Arc::new(App {
        config,
        store: Mutex::new(store),
    });

    match app.config.allowed_chat {
        Some(chat) => {
            log::info!("허용된 채팅: {chat}");
            if let Err(e) = bot.set_my_commands(Command::bot_commands()).await {
                log::warn!("명령어 목록 등록 실패: {e}");
            }
            spawn_scheduler(app.clone(), TelegramNotifier { bot: bot.clone(), chat });
        }
        None => log::warn!(
            "TK_ALLOWED_CHAT_ID가 없어서 설정 모드로 실행해요. 봇에게 아무 메시지나 보내면 채팅 ID를 알려줘요"
        ),
    }

    let handler = Update::filter_message()
        .branch(
            dptree::filter(|msg: Message, app: Arc<App>| !app.config.is_allowed(msg.chat.id))
                .endpoint(on_unauthorized),
        )
        .branch(
            dptree::entry()
                .filter_command::<Command>()
                .endpoint(on_command),
        )
        .branch(dptree::endpoint(on_text));

    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![app])
        .default_handler(|_| async {})
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;

    Ok(())
}

/// 허용되지 않은 채팅. 설정 모드면 ID를 알려주고, 아니면 무시한다.
async fn on_unauthorized(bot: Bot, msg: Message, app: Arc<App>) -> ResponseResult<()> {
    if app.config.allowed_chat.is_none() {
        bot.send_message(
            msg.chat.id,
            format!(
                "이 채팅의 ID는 {} 예요.\nTK_ALLOWED_CHAT_ID={}로 설정하고 봇을 다시 시작하세요.",
                msg.chat.id, msg.chat.id
            ),
        )
        .await?;
    } else {
        log::warn!("허용되지 않은 채팅의 메시지를 무시했어요: {}", msg.chat.id);
    }
    Ok(())
}

async fn on_command(bot: Bot, msg: Message, cmd: Command, app: Arc<App>) -> ResponseResult<()> {
    let reply = match cmd {
        Command::Id => format!("이 채팅의 ID는 {} 예요", msg.chat.id),
        cmd => {
            let now = app.now();
            app.with_store(|store| commands::handle(store, cmd, &now))
        }
    };
    bot.send_message(msg.chat.id, reply).await?;
    Ok(())
}

/// 명령이 아닌 글. `/`로 시작하면 모르는 명령, 아니면 메모로 저장한다.
async fn on_text(bot: Bot, msg: Message, app: Arc<App>) -> ResponseResult<()> {
    let Some(text) = msg.text() else {
        return Ok(());
    };
    let reply = if text.starts_with('/') {
        "모르는 명령이에요. /help 로 명령어를 확인하세요".to_string()
    } else {
        app.with_store(|store| commands::save_memo(store, text))
            .unwrap_or_else(|e| commands::error_message(&e))
    };
    bot.send_message(msg.chat.id, reply).await?;
    Ok(())
}

/// 주기적으로 작업(지금은 리마인더)을 실행한다.
fn spawn_scheduler(app: Arc<App>, notifier: TelegramNotifier) {
    tokio::spawn(async move {
        let mut jobs: Vec<Box<dyn Job>> = vec![Box::new(ReminderJob)];
        let mut ticker = tokio::time::interval(app.config.poll_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let report = run_jobs(&app.store, &mut jobs, &notifier, Utc::now()).await;
            if report.sent > 0 {
                log::info!("알림 {}개를 보냈어요", report.sent);
            }
            for e in &report.errors {
                log::error!("{e}");
            }
        }
    });
}
