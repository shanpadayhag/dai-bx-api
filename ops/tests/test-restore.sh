#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/support.sh"

export BACKUPS_ENDPOINT=http://127.0.0.1:1 BACKUP_PUBLIC_KEY=unused
opened_folder="$test_folder/opened"
person_who_left='00000000-0000-4000-8000-000001000003'
account_ref_of_person_who_left='00000000-0000-4000-8000-000002000003'

make_opened_backup() {
  mkdir "$opened_folder"
  pg_dump "$server_url/production" --format=custom --no-owner --schema=public --schema=accounts \
    --exclude-table-data=public.sessions --exclude-table-data=public.session_tokens \
    --exclude-table-data=public.push_devices --exclude-table-data=public.push_deliveries \
    --file="$opened_folder/daibx.dump"
  ask production --field-separator=$'\t' --file="$ops_folder/count-rows.sql" \
    | sed -E $'s/^(public\\.(sessions|session_tokens|push_devices|push_deliveries))\t.*/\\1\t0/' \
      >"$opened_folder/rows.tsv"
}

rows_outside_daibx() {
  ask production --command="
    SELECT 'SELECT ' || quote_literal(schemaname || '.' || tablename) || ', md5(coalesce(string_agg(row_text, '','' ORDER BY row_text), '''')) FROM (SELECT made_up::text AS row_text FROM '
        || schemaname || '.' || tablename || ' AS made_up) AS all_rows'
    FROM pg_tables WHERE schemaname IN ('accounts', 'study_aid') ORDER BY 1" \
    | sed 's/$/;/' | ask production
}

restore_in_place() {
  DATABASE_URL="$server_url/production" "$ops_folder/restore-daibx-in-place.sh" "$opened_folder"
}

count_of() {
  ask "$1" --command="SELECT count(*) FROM $2"
}

app_can() {
  psql "postgres://daibx_app@localhost:$postgres_port/$1" --no-psqlrc --quiet --set=ON_ERROR_STOP=1 --command="$2"
}

erase_people_in_deletion_log() {
  ask "$1" --single-transaction --set=deletion_log_file="$2" \
    --file="$ops_folder/erase-people-in-deletion-log.sql" \
    --file="$ops_folder/erase-people-without-an-account.sql"
}

migrations_are_current() {
  local migration_states
  migration_states="$(DATABASE_URL="$server_url/$1" sqlx migrate info --source "$ops_folder/../migrations")"
  ! grep -qE 'pending|mismatch' <<<"$migration_states"
}

start_postgres
create_production_copy production
ask production --command='CREATE SCHEMA study_aid' \
  --command="CREATE TABLE study_aid.decks AS SELECT 1 AS id, 'Chinese' AS name"
make_opened_backup
grants_before="$(grants_of production)"

echo "A. DaiBX's data is damaged"
ask production --command='DROP TABLE activity_entries, card_moves CASCADE' --command='DELETE FROM tasks' \
  --command="UPDATE cards SET notes = 'damaged'" --command="DELETE FROM accounts.users WHERE id = '$person_who_left'"
other_rows_before="$(rows_outside_daibx)"
check "a restore that fails changes nothing" is_refused env \
  DATABASE_URL="$server_url/production" bash -c "
    sed 's/^public.tasks.*/public.tasks	9/' '$opened_folder/rows.tsv' >'$test_folder/rows.tsv'
    mkdir '$test_folder/wrong' && cp '$opened_folder/daibx.dump' '$test_folder/rows.tsv' '$test_folder/wrong/'
    '$ops_folder/restore-daibx-in-place.sh' '$test_folder/wrong'"
check "the damaged tables are still as they were" is_same "$(count_of production tasks)$(count_of production "cards WHERE notes = 'damaged'")" 03
check "the restore succeeds" restore_in_place
check "a dropped table is back" is_same "$(count_of production card_moves)" 2
check "deleted rows are back" is_same "$(count_of production tasks)" 2
check "changed rows are back" is_same "$(count_of production "cards WHERE notes = 'damaged'")" 0
check "the person who left is gone from DaiBX" is_same "$(count_of production "users WHERE id = '$person_who_left'")" 0
check "their erasure is in the security log" is_same "$(count_of production "security_events WHERE event_type = 'account_deleted' AND details->>'erased_by' = 'restore'")" 1
check "Accounts and Study Aid are unchanged" is_same "$(rows_outside_daibx)" "$other_rows_before"
check "everyone is signed out of DaiBX" is_same "$(count_of production sessions)" 0
check "the app can write" app_can production "INSERT INTO auth_throttles (key) VALUES ('write:test')"
check "every grant is the same as before the damage" is_same "$(grants_of production)" "$grants_before"
check "the app can't change the activity log" is_refused app_can production "UPDATE activity_entries SET title = 'x'"
check "the app can't change the security log" is_refused app_can production 'DELETE FROM security_events'
check "the Data API is closed" is_same "$(tables_open_to_the_data_api production)" 0
check "DaiBX's migrations are current" migrations_are_current production
check "running it twice is safe" restore_in_place
ask production --command='DELETE FROM accounts.app_messages' --command='DELETE FROM accounts.users'
check "it stops when Accounts is empty" is_refused restore_in_place
check "and nobody was erased" is_same "$(count_of production users)" 2

echo "B. The whole database is gone"
stop_postgres
rm -rf "${test_folder:?}/postgres"
start_postgres
create_database new_project
check "the restore succeeds on a server that never had the apps" env \
  RESTORE_DATABASE_URL="$server_url/new_project" "$ops_folder/restore-into-empty-database.sh" "$opened_folder"
check "three people are back in both apps" is_same "$(count_of new_project users)$(count_of new_project accounts.users)" 33
echo "$account_ref_of_person_who_left" >"$test_folder/deleted-accounts.txt"
echo '00000000-0000-4000-8000-000002000099' >>"$test_folder/deleted-accounts.txt"
check "the person named in the log is erased" erase_people_in_deletion_log new_project "$test_folder/deleted-accounts.txt"
check "they are gone from both apps" is_same "$(count_of new_project "users WHERE id = '$person_who_left'")$(count_of new_project "accounts.users WHERE id = '$person_who_left'")" 00
check "the other two are still there" is_same "$(count_of new_project users)$(count_of new_project accounts.users)" 22
check "each of their apps will be told" is_same "$(count_of new_project "accounts.app_messages WHERE kind = 'erase' AND subject = '$person_who_left'")" 2
: >"$test_folder/nobody.txt"
check "an empty log erases nobody" erase_people_in_deletion_log new_project "$test_folder/nobody.txt"
check "the backup login is made read-only again" ask new_project --file="$ops_folder/create-backup-role.sql"
check "DaiBX's migrations are current" migrations_are_current new_project
check "the Data API is closed" is_same "$(tables_open_to_the_data_api new_project)" 0
check "every grant is the same as in the lost database" is_same "$(grants_of new_project)" "$grants_before"
check "the app can write" app_can new_project "INSERT INTO auth_throttles (key) VALUES ('write:test')"

report
