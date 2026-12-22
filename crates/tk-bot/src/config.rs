//! 환경변수에서 읽는 봇 설정.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Context};
use chrono_tz::Tz;
use teloxide::types::ChatId;

#[derive(Debug, Clone)]
pub struct Config {
    /// BotFather에서 받은 토큰 (`TELOXIDE_TOKEN`).
    pub token: String,
    /// 명령을 받아들일 채팅 (`TK_ALLOWED_CHAT_ID`). 없으면 설정 모드로 동작한다.
    pub allowed_chat: Option<ChatId>,
    /// DB 파일 (`TK_DB`, 기본값은 CLI와 같은 OS 데이터 폴더).
    pub db: PathBuf,
    /// 시간 입력과 표시에 쓰는 시간대 (`TK_TIMEZONE`, 기본값 Asia/Seoul).
    pub timezone: Tz,
    /// 리마인더 확인 주기 (`TK_POLL_SECONDS`, 기본값 30).
    pub poll_interval: Duration,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// 환경변수 대신 아무 조회 함수로 읽는다. 테스트에서 쓴다.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let get = |key: &str| get(key).filter(|v| !v.trim().is_empty());

        let token = get("TELOXIDE_TOKEN")
            .context("TELOXIDE_TOKEN이 없어요. BotFather에서 받은 토큰을 넣어 주세요")?;

        let allowed_chat = match get("TK_ALLOWED_CHAT_ID") {
            Some(v) => {
                Some(ChatId(v.trim().parse().with_context(|| {
                    format!("TK_ALLOWED_CHAT_ID는 숫자여야 해요: {v}")
                })?))
            }
            None => None,
        };

        let db = match get("TK_DB") {
            Some(p) => PathBuf::from(p),
            None => tk_core::default_db_path()?,
        };

        let timezone = match get("TK_TIMEZONE") {
            Some(name) => name
                .trim()
                .parse::<Tz>()
                .map_err(|e| anyhow::anyhow!("TK_TIMEZONE을 알 수 없어요 ({name}): {e}"))?,
            None => chrono_tz::Asia::Seoul,
        };

        let poll_secs: u64 = match get("TK_POLL_SECONDS") {
            Some(v) => v
                .trim()
                .parse()
                .with_context(|| format!("TK_POLL_SECONDS는 숫자여야 해요: {v}"))?,
            None => 30,
        };
        if poll_secs == 0 {
            bail!("TK_POLL_SECONDS는 1 이상이어야 해요");
        }

        Ok(Config {
            token,
            allowed_chat,
            db,
            timezone,
            poll_interval: Duration::from_secs(poll_secs),
        })
    }

    pub fn is_allowed(&self, chat: ChatId) -> bool {
        self.allowed_chat == Some(chat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(pairs: &[(&str, &str)]) -> anyhow::Result<Config> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn reads_all_values() {
        let c = config(&[
            ("TELOXIDE_TOKEN", "123:abc"),
            ("TK_ALLOWED_CHAT_ID", "42"),
            ("TK_DB", "/data/tk.db"),
            ("TK_TIMEZONE", "UTC"),
            ("TK_POLL_SECONDS", "5"),
        ])
        .unwrap();
        assert_eq!(c.allowed_chat, Some(ChatId(42)));
        assert_eq!(c.db, PathBuf::from("/data/tk.db"));
        assert_eq!(c.timezone, chrono_tz::UTC);
        assert_eq!(c.poll_interval, Duration::from_secs(5));
        assert!(c.is_allowed(ChatId(42)));
        assert!(!c.is_allowed(ChatId(7)));
    }

    #[test]
    fn defaults() {
        let c = config(&[("TELOXIDE_TOKEN", "t"), ("TK_DB", "x.db")]).unwrap();
        assert_eq!(c.allowed_chat, None);
        assert_eq!(c.timezone, chrono_tz::Asia::Seoul);
        assert_eq!(c.poll_interval, Duration::from_secs(30));
    }

    #[test]
    fn errors_are_explained() {
        assert!(config(&[]).is_err());
        assert!(config(&[
            ("TELOXIDE_TOKEN", "t"),
            ("TK_DB", "x"),
            ("TK_ALLOWED_CHAT_ID", "me")
        ])
        .is_err());
        assert!(config(&[
            ("TELOXIDE_TOKEN", "t"),
            ("TK_DB", "x"),
            ("TK_TIMEZONE", "Mars/Base")
        ])
        .is_err());
        assert!(config(&[
            ("TELOXIDE_TOKEN", "t"),
            ("TK_DB", "x"),
            ("TK_POLL_SECONDS", "0")
        ])
        .is_err());
    }
}
