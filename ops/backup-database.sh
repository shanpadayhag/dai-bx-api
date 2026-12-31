#!/usr/bin/env bash
set -euo pipefail
umask 077
export LC_ALL=C
export AWS_REGION=auto
export AWS_REQUEST_CHECKSUM_CALCULATION=when_required AWS_RESPONSE_CHECKSUM_VALIDATION=when_required

: "${BACKUP_DATABASE_URL:?}" "${RESTORE_DATABASE_URL:?}" "${BACKUP_PUBLIC_KEY:?}" "${BACKUPS_ENDPOINT:?}"
backups_bucket="${BACKUPS_BUCKET:-daibx-backups}"
max_backup_bytes="${MAX_BACKUP_BYTES:-30000000}"
emptied_tables=(
  public.sessions public.session_tokens public.sign_in_requests public.backchannel_jtis
  public.auth_throttles public.push_devices public.push_deliveries
  accounts.accounts_sessions accounts.accounts_session_tokens accounts.authorization_requests
  accounts.authorization_codes accounts.auth_challenges accounts.email_tokens
  accounts.remembered_devices accounts.auth_throttles accounts.pending_sign_in_alerts
)

ops_folder="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$ops_folder/verified-database-url.sh"
backup_url="$(reachable_database_url "$BACKUP_DATABASE_URL")"
work_folder="$(mktemp -d)"
trap 'rm -rf "$work_folder"' EXIT
backup_folder="$work_folder/backup"
errors_file="$work_folder/errors"
sealed_file="$work_folder/backup.tar.age"
mkdir "$backup_folder"

fail() {
  echo "Backup failed: $1" >&2
  exit 1
}

open_snapshot() {
  mkfifo "$work_folder/commands" "$work_folder/results"
  psql "$backup_url" --no-psqlrc --quiet --tuples-only --no-align --field-separator=$'\t' \
    --set=ON_ERROR_STOP=1 <"$work_folder/commands" >"$work_folder/results" 2>"$errors_file" &
  exec 3>"$work_folder/commands" 4<"$work_folder/results"
  cat >&3 <<'SQL'
BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'), pg_export_snapshot();
SQL
  IFS=$'\t' read -r -u 4 started_at snapshot_id || fail "the database could not be reached"
  printf '%s\n' "$started_at" >"$backup_folder/started_at.txt"
}

count_snapshot_rows() {
  local result_line
  printf '\\i %s\n\\echo rows-counted\n' "$ops_folder/count-rows.sql" >&3
  : >"$work_folder/snapshot-rows"
  while IFS= read -r -u 4 result_line; do
    [ "$result_line" = rows-counted ] && return
    printf '%s\n' "$result_line" >>"$work_folder/snapshot-rows"
  done
  fail "the rows could not be counted"
}

write_expected_rows() {
  local table_name
  for table_name in "${emptied_tables[@]}"; do
    grep -q "^$table_name"$'\t' "$work_folder/snapshot-rows" \
      || fail "the table $table_name no longer exists"
  done
  printf '%s\n' "${emptied_tables[@]}" >"$work_folder/emptied-tables"
  awk -F '\t' -v OFS='\t' '
    NR == FNR { is_emptied[$1] = 1; next }
    { print $1, ($1 in is_emptied) ? 0 : $2 }
  ' "$work_folder/emptied-tables" "$work_folder/snapshot-rows" >"$backup_folder/rows.tsv"
}

dump_snapshot() {
  local dump_options=(--format=custom --no-owner --schema=public --schema=accounts) table_name
  for table_name in "${emptied_tables[@]}"; do
    dump_options+=("--exclude-table-data=$table_name")
  done
  pg_dump "$backup_url" --snapshot="$snapshot_id" "${dump_options[@]}" \
    --file="$backup_folder/daibx.dump" 2>"$errors_file" || fail "the database could not be dumped"
  printf 'COMMIT;\n\\q\n' >&3
  exec 3>&- 4<&-
}

prove_it_restores() {
  RESTORE_DATABASE_URL="$RESTORE_DATABASE_URL" "$ops_folder/restore-into-empty-database.sh" \
    "$backup_folder" >/dev/null 2>"$errors_file" \
    || fail "the dump could not be restored with the same rows"
}

seal() {
  tar --create --directory="$backup_folder" daibx.dump rows.tsv started_at.txt \
    | age --encrypt --recipient "$BACKUP_PUBLIC_KEY" --output "$sealed_file" 2>"$errors_file" \
    || fail "the backup could not be sealed"
  sealed_bytes="$(wc -c <"$sealed_file" | tr -d ' ')"
  [ "$sealed_bytes" -le "$max_backup_bytes" ] \
    || fail "the file has $sealed_bytes bytes, more than $max_backup_bytes"
  sealed_fingerprint="$(shasum -a 256 "$sealed_file" | cut -d ' ' -f 1)"
}

storage_error() {
  local error_code
  error_code="$(sed -nE 's/.*An error occurred \(([A-Za-z0-9]+)\).*/\1/p' "$errors_file" | head -n 1)"
  printf '%s' "${error_code:-no answer}"
}

put_sealed_file() {
  aws s3api put-object --endpoint-url "$BACKUPS_ENDPOINT" --bucket "$backups_bucket" \
    --key "$backup_name" --body "$sealed_file" >/dev/null 2>"$errors_file"
}

store() {
  local stored_bytes
  backup_name="nightly/$(tr -d ':' <"$backup_folder/started_at.txt").tar.age"
  put_sealed_file || fail "the file could not be uploaded ($(storage_error))"
  stored_bytes="$(aws s3api head-object --endpoint-url "$BACKUPS_ENDPOINT" \
    --bucket "$backups_bucket" --key "$backup_name" --query ContentLength --output text \
    2>"$errors_file")" || fail "the uploaded file could not be found again ($(storage_error))"
  [ "$stored_bytes" = "$sealed_bytes" ] || fail "only $stored_bytes of $sealed_bytes bytes arrived"
}

prove_it_is_locked() {
  put_sealed_file && fail "the storage let a stored backup be replaced, so its lock is gone"
  grep -q ObjectLockedByBucketPolicy "$errors_file" \
    || fail "the storage did not say whether the backup is locked ($(storage_error))"
}

open_snapshot
count_snapshot_rows
write_expected_rows
dump_snapshot
prove_it_restores
seal
store
prove_it_is_locked

awk -F '\t' -v backup_name="$backup_name" -v sealed_bytes="$sealed_bytes" \
  -v sealed_fingerprint="$sealed_fingerprint" '
  { row_count += $2 }
  END { printf "Backed up %d rows in %d tables to %s (%d bytes, SHA-256 %s)\n", row_count, NR, backup_name, sealed_bytes, sealed_fingerprint }
' "$backup_folder/rows.tsv"
