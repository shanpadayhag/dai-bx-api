-- Sign-in moved to Accounts. Refuse to drop a credential Accounts doesn't hold yet,
-- so this only runs after ops/move-daibx-accounts.sql in the accounts repo.
DO $$
DECLARE
    unmoved_user_count bigint;
BEGIN
    IF EXISTS (SELECT FROM users WHERE password_hash IS NOT NULL) THEN
        IF to_regclass('accounts.users') IS NULL THEN
            RAISE EXCEPTION 'Accounts is not on this database yet: run ops/move-daibx-accounts.sql first';
        END IF;
        EXECUTE 'SELECT count(*) FROM users daibx_user
                 WHERE daibx_user.password_hash IS NOT NULL
                   AND NOT EXISTS (SELECT FROM accounts.users moved_user WHERE moved_user.id = daibx_user.id)'
            INTO unmoved_user_count;
        IF unmoved_user_count > 0 THEN
            RAISE EXCEPTION '% DaiBX users are not in Accounts yet: run ops/move-daibx-accounts.sql first',
                unmoved_user_count;
        END IF;
    END IF;
END
$$;

-- Dropping invites also removes the invite operator's only grant; the role itself belongs to the
-- whole server and is dropped by ops/drop-invite-operator-role.sql.
DROP TABLE invites, email_tokens, auth_challenges, remembered_devices, recovery_codes,
    known_browsers, pending_sign_in_alerts;

DROP TYPE auth_challenge_purpose, email_token_purpose;

ALTER TABLE users
    DROP COLUMN email_verified_at,
    DROP COLUMN password_hash,
    DROP COLUMN totp_secret_encrypted,
    DROP COLUMN totp_last_used_step,
    DROP COLUMN mfa_enabled_at,
    DROP COLUMN terms_version,
    DROP COLUMN terms_presented_at;

-- Only the write and test-push throttles stay in DaiBX.
DELETE FROM auth_throttles WHERE key NOT LIKE 'write:%' AND key NOT LIKE 'test\_push:%';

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

    DELETE FROM auth_throttles
    WHERE window_started_at < now() - interval '1 day'
      AND (blocked_until IS NULL OR blocked_until < now() - interval '1 day');

    DELETE FROM sign_in_requests WHERE expires_at < now();

    DELETE FROM backchannel_jtis WHERE received_at < now() - interval '1 day';
$$;
