# tk

러스트로 만든 개인용 툴킷입니다. 메모, 할 일, 리마인더를 SQLite 파일 하나에 저장하고, 터미널(CLI)과 텔레그램 봇이 같은 코어를 공유합니다. 컴퓨터에서 `tk note add`로 넣은 메모를 폰에서 `/search`로 찾을 수 있고, 리마인더는 정해진 시각에 텔레그램으로 알림이 옵니다.

## 주요 기능

- **메모**: 추가, 최근 목록, 키워드 검색, 삭제
- **할 일**: 추가, 목록, 완료 처리, 삭제
- **리마인더**: `30분 뒤`, `내일 09:00`, `오후 3시` 같은 한국어 시간 표현으로 예약하고, 시각이 되면 텔레그램으로 알림
- **두 가지 입구**: 터미널(`tk`)과 텔레그램 봇이 같은 DB를 사용
- **재시작에도 안전**: 리마인더는 DB에 저장되므로 봇을 재시작해도 예약이 유지되고, 전송에 실패한 알림은 다음 확인 때 다시 보냅니다
- **안전한 DB 업그레이드**: 스키마 버전을 관리하는 마이그레이션으로, 기능이 추가돼도 기존 데이터가 보존됩니다

## 구조

```
tk/
  Cargo.toml              # 워크스페이스 설정
  crates/
    tk-core/              # 핵심 로직 (SQL은 여기에만 있음)
      src/store/          #   Store, 마이그레이션, 메모/할 일/리마인더 쿼리
      src/time.rs         #   리마인더 시간 파싱과 표시
      src/job.rs          #   Job / Notifier trait, 실행기, ReminderJob
    tk-cli/               # 터미널 입구 (바이너리 이름: tk)
    tk-bot/               # 텔레그램 입구 + 스케줄러
  Dockerfile, docker-compose.yml, scripts/backup.sh
```

- **tk-core**: SQLite 접근과 비즈니스 로직 전부를 담당합니다. 에러는 `thiserror`로 종류를 구분해서 돌려줍니다.
- **tk-cli**: `clap`으로 인자를 받고 결과를 출력하는 일만 합니다.
- **tk-bot**: `teloxide`로 명령을 받아 core 함수에 연결하고, 주기적으로 `ReminderJob`을 실행해 알림을 보냅니다.

### 설계 포인트

- **Store**: DB 연결을 비공개 필드로 감싸서, 바깥 코드가 SQL을 직접 다루지 못하게 합니다. 기능별 쿼리는 `store/notes.rs`, `store/todos.rs`, `store/reminders.rs`로 나뉘어 있습니다.
- **마이그레이션**: SQL 문자열 배열과 `PRAGMA user_version`으로 관리합니다. 각 항목은 트랜잭션 안에서 적용되어, 중간에 실패해도 반쯤 적용된 상태가 남지 않습니다. 프로그램보다 새 버전의 DB는 열지 않습니다.
- **Notifier / Job trait**: 메시지를 보내는 방법(`Notifier`)과 주기적으로 실행되는 작업(`Job`)을 분리했습니다. 실행기는 DB 잠금을 쥔 채로 네트워크를 기다리지 않고, 전송에 성공한 것만 기록합니다.
- **시간 처리**: 저장은 항상 UTC, 표시할 때만 로컬 시간(CLI는 컴퓨터 시간대, 봇은 `TK_TIMEZONE`)으로 바꿉니다. 시간 파싱은 현재 시각을 인자로 받아서 실제 시간을 기다리지 않고 테스트할 수 있습니다.
- **LIKE 검색 이스케이프**: 검색어의 `%`, `_`, `\`를 이스케이프해서 글자 그대로 검색합니다.

## 설치

Rust 1.85 이상이 필요합니다.

```
git clone https://github.com/<내 아이디>/tk.git
cd tk
cargo install --path crates/tk-cli
```

## CLI 사용법

```
# 메모
tk note add 우유 사기
tk note list
tk note list --limit 20
tk note search 우유
tk note rm 3

# 할 일
tk todo add 세금 신고
tk todo list
tk todo list --all
tk todo done 2
tk todo rm 2

# 리마인더 (알림은 봇이 보냅니다)
tk remind add 30분 뒤 약 먹기
tk remind add 내일 09:00 회의 준비
tk remind list
tk remind rm 4

# 사용 중인 DB 파일 위치
tk path
```

출력 예:

```
$ tk note list
  #3  2026-12-23(수) 14:18  1000원 환전
  #2  2026-12-23(수) 14:18  100% 확인
  #1  2026-12-23(수) 14:18  우유 사기
```

빈 메모처럼 잘못된 입력은 종료 코드 1과 함께 stderr로 이유를 알려줍니다. 없는 번호를 지우는 것은 실패가 아니라 안내 메시지(종료 코드 0)입니다.

### 리마인더 시간 형식

| 종류 | 예 |
|:---|:---|
| 상대 시간 | `30분 뒤`, `2시간 후`, `3일뒤`, `90m`, `2h`, `1d` |
| 날짜 단어 + 시각 | `오늘 18:00`, `내일 09:00`, `모레 오후 3시`, `내일 9시 30분`, `내일 9시반` |
| 시각만 | `21:30`, `오후 9시` (이미 지났으면 다음 날) |
| 날짜 + 시각 | `2026-12-31 23:00` |

### DB 파일 위치

기본값은 OS 표준 데이터 폴더입니다 (macOS: `~/Library/Application Support/tk/tk.db`). 환경변수 `TK_DB` 또는 `--db` 옵션으로 바꿀 수 있고, `--db`가 우선합니다.

```
TK_DB=/tmp/test.db tk note list
```

## 텔레그램 봇

### 명령어

| 명령어 | 동작 |
|:---|:---|
| `/memo 내용` | 메모 저장 (명령 없이 보낸 글도 메모로 저장) |
| `/notes [개수]` | 최근 메모 |
| `/search 키워드` | 메모 검색 |
| `/delmemo 번호` | 메모 삭제 |
| `/todo 내용` | 할 일 추가 |
| `/todos` | 남은 할 일 |
| `/done 번호` | 할 일 완료 |
| `/deltodo 번호` | 할 일 삭제 |
| `/remind 시간 내용` | 리마인더 예약 |
| `/reminders` | 예약된 리마인더 |
| `/cancel 번호` | 리마인더 취소 |
| `/id` | 이 채팅의 ID |
| `/help` | 명령어 목록 |

허용된 채팅(`TK_ALLOWED_CHAT_ID`) 외의 메시지는 모두 무시합니다.

### 처음 설정하기

1. 텔레그램에서 BotFather에게 `/newbot`을 보내 봇을 만들고 토큰을 받습니다.
2. `.env.example`을 `.env`로 복사하고 `TELOXIDE_TOKEN`만 채웁니다.
3. 봇을 실행하고 텔레그램에서 봇에게 아무 메시지나 보냅니다. `TK_ALLOWED_CHAT_ID`가 비어 있으면 봇이 설정 모드로 동작해서 채팅 ID를 알려줍니다.
4. 그 숫자를 `.env`의 `TK_ALLOWED_CHAT_ID`에 넣고 봇을 다시 실행합니다.

### 환경변수

| 이름 | 설명 | 기본값 |
|:---|:---|:---|
| `TELOXIDE_TOKEN` | BotFather에서 받은 토큰 | 필수 |
| `TK_ALLOWED_CHAT_ID` | 명령을 받을 채팅 ID | 없으면 설정 모드 |
| `TK_DB` | DB 파일 경로 | CLI와 같은 OS 데이터 폴더 |
| `TK_TIMEZONE` | 시간 입력과 표시의 시간대 | `Asia/Seoul` |
| `TK_POLL_SECONDS` | 리마인더 확인 주기(초) | `30` |
| `RUST_LOG` | 로그 수준 | `info` |

토큰은 코드나 저장소에 넣지 말고 `.env`(git 제외)나 환경변수로만 관리하세요.

### 로컬에서 실행

```
set -a; source .env; set +a
cargo run --release -p tk-bot
```

같은 컴퓨터에서 `TK_DB`를 지정하지 않으면 CLI와 봇이 같은 DB를 씁니다.

## 배포

Docker Compose로 집 서버, 라즈베리파이, VPS 등에 올립니다. 이미지에는 봇과 `tk` CLI가 함께 들어 있습니다.

```
cp .env.example .env    # 토큰과 채팅 ID 채우기
docker compose up -d --build
docker compose logs -f
```

- DB는 `tk-data` 볼륨의 `/data/tk.db`에 있어서 컨테이너를 교체해도 유지됩니다.
- `restart: always`로 서버가 재부팅돼도 다시 실행됩니다.
- 서버의 DB를 CLI로 보려면 `docker compose exec tk-bot tk note list`를 쓰면 됩니다.

### 백업

```
docker compose exec -T tk-bot cat /data/tk.db > /tmp/tk.db
scripts/backup.sh /tmp/tk.db ~/tk-backups      # 날짜별 파일, 30일 지난 것은 삭제
```

crontab에 등록하는 방법은 `scripts/backup.sh` 위쪽 주석에 있습니다.

## 개발

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

- 단위 테스트는 `open_in_memory()`로 매번 독립된 DB를 사용합니다.
- 시간 파싱과 리마인더 발송 테스트는 현재 시각을 주입해서 실제 시간을 기다리지 않습니다.
- CLI 통합 테스트(`crates/tk-cli/tests/cli.rs`)는 `assert_cmd`와 `tempfile`로 임시 DB를 지정해 실제 바이너리를 실행합니다.
- 봇 명령 처리(`crates/tk-bot/src/commands.rs`)는 텔레그램과 분리된 순수 함수라 텔레그램 없이 테스트합니다.
- GitHub Actions가 push마다 포맷, clippy, 테스트를 확인합니다.

## 기술 스택

`rusqlite` · `chrono` · `chrono-tz` · `thiserror` · `anyhow` · `clap` · `directories` · `tokio` · `teloxide` · `assert_cmd` · `tempfile`

## 추가할 만한 기능

구조상 기존 코드를 거의 건드리지 않고 붙일 수 있는 확장 후보입니다.

| 기능 | 붙이는 방법 |
|:---|:---|
| 아침 브리핑 (날씨, 오늘 할 일, 일정) | 새 `Job` 구현 |
| RSS 새 글 알림, 가격 추적 | 새 `Job` + 테이블 1개 |
| 서버/사이트 상태 감시 알림 | 새 `Job` |
| ntfy, Pushover 등 푸시 병행 | 새 `Notifier` 구현 |
| 아이폰 단축어 연동 (폰에서 버튼 한 번으로 메모 저장) | `tk-core`를 쓰는 작은 HTTP 입구 크레이트 추가 |
| 태그, 전문 검색(FTS5) | 마이그레이션 + `search_notes` 내부 교체 |
| 반복 리마인더 (매주 월요일 등) | `reminders`에 컬럼 추가 마이그레이션 |
| 할 일 마감일, 우선순위 | 마이그레이션으로 컬럼 추가 |
| 인라인 버튼 응답 ("완료", "1시간 뒤 다시") | 봇 핸들러 추가 |
| 쉘 자동완성 | `clap_complete` |
| 릴리스 바이너리 자동 빌드 | GitHub Actions, `cargo-dist` |
| TUI 화면 | `ratatui` 기반 새 입구 크레이트 |

## 라이선스

MIT
