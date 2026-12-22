//! 실제 `tk` 바이너리를 실행해서 출력과 종료 코드를 확인하는 통합 테스트.
//! 테스트마다 임시 폴더의 DB를 `TK_DB`로 넘겨서 서로 간섭하지 않게 한다.

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

struct Env {
    _dir: TempDir,
    db: std::path::PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("tk.db");
        Env { _dir: dir, db }
    }

    fn tk(&self, args: &[&str]) -> assert_cmd::assert::Assert {
        Command::cargo_bin("tk")
            .unwrap()
            .env("TK_DB", &self.db)
            .args(args)
            .assert()
    }
}

#[test]
fn note_add_then_list() {
    let env = Env::new();
    env.tk(&["note", "add", "우유", "사기"])
        .success()
        .stdout("저장했어요 (#1)\n");
    env.tk(&["note", "list"])
        .success()
        .stdout(predicate::str::contains("#1").and(predicate::str::contains("우유 사기")));
}

#[test]
fn note_list_empty() {
    Env::new()
        .tk(&["note", "list"])
        .success()
        .stdout("메모가 없어요\n");
}

#[test]
fn note_list_limit_newest_first() {
    let env = Env::new();
    for word in ["하나", "둘", "셋"] {
        env.tk(&["note", "add", word]).success();
    }
    let out = env.tk(&["note", "list", "-l", "2"]).success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].ends_with("셋"));
    assert!(lines[1].ends_with("둘"));
}

#[test]
fn note_search_is_literal() {
    let env = Env::new();
    env.tk(&["note", "add", "100%", "확인"]).success();
    env.tk(&["note", "add", "1000원", "환전"]).success();
    env.tk(&["note", "search", "100%"])
        .success()
        .stdout(predicate::str::contains("100% 확인").and(predicate::str::contains("환전").not()));
}

#[test]
fn note_rm_existing_and_missing() {
    let env = Env::new();
    env.tk(&["note", "add", "지울", "메모"]).success();
    env.tk(&["note", "rm", "1"])
        .success()
        .stdout("삭제했어요 (#1)\n");
    // 없는 id는 실패가 아니라 안내
    env.tk(&["note", "rm", "1"])
        .success()
        .stdout("#1 메모가 없어요\n");
}

#[test]
fn empty_note_fails_with_message_on_stderr() {
    Env::new()
        .tk(&["note", "add", "   "])
        .failure()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("메모 내용이 비어 있어요"));
}

#[test]
fn note_add_requires_text() {
    Env::new().tk(&["note", "add"]).failure().code(2);
}

#[test]
fn todo_flow() {
    let env = Env::new();
    env.tk(&["todo", "add", "세금", "신고"])
        .success()
        .stdout("추가했어요 (#1)\n");
    env.tk(&["todo", "add", "청소"]).success();
    env.tk(&["todo", "done", "1"])
        .success()
        .stdout("완료했어요 (#1)\n");
    env.tk(&["todo", "done", "1"])
        .success()
        .stdout(predicate::str::contains("이미 완료"));

    env.tk(&["todo", "list"])
        .success()
        .stdout(predicate::str::contains("[ ] 청소").and(predicate::str::contains("세금").not()));
    env.tk(&["todo", "list", "--all"])
        .success()
        .stdout(predicate::str::contains("[x] 세금 신고"));
}

#[test]
fn remind_add_list_rm() {
    let env = Env::new();
    env.tk(&["remind", "add", "30분", "뒤", "약", "먹기"])
        .success()
        .stdout(predicate::str::contains("알려드릴게요 (#1)"));
    env.tk(&["remind", "list"])
        .success()
        .stdout(predicate::str::contains("약 먹기"));
    env.tk(&["remind", "rm", "1"])
        .success()
        .stdout("취소했어요 (#1)\n");
    env.tk(&["remind", "list"])
        .success()
        .stdout("예약된 리마인더가 없어요\n");
}

#[test]
fn remind_rejects_bad_time() {
    Env::new()
        .tk(&["remind", "add", "언젠가", "청소"])
        .failure()
        .stderr(predicate::str::contains("시간을 알아들을 수 없어요"));
}

#[test]
fn db_option_overrides_env() {
    let env = Env::new();
    let other = env._dir.path().join("other.db");
    env.tk(&["--db", other.to_str().unwrap(), "note", "add", "다른", "DB"])
        .success();
    env.tk(&["note", "list"])
        .success()
        .stdout("메모가 없어요\n");
    env.tk(&["note", "list", "--db", other.to_str().unwrap()])
        .success()
        .stdout(predicate::str::contains("다른 DB"));
}

#[test]
fn path_prints_db_location() {
    let env = Env::new();
    env.tk(&["path"])
        .success()
        .stdout(predicate::str::contains("tk.db"));
}

#[test]
fn unopenable_db_reports_path() {
    Env::new()
        .tk(&["--db", "/no/such/dir/x.db", "note", "list"])
        .failure()
        .stderr(predicate::str::contains(
            "DB를 열 수 없어요: /no/such/dir/x.db",
        ));
}
