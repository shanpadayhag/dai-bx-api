-- Run once per hosted database as the Supabase owner role, after the migration that dropped invites:
--   psql "<owner address>" -v ON_ERROR_STOP=1 -f ops/drop-invite-operator-role.sql
-- Accounts makes invites now, so DaiBX's invite operator role has nothing left to do.
-- Supabase's owner isn't a superuser, so it takes the role first (it created the role, so it may);
-- without that, DROP OWNED is refused. Its USAGE on schema public was granted by pg_database_owner,
-- which a plain REVOKE from the owner doesn't reach, but DROP OWNED does.
BEGIN;
GRANT invite_operator TO CURRENT_USER;
DROP OWNED BY invite_operator;
DROP ROLE invite_operator;
COMMIT;
