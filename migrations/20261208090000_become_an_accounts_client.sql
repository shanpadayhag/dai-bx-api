ALTER TABLE users
    ALTER COLUMN password_hash DROP NOT NULL,
    ALTER COLUMN terms_version DROP NOT NULL,
    ALTER COLUMN terms_presented_at DROP NOT NULL;

ALTER TABLE sessions
    ADD COLUMN accounts_sid uuid,
    ADD COLUMN accounts_id_token text CHECK (char_length(accounts_id_token) <= 4096);

CREATE INDEX sessions_accounts_sid_index ON sessions (accounts_sid);

CREATE TABLE sign_in_requests (
    id uuid PRIMARY KEY,
    state_hash bytea NOT NULL UNIQUE CHECK (octet_length(state_hash) = 32),
    nonce text NOT NULL CHECK (char_length(nonce) = 43),
    code_verifier_sealed bytea NOT NULL,
    return_path text NOT NULL CHECK (char_length(return_path) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);

CREATE INDEX sign_in_requests_expires_at_index ON sign_in_requests (expires_at);

CREATE TABLE backchannel_jtis (
    jti text PRIMARY KEY CHECK (char_length(jti) BETWEEN 1 AND 128),
    received_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX backchannel_jtis_received_at_index ON backchannel_jtis (received_at);

DO $$
DECLARE
    client_table_name text;
    data_api_role_name text;
BEGIN
    FOREACH client_table_name IN ARRAY ARRAY['sign_in_requests', 'backchannel_jtis']
    LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', client_table_name);
        FOREACH data_api_role_name IN ARRAY ARRAY['anon', 'authenticated', 'service_role']
        LOOP
            IF EXISTS (SELECT FROM pg_roles WHERE rolname = data_api_role_name) THEN
                EXECUTE format('REVOKE ALL ON TABLE %I FROM %I', client_table_name, data_api_role_name);
            END IF;
        END LOOP;
        EXECUTE format(
            'CREATE POLICY daibx_app_reads_and_writes ON %I FOR ALL TO daibx_app USING (true) WITH CHECK (true)',
            client_table_name
        );
    END LOOP;
END
$$;

CREATE OR REPLACE FUNCTION purge_expired_auth_data() RETURNS void
LANGUAGE sql
SECURITY INVOKER
SET search_path = public
AS $$
    DELETE FROM security_events WHERE occurred_at < now() - interval '12 months';

    DELETE FROM sessions
    WHERE revoked_at IS NOT NULL
       OR last_seen_at < now() - interval '7 days'
       OR created_at < now() - interval '30 days';

    DELETE FROM session_tokens WHERE expires_at < now();

    DELETE FROM auth_challenges WHERE expires_at < now();

    DELETE FROM email_tokens WHERE expires_at < now();

    DELETE FROM remembered_devices WHERE expires_at < now() OR revoked_at IS NOT NULL;

    DELETE FROM known_browsers WHERE expires_at < now();

    DELETE FROM invites WHERE expires_at < now() AND used_at IS NULL;

    DELETE FROM auth_throttles
    WHERE window_started_at < now() - interval '1 day'
      AND (blocked_until IS NULL OR blocked_until < now() - interval '1 day');

    DELETE FROM sign_in_requests WHERE expires_at < now();

    DELETE FROM backchannel_jtis WHERE received_at < now() - interval '1 day';
$$;
