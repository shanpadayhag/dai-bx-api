CREATE TEMP TABLE deletion_log_refs (security_ref uuid PRIMARY KEY);

\set copy_command '\\copy deletion_log_refs FROM ' :'deletion_log_file'
:copy_command

DO $$
DECLARE
    erased_accounts_count bigint;
BEGIN
    INSERT INTO accounts.security_events (id, event_type, subject_ref)
    SELECT gen_random_uuid(), 'account_deleted', account.security_ref
    FROM accounts.users AS account
    JOIN deletion_log_refs USING (security_ref);

    INSERT INTO accounts.app_messages (id, client_id, kind, subject)
    SELECT gen_random_uuid(), client_grant.client_id, 'erase', client_grant.user_id
    FROM accounts.client_grants AS client_grant
    JOIN accounts.users AS account ON account.id = client_grant.user_id
    JOIN accounts.clients AS client ON client.id = client_grant.client_id
    JOIN deletion_log_refs USING (security_ref)
    WHERE client.retired_at IS NULL;

    DELETE FROM accounts.users AS account
    USING deletion_log_refs
    WHERE account.security_ref = deletion_log_refs.security_ref;
    GET DIAGNOSTICS erased_accounts_count = ROW_COUNT;

    RAISE NOTICE 'Erased % accounts named in the deletion log', erased_accounts_count;
END
$$;
