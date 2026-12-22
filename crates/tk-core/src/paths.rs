//! 기본 DB 경로. CLI와 봇이 같은 머신에서 같은 DB를 쓰도록 한 곳에서 정한다.

use std::path::PathBuf;

use anyhow::Context;

/// OS 표준 데이터 폴더의 `tk.db`. 폴더가 없으면 만든다.
///
/// - macOS: `~/Library/Application Support/tk/tk.db`
/// - Linux: `~/.local/share/tk/tk.db`
/// - Windows: `%APPDATA%\tk\data\tk.db`
pub fn default_db_path() -> anyhow::Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "tk")
        .context("홈 폴더를 찾을 수 없어요. --db 또는 TK_DB로 경로를 지정하세요")?;
    let dir = dirs.data_dir();
    std::fs::create_dir_all(dir)
        .with_context(|| format!("데이터 폴더를 만들 수 없어요: {}", dir.display()))?;
    Ok(dir.join("tk.db"))
}
