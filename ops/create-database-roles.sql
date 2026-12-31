DO $$
DECLARE
    app_role_name text;
    data_api_role_name text;
BEGIN
    FOREACH app_role_name IN ARRAY ARRAY['daibx_app', 'accounts_app', 'daibx_backup']
    LOOP
        IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = app_role_name) THEN
            EXECUTE format('CREATE ROLE %I LOGIN NOINHERIT', app_role_name);
        END IF;
    END LOOP;
    FOREACH data_api_role_name IN ARRAY ARRAY['anon', 'authenticated', 'service_role']
    LOOP
        IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = data_api_role_name) THEN
            EXECUTE format('CREATE ROLE %I NOLOGIN NOINHERIT', data_api_role_name);
        END IF;
    END LOOP;
END
$$;
