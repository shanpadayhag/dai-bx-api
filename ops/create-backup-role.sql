DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'daibx_backup') THEN
        CREATE ROLE daibx_backup;
    END IF;
END
$$;

ALTER ROLE daibx_backup WITH LOGIN NOINHERIT BYPASSRLS CONNECTION LIMIT 5;
ALTER ROLE daibx_backup SET default_transaction_read_only = on;

DO $$
DECLARE
    backed_up_schema_name text;
BEGIN
    FOREACH backed_up_schema_name IN ARRAY ARRAY['public', 'accounts']
    LOOP
        EXECUTE format('GRANT USAGE ON SCHEMA %I TO daibx_backup', backed_up_schema_name);
        EXECUTE format('GRANT SELECT ON ALL TABLES IN SCHEMA %I TO daibx_backup', backed_up_schema_name);
        EXECUTE format('GRANT SELECT ON ALL SEQUENCES IN SCHEMA %I TO daibx_backup', backed_up_schema_name);
        EXECUTE format('ALTER DEFAULT PRIVILEGES IN SCHEMA %I GRANT SELECT ON TABLES TO daibx_backup', backed_up_schema_name);
        EXECUTE format('ALTER DEFAULT PRIVILEGES IN SCHEMA %I GRANT SELECT ON SEQUENCES TO daibx_backup', backed_up_schema_name);
    END LOOP;
END
$$;
