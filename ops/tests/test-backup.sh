#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/support.sh"

export BACKUPS_ENDPOINT="http://127.0.0.1:$storage_port"
export AWS_ACCESS_KEY_ID=made-up AWS_SECRET_ACCESS_KEY=made-up AWS_REGION=ap-southeast-1 AWS_MAX_ATTEMPTS=1
storage_folder="$test_folder/storage"
behaviour_file="$test_folder/behaviour"
key_file="$test_folder/key.txt"
output_file="$test_folder/output"
opened_folder="$test_folder/opened"
backup_login_port="$postgres_port"

start_fake_storage() {
  mkdir "$storage_folder"
  echo works >"$behaviour_file"
  python3 -I "$tests_folder/fake-storage.py" "$storage_port" "$storage_folder" "$behaviour_file" &
  storage_pid=$!
  curl --silent --output /dev/null --retry 20 --retry-connrefused --retry-delay 1 --head "$BACKUPS_ENDPOINT/x"
}

back_up() {
  create_database restored
  rm -f "${storage_folder:?}"/*
  BACKUP_DATABASE_URL="postgres://daibx_backup@localhost:$backup_login_port/production" \
    RESTORE_DATABASE_URL="$server_url/restored" "$ops_folder/backup-database.sh" >"$output_file" 2>&1
}

fails_saying() {
  local expected_reason="$1"
  if back_up; then return 1; fi
  grep -q "Backup failed: $expected_reason" "$output_file" && ! grep -q 'Backed up' "$output_file"
}

stored_nothing() {
  [ -z "$(ls -A "$storage_folder")" ]
}

with_storage_that() {
  local result=0
  echo "$1" >"$behaviour_file"
  "${@:2}" || result=$?
  echo works >"$behaviour_file"
  return "$result"
}

restore_opened_backup() {
  RESTORE_DATABASE_URL="$server_url/$1" "$ops_folder/restore-into-empty-database.sh" "$opened_folder"
}

backup_login_can() {
  psql "postgres://daibx_backup@localhost:$postgres_port/production" --no-psqlrc --quiet \
    --set=ON_ERROR_STOP=1 --command='SET default_transaction_read_only = off' --command="$1"
}

backup_login_changes_no_table() {
  backup_login_can "
    DO \$\$
    DECLARE
        table_name text;
        refused_statement text;
        was_refused boolean;
    BEGIN
        FOR table_name IN
            SELECT format('%I.%I', schemaname, tablename) FROM pg_tables WHERE schemaname IN ('public', 'accounts')
        LOOP
            EXECUTE 'SELECT 1 FROM ' || table_name || ' LIMIT 1';
            FOREACH refused_statement IN ARRAY ARRAY['DELETE FROM ' || table_name, 'TRUNCATE ' || table_name || ' CASCADE']
            LOOP
                was_refused := false;
                BEGIN
                    EXECUTE refused_statement;
                EXCEPTION WHEN insufficient_privilege THEN
                    was_refused := true;
                END;
                IF NOT was_refused THEN
                    RAISE EXCEPTION 'allowed: %', refused_statement;
                END IF;
            END LOOP;
        END LOOP;
    END
    \$\$"
}

start_postgres
start_fake_storage
create_production_copy production
age-keygen --output "$key_file" 2>/dev/null
age-keygen --output "$test_folder/other-key.txt" 2>/dev/null
BACKUP_PUBLIC_KEY="$(age-keygen -y "$key_file")"
export BACKUP_PUBLIC_KEY

check "a good night succeeds" back_up
sed 's/^/      /' "$output_file"
check "the log is one line, with counts only" grep -qE \
  '^Backed up [0-9]+ rows in 45 tables to nightly/[0-9TZ-]+\.tar\.age \([0-9]+ bytes, SHA-256 [0-9a-f]{64}\)$' "$output_file"
check "nothing else is logged" is_same "$(wc -l <"$output_file" | tr -d ' ')" 1
check "one file is stored" is_same "$(ls "$storage_folder" | wc -l | tr -d ' ')" 1
sealed_file="$(ls "$storage_folder"/*)"
check "the log has the stored file's fingerprint" grep -q "$(shasum -a 256 "$sealed_file" | cut -d ' ' -f 1)" "$output_file"
check "the sealed file shows no text" is_refused grep -qa 'Person 1' "$sealed_file"
check "it stays shut for another key" is_refused \
  age --decrypt --identity "$test_folder/other-key.txt" --output /dev/null "$sealed_file"
check "it opens with the right key" \
  age --decrypt --identity "$key_file" --output "$test_folder/opened.tar" "$sealed_file"
mkdir "$opened_folder"
tar --extract --file="$test_folder/opened.tar" --directory="$opened_folder"
create_hosted_database opened
check "it restores into a new hosted database" restore_opened_backup opened
check "a database that has tables is not restored over" is_refused restore_opened_backup opened
check "sessions, codes and devices are left out" is_same \
  "$(grep -v _sqlx_migrations "$opened_folder/rows.tsv" | awk -F '\t' '$2 == 0' | wc -l | tr -d ' ')" 16
check "every other table has rows" is_same \
  "$(awk -F '\t' '$2 > 0' "$opened_folder/rows.tsv" | wc -l | tr -d ' ')" 28
check "every grant is the same as before" is_same "$(grants_of production)" "$(grants_of opened)"
check "no restored table is open to the Data API" is_same "$(tables_open_to_the_data_api opened)" 0
sed -i.original 's/^public.tasks.*/public.tasks	2/' "$opened_folder/rows.tsv"
create_hosted_database opened
check "a restore with other counts is refused" is_refused restore_opened_backup opened

check "the backup login reads every table and changes none" backup_login_changes_no_table
check "the backup login makes no table" is_refused backup_login_can 'CREATE TABLE public.not_allowed (id integer)'
ask production --command='CREATE TABLE public.added_later (id integer)' \
  --command='CREATE TABLE accounts.added_later (id integer)'
check "tables added later are backed up too" back_up
ask production --command='DROP TABLE public.added_later, accounts.added_later'

ask production --command='ALTER TABLE push_deliveries RENAME TO push_sends'
check "a missing table on the left-out list fails the night" \
  fails_saying 'the table public.push_deliveries no longer exists'
check "and nothing is stored" stored_nothing
ask production --command='ALTER TABLE push_sends RENAME TO push_deliveries'

ask production \
  --command='CREATE FUNCTION public.smallest_id() RETURNS integer LANGUAGE sql AS $$ SELECT 1 $$' \
  --command='CREATE TABLE public.secret_notes (id integer CHECK (id >= public.smallest_id()), note text)' \
  --command="INSERT INTO public.secret_notes VALUES (1, 'a private note')" \
  --command='CREATE OR REPLACE FUNCTION public.smallest_id() RETURNS integer LANGUAGE sql AS $$ SELECT 100 $$'
check "a dump that can't be restored fails the night" \
  fails_saying "the dump could not be restored with the same rows"
check "and nothing is stored" stored_nothing
check "and the log quotes no row" is_refused grep -q 'private note' "$output_file"
ask production --command='DROP TABLE public.secret_notes' --command='DROP FUNCTION public.smallest_id()'

export MAX_BACKUP_BYTES=1000
check "a file over the limit fails the night" fails_saying 'the file has [0-9]* bytes, more than 1000'
check "and nothing is stored" stored_nothing
unset MAX_BACKUP_BYTES

check "a refused upload fails the night" \
  with_storage_that refuses-uploads fails_saying 'the file could not be uploaded (AccessDenied)'
check "a half-stored file fails the night" \
  with_storage_that loses-the-end fails_saying 'only [0-9]* of [0-9]* bytes arrived'
check "a storage without its lock fails the night" \
  with_storage_that has-no-lock fails_saying 'the storage let a stored backup be replaced'
check "an unclear answer about the lock fails the night" \
  with_storage_that breaks-after-storing fails_saying 'the storage did not say'
backup_login_port=1
check "a database that can't be reached fails the night" \
  fails_saying 'the database could not be reached'

report
