#!/usr/bin/env bash
set -euo pipefail
umask 077
export LC_ALL=C

: "${RESTORE_DATABASE_URL:?RESTORE_DATABASE_URL is required}"
backup_folder="${1:?Usage: ops/restore-into-empty-database.sh <folder of the opened backup>}"

ops_folder="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$ops_folder/verified-database-url.sh"
restore_url="$(reachable_database_url "$RESTORE_DATABASE_URL")"
work_folder="$(mktemp -d)"
trap 'rm -rf "$work_folder"' EXIT

run_sql() {
  psql "$restore_url" --no-psqlrc --quiet --tuples-only --no-align --field-separator=$'\t' \
    --set=ON_ERROR_STOP=1 "$@"
}

run_sql --file="$ops_folder/count-rows.sql" >"$work_folder/existing-tables"
if [ -s "$work_folder/existing-tables" ]; then
  echo "Nothing restored: this database already has tables" >&2
  exit 1
fi

run_sql --file="$ops_folder/create-database-roles.sql"
run_sql --set=restored_schemas=public,accounts --file="$ops_folder/clear-default-grants.sql"
run_sql --command='CREATE EXTENSION IF NOT EXISTS citext WITH SCHEMA public'

pg_restore --list "$backup_folder/daibx.dump" \
  | grep -vE ' (SCHEMA - public|COMMENT - SCHEMA public) |DEFAULT ACL .* supabase_admin$' \
    >"$work_folder/restore-list"
pg_restore --dbname="$restore_url" --use-list="$work_folder/restore-list" \
  --no-owner --single-transaction --exit-on-error "$backup_folder/daibx.dump"
run_sql --file="$ops_folder/close-data-api.sql"

run_sql --file="$ops_folder/count-rows.sql" >"$work_folder/restored-rows"
if ! diff "$backup_folder/rows.tsv" "$work_folder/restored-rows"; then
  echo "The restored rows don't match the backup" >&2
  exit 1
fi

echo "Restored $(wc -l <"$work_folder/restored-rows" | tr -d ' ') tables, and every count matches"
