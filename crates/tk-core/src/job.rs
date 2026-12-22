//! 주기적으로 실행되는 작업(`Job`)과 메시지를 보내는 방법(`Notifier`).
//!
//! 둘을 분리해 두면 새 알림 채널(ntfy 등)은 `Notifier` 구현만, 새 자동화(아침 브리핑,
//! RSS 등)는 `Job` 구현만 추가하면 된다. 실행기 [`run_jobs`]는 둘을 이어 붙인다.
//!
//! 한 번의 실행은 세 단계다.
//! 1. `Job::collect`: DB를 보고 지금 보낼 메시지를 만든다 (DB 잠금 안에서)
//! 2. `Notifier::send`: 메시지를 보낸다 (DB 잠금 밖에서, 비동기)
//! 3. `Job::delivered`: 보내기에 성공한 것만 기록한다 (DB 잠금 안에서)
//!
//! 보내기에 실패한 메시지는 기록하지 않으므로 다음 실행 때 다시 보낸다.

use std::future::Future;
use std::sync::Mutex;

use chrono::{DateTime, Utc};

use crate::error::Result;
use crate::reminder::Reminder;
use crate::store::Store;

/// 보낼 메시지 하나. `key`는 `Job`이 `delivered`에서 무엇을 기록할지 알아보는 데 쓴다.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub key: i64,
    pub text: String,
}

/// 주기적으로 실행되는 작업.
pub trait Job: Send {
    /// 로그에 쓸 이름.
    fn name(&self) -> &str;

    /// `now` 시점에 보내야 할 메시지를 만든다.
    fn collect(&mut self, store: &Store, now: DateTime<Utc>) -> Result<Vec<Outgoing>>;

    /// `item`을 보내는 데 성공했을 때 호출된다.
    fn delivered(&mut self, store: &Store, item: &Outgoing, at: DateTime<Utc>) -> Result<()>;
}

/// 메시지를 보내는 방법.
pub trait Notifier: Sync {
    fn send(&self, text: &str) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// 보낼 때가 된 리마인더를 알림으로 보내는 작업.
#[derive(Debug, Default)]
pub struct ReminderJob;

impl ReminderJob {
    pub fn message(reminder: &Reminder) -> String {
        format!("⏰ {}", reminder.body)
    }
}

impl Job for ReminderJob {
    fn name(&self) -> &str {
        "reminders"
    }

    fn collect(&mut self, store: &Store, now: DateTime<Utc>) -> Result<Vec<Outgoing>> {
        Ok(store
            .due_reminders(now)?
            .iter()
            .map(|r| Outgoing {
                key: r.id,
                text: Self::message(r),
            })
            .collect())
    }

    fn delivered(&mut self, store: &Store, item: &Outgoing, at: DateTime<Utc>) -> Result<()> {
        store.mark_reminder_sent(item.key, at)?;
        Ok(())
    }
}

/// 한 번 실행한 결과.
#[derive(Debug, Default)]
pub struct RunReport {
    /// 보내기에 성공한 메시지 수.
    pub sent: usize,
    /// 실패 내용 (`"작업 이름: 에러"`). 실행은 멈추지 않고 다른 작업을 계속한다.
    pub errors: Vec<String>,
}

/// 모든 작업을 한 번씩 실행한다.
///
/// DB 잠금은 `collect`/`delivered`를 하는 동안에만 잡고, 메시지를 보내는(`await`) 동안에는
/// 풀어 둔다. 그래야 보내는 사이에도 봇이 다른 명령을 처리할 수 있다.
pub async fn run_jobs<N: Notifier>(
    store: &Mutex<Store>,
    jobs: &mut [Box<dyn Job>],
    notifier: &N,
    now: DateTime<Utc>,
) -> RunReport {
    let mut report = RunReport::default();

    for job in jobs.iter_mut() {
        let items = match with_store(store, |s| job.collect(s, now)) {
            Ok(items) => items,
            Err(e) => {
                report.errors.push(format!("{}: {e}", job.name()));
                continue;
            }
        };

        for item in items {
            if let Err(e) = notifier.send(&item.text).await {
                report
                    .errors
                    .push(format!("{}: 전송 실패: {e:#}", job.name()));
                continue;
            }
            report.sent += 1;
            if let Err(e) = with_store(store, |s| job.delivered(s, &item, Utc::now())) {
                report
                    .errors
                    .push(format!("{}: 기록 실패: {e}", job.name()));
            }
        }
    }
    report
}

/// 잠금을 이 함수 안에서만 잡게 해서, 잠금이 `await`를 넘어가지 않도록 한다.
fn with_store<T>(store: &Mutex<Store>, f: impl FnOnce(&Store) -> T) -> T {
    let guard = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    f(&guard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    /// 테스트용 최소 실행기. 아래 가짜 Notifier는 바로 끝나서 이걸로 충분하다.
    fn block_on<F: Future>(fut: F) -> F::Output {
        let mut fut = pin!(fut);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = fut.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    #[derive(Default)]
    struct FakeNotifier {
        sent: Mutex<Vec<String>>,
        fail: bool,
    }

    impl Notifier for FakeNotifier {
        async fn send(&self, text: &str) -> anyhow::Result<()> {
            if self.fail {
                anyhow::bail!("네트워크 없음");
            }
            self.sent.lock().unwrap().push(text.to_string());
            Ok(())
        }
    }

    fn t(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, h, m, 0).unwrap()
    }

    fn setup() -> (Mutex<Store>, Vec<Box<dyn Job>>) {
        let store = Store::open_in_memory().unwrap();
        store.add_reminder("약 먹기", t(9, 0)).unwrap();
        store.add_reminder("나중 것", t(18, 0)).unwrap();
        (Mutex::new(store), vec![Box::new(ReminderJob)])
    }

    #[test]
    fn sends_due_reminders_once() {
        let (store, mut jobs) = setup();
        let notifier = FakeNotifier::default();

        let report = block_on(run_jobs(&store, &mut jobs, &notifier, t(9, 0)));
        assert_eq!(report.sent, 1);
        assert!(report.errors.is_empty());
        assert_eq!(*notifier.sent.lock().unwrap(), ["⏰ 약 먹기"]);

        // 다시 실행해도 같은 리마인더를 두 번 보내지 않는다
        let report = block_on(run_jobs(&store, &mut jobs, &notifier, t(9, 1)));
        assert_eq!(report.sent, 0);
    }

    #[test]
    fn failed_send_is_retried_next_time() {
        let (store, mut jobs) = setup();

        let broken = FakeNotifier {
            fail: true,
            ..Default::default()
        };
        let report = block_on(run_jobs(&store, &mut jobs, &broken, t(9, 0)));
        assert_eq!(report.sent, 0);
        assert_eq!(report.errors.len(), 1);

        let ok = FakeNotifier::default();
        let report = block_on(run_jobs(
            &store,
            &mut jobs,
            &ok,
            t(9, 0) + Duration::minutes(1),
        ));
        assert_eq!(report.sent, 1);
        assert_eq!(*ok.sent.lock().unwrap(), ["⏰ 약 먹기"]);
    }

    #[test]
    fn nothing_due_sends_nothing() {
        let (store, mut jobs) = setup();
        let notifier = FakeNotifier::default();
        let report = block_on(run_jobs(&store, &mut jobs, &notifier, t(8, 0)));
        assert_eq!(report.sent, 0);
        assert!(notifier.sent.lock().unwrap().is_empty());
    }
}
