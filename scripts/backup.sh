#!/usr/bin/env bash
# tk DB를 날짜별 파일로 백업하고, 오래된 백업을 지운다.
#
# 사용법:
#   scripts/backup.sh <DB 파일> <백업 폴더> [보관 일수, 기본 30]
#
# Docker 볼륨의 DB를 백업할 때 (compose 프로젝트 폴더에서):
#   docker compose exec -T tk-bot cat /data/tk.db > /tmp/tk.db && scripts/backup.sh /tmp/tk.db ~/tk-backups
#
# 매일 새벽 3시에 실행하는 crontab 예:
#   0 3 * * * /path/to/tk/scripts/backup.sh /path/to/tk.db /path/to/backups

set -euo pipefail

db="${1:?DB 파일 경로를 주세요}"
dest="${2:?백업 폴더를 주세요}"
keep_days="${3:-30}"

mkdir -p "$dest"
out="$dest/tk-$(date +%Y%m%d-%H%M%S).db"

# 쓰는 중인 DB도 안전하게 복사하려면 sqlite3의 .backup을 쓴다. 없으면 파일 복사로 대신한다.
if command -v sqlite3 >/dev/null 2>&1; then
  sqlite3 "$db" ".backup '$out'"
else
  cp "$db" "$out"
fi

find "$dest" -name 'tk-*.db' -type f -mtime +"$keep_days" -delete
echo "백업 완료: $out"
