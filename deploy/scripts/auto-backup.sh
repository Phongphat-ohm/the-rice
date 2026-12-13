#!/bin/sh
set -eu

RETENTION_DAYS="${BACKUP_RETENTION_DAYS:-14}"
BACKUP_DIR="/backups"
mkdir -p "$BACKUP_DIR"

run_backup() {
  STAMP="$(date +%Y%m%d_%H%M%S)"
  OUT_FILE="${BACKUP_DIR}/therice_auto_${STAMP}.sql.gz"
  TMP_FILE="${OUT_FILE}.tmp"

  echo "[db-backup] Starting backup at ${STAMP}..."
  if pg_dump "$DATABASE_URL" --clean --if-exists | gzip -9 > "$TMP_FILE"; then
    mv "$TMP_FILE" "$OUT_FILE"
    SIZE="$(du -h "$OUT_FILE" | cut -f1)"
    echo "[db-backup] Completed: ${OUT_FILE} (${SIZE})"
  else
    rm -f "$TMP_FILE"
    echo "[db-backup] ERROR: pg_dump failed" >&2
    return 1
  fi

  # Prune backups older than RETENTION_DAYS
  find "$BACKUP_DIR" -type f -name "therice_auto_*.sql.gz" -mtime "+${RETENTION_DAYS}" -delete || true
}

if [ "${1:-}" = "--once" ]; then
  run_backup
  exit 0
fi

CRON_EXPR="${BACKUP_CRON:-0 2 * * *}"
echo "${CRON_EXPR} /usr/local/bin/auto-backup.sh --once >> /proc/1/fd/1 2>&1" > /etc/crontabs/root
echo "[db-backup] Scheduled daily backup with cron '${CRON_EXPR}' (retention: ${RETENTION_DAYS} days)"
exec crond -f -l 6
