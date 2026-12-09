-- Run once per hosted database as the Supabase owner role, after the migration that dropped invites.
-- Accounts makes invites now, so DaiBX's invite operator role has nothing left to do.
DROP OWNED BY invite_operator;
DROP ROLE invite_operator;
