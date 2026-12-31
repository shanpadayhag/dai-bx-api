DO $$
DECLARE
    restored_table record;
    data_api_role_name text;
BEGIN
    FOR restored_table IN
        SELECT schemaname, tablename FROM pg_tables WHERE schemaname IN ('public', 'accounts')
    LOOP
        FOREACH data_api_role_name IN ARRAY ARRAY['anon', 'authenticated', 'service_role']
        LOOP
            IF EXISTS (SELECT FROM pg_roles WHERE rolname = data_api_role_name) THEN
                EXECUTE format(
                    'REVOKE ALL ON TABLE %I.%I FROM %I',
                    restored_table.schemaname, restored_table.tablename, data_api_role_name
                );
            END IF;
        END LOOP;
    END LOOP;
END
$$;
