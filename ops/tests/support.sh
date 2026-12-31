: "${ACCOUNTS_REPOSITORY:?Set ACCOUNTS_REPOSITORY to a checkout of the accounts repository}"

tests_folder="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ops_folder="$(dirname "$tests_folder")"
test_folder="$(mktemp -d)"
postgres_port="${TEST_POSTGRES_PORT:-55472}"
storage_port="${TEST_STORAGE_PORT:-55473}"
server_url="postgres://postgres@localhost:$postgres_port"
storage_pid=""
passed_count=0
failed_count=0

start_postgres() {
  LC_ALL=en_US.UTF-8 initdb --pgdata="$test_folder/postgres" --username=postgres --auth=trust \
    --locale=C --encoding=UTF8 >/dev/null
  LC_ALL=en_US.UTF-8 pg_ctl --pgdata="$test_folder/postgres" --log="$test_folder/postgres.log" --wait \
    --options="-p $postgres_port -k '' -c fsync=off -c full_page_writes=off -c synchronous_commit=off" \
    start >/dev/null
}

stop_postgres() {
  pg_ctl --pgdata="$test_folder/postgres" --mode=fast --wait stop >/dev/null 2>&1 || true
}

clean_up() {
  if [ -n "$storage_pid" ]; then
    kill "$storage_pid" 2>/dev/null || true
    wait "$storage_pid" 2>/dev/null || true
  fi
  stop_postgres
  rm -rf "${test_folder:?}"
}
trap clean_up EXIT

ask() {
  psql "$server_url/$1" --no-psqlrc --quiet --tuples-only --no-align --set=ON_ERROR_STOP=1 "${@:2}"
}

create_database() {
  ask postgres --command="DROP DATABASE IF EXISTS $1 WITH (FORCE)" --command="CREATE DATABASE $1" 2>/dev/null
}

create_hosted_database() {
  create_database "$1"
  ask "$1" --file="$ops_folder/create-database-roles.sql"
  ask "$1" \
    --command='ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON TABLES TO anon, authenticated, service_role' \
    --command='ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON FUNCTIONS TO anon, authenticated, service_role'
}

create_production_copy() {
  local migration_file
  create_hosted_database "$1"
  ask "$1" --command='CREATE EXTENSION citext'
  DATABASE_URL="$server_url/$1" sqlx migrate run --source "$ops_folder/../migrations" >/dev/null
  ask "$1" --command='CREATE SCHEMA accounts' \
    --command='CREATE TABLE accounts._sqlx_migrations (LIKE public._sqlx_migrations INCLUDING ALL)'
  for migration_file in "$ACCOUNTS_REPOSITORY"/migrations/*.sql; do
    ask "$1" --single-transaction --file="$migration_file" 2>/dev/null
  done
  ask "$1" --file="$ops_folder/drop-invite-operator-role.sql" 2>/dev/null
  ask "$1" --file="$ops_folder/create-backup-role.sql"
  ask "$1" --file="$tests_folder/made-up-data.sql"
}

grants_of() {
  ask "$1" --command="
    SELECT object_name, coalesce(grantee_role.rolname, 'everyone'), privilege_type
    FROM (
        SELECT relnamespace::regnamespace || '.' || relname AS object_name, relacl AS object_acl
        FROM pg_class WHERE relkind = 'r' AND relnamespace IN ('public'::regnamespace, 'accounts'::regnamespace)
        UNION ALL
        SELECT oid::regprocedure::text, proacl FROM pg_proc
        WHERE pronamespace IN ('public'::regnamespace, 'accounts'::regnamespace)
          AND NOT EXISTS (SELECT FROM pg_depend WHERE pg_depend.objid = pg_proc.oid AND deptype = 'e')
        UNION ALL
        SELECT 'new ' || defaclobjtype::text || ' in ' || defaclnamespace::regnamespace, defaclacl FROM pg_default_acl
        UNION ALL
        SELECT 'schema ' || nspname, nspacl FROM pg_namespace WHERE nspname IN ('public', 'accounts')
    ) AS objects
    CROSS JOIN LATERAL aclexplode(object_acl) AS object_grant
    LEFT JOIN pg_roles AS grantee_role ON grantee_role.oid = object_grant.grantee
    WHERE NOT (object_name = 'public._sqlx_migrations'
        AND grantee_role.rolname IN ('anon', 'authenticated', 'service_role'))
    ORDER BY 1, 2, 3"
}

tables_open_to_the_data_api() {
  ask "$1" --command="
    SELECT count(*) FROM pg_class
    CROSS JOIN unnest(ARRAY['anon', 'authenticated', 'service_role']) AS data_api_role_name
    WHERE relkind = 'r' AND relnamespace IN ('public'::regnamespace, 'accounts'::regnamespace)
      AND has_table_privilege(data_api_role_name, pg_class.oid, 'SELECT')"
}

check() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    passed_count=$((passed_count + 1))
    printf 'PASS  %s\n' "$label"
  else
    failed_count=$((failed_count + 1))
    printf 'FAIL  %s\n' "$label"
  fi
}

is_refused() {
  ! "$@"
}

is_same() {
  [ "$1" = "$2" ]
}

report() {
  printf '\n%s passed, %s failed\n' "$passed_count" "$failed_count"
  [ "$failed_count" -eq 0 ]
}
