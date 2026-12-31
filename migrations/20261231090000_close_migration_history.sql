DO $$
DECLARE
    data_api_role_name text;
BEGIN
    ALTER TABLE _sqlx_migrations ENABLE ROW LEVEL SECURITY;
    FOREACH data_api_role_name IN ARRAY ARRAY['anon', 'authenticated', 'service_role']
    LOOP
        IF EXISTS (SELECT FROM pg_roles WHERE rolname = data_api_role_name) THEN
            EXECUTE format('REVOKE ALL ON TABLE _sqlx_migrations FROM %I', data_api_role_name);
        END IF;
    END LOOP;
END
$$;
