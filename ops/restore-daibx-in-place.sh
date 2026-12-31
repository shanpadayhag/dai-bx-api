#!/usr/bin/env bash
set -euo pipefail
umask 077
export LC_ALL=C

: "${DATABASE_URL:?DATABASE_URL is required}"
backup_folder="${1:?Usage: ops/restore-daibx-in-place.sh <folder of the opened backup>}"

ops_folder="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$ops_folder/verified-database-url.sh"
database_url="$(reachable_database_url "$DATABASE_URL")"
work_folder="$(mktemp -d)"
trap 'rm -rf "$work_folder"' EXIT

pg_restore --list "$backup_folder/daibx.dump" \
  | grep -vE 'DEFAULT ACL .* supabase_admin$' >"$work_folder/restore-list"
pg_restore --use-list="$work_folder/restore-list" --schema=public --clean --if-exists --no-owner \
  --file="$work_folder/restore-public.sql" "$backup_folder/daibx.dump"

{
  echo 'CREATE TEMP TABLE expected_row_counts (table_name text, row_count bigint) ON COMMIT DROP;'
  echo 'COPY expected_row_counts FROM stdin;'
  grep '^public\.' "$backup_folder/rows.tsv"
  echo '\.'
} >"$work_folder/expected-rows.sql"

psql "$database_url" --no-psqlrc --quiet --set=ON_ERROR_STOP=1 --single-transaction \
  --output=/dev/null --set=restored_schemas=public \
  --file="$ops_folder/clear-default-grants.sql" \
  --file="$work_folder/restore-public.sql" \
  --file="$ops_folder/close-data-api.sql" \
  --file="$work_folder/expected-rows.sql" \
  --file="$ops_folder/check-restored-rows.sql" \
  --file="$ops_folder/erase-people-without-an-account.sql"

echo "Restored $(grep -c '^public\.' "$backup_folder/rows.tsv") DaiBX tables, and every count matched"
