/// tk-core가 돌려주는 에러.
///
/// 사용자 입력이 잘못된 경우(빈 내용, 시간 형식)와 저장소 문제(DB)를 구분해서,
/// CLI와 봇이 각자에 맞는 안내를 할 수 있게 한다.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("메모 내용이 비어 있어요")]
    EmptyNote,
    #[error("할 일 내용이 비어 있어요")]
    EmptyTodo,
    #[error("리마인더 내용이 비어 있어요")]
    EmptyReminder,
    #[error("시간을 알아들을 수 없어요: {0}")]
    InvalidTime(String),
    #[error("DB 버전({db})이 프로그램이 아는 버전({app})보다 높아요. tk를 업데이트하세요")]
    SchemaTooNew { db: i64, app: i64 },
    #[error("데이터베이스 오류: {0}")]
    Db(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
