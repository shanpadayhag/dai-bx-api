\set ON_ERROR_STOP on
BEGIN;

CREATE FUNCTION pg_temp.made_up_id(kind integer, person integer) RETURNS uuid
    LANGUAGE sql IMMUTABLE
AS $$ SELECT format('00000000-0000-4000-8000-%s%s', lpad(kind::text, 6, '0'), lpad(person::text, 6, '0'))::uuid $$;
CREATE FUNCTION pg_temp.made_up_hash(kind integer, person integer) RETURNS bytea
    LANGUAGE sql IMMUTABLE
AS $$ SELECT sha256(convert_to(kind || '-' || person, 'UTF8')) $$;

CREATE TEMP TABLE people ON COMMIT DROP AS SELECT generate_series(1, 3) AS person;

INSERT INTO accounts.clients (
    id, display_name, brand_light, brand_ink_light, brand_text_light, brand_dark, brand_ink_dark,
    brand_text_dark, logo, secret_hash, redirect_uris, backchannel_uri
)
SELECT client_id, client_id, '#000000', '#ffffff', '#000000', '#ffffff', '#000000', '#ffffff', 'app.svg',
       pg_temp.made_up_hash(1, client_number::integer), ARRAY['http://localhost/callback'], 'http://localhost/backchannel'
FROM unnest(ARRAY['daibx', 'study-aid']) WITH ORDINALITY AS made_up_clients (client_id, client_number);

INSERT INTO accounts.users (id, security_ref, name, email, email_verified_at, password_hash, terms_version, terms_presented_at)
SELECT pg_temp.made_up_id(1, person), pg_temp.made_up_id(2, person), 'Person ' || person,
       'person' || person || '@example.test', now(), 'not-a-password', 'draft-1', now()
FROM people;
INSERT INTO accounts.recovery_codes (id, user_id, code_phc)
SELECT pg_temp.made_up_id(3, person), pg_temp.made_up_id(1, person), 'not-a-code' FROM people;
INSERT INTO accounts.known_browsers (id, user_id, token_hash, expires_at)
SELECT pg_temp.made_up_id(4, person), pg_temp.made_up_id(1, person), pg_temp.made_up_hash(4, person), now() + interval '1 day' FROM people;
INSERT INTO accounts.client_grants (user_id, client_id)
SELECT pg_temp.made_up_id(1, person), clients.id FROM people CROSS JOIN accounts.clients;
INSERT INTO accounts.invites (id, code_hash, expires_at, used_at, used_by_user_id)
SELECT pg_temp.made_up_id(5, person), pg_temp.made_up_hash(5, person), now(), now(), pg_temp.made_up_id(1, person) FROM people;
INSERT INTO accounts.security_events (id, event_type, subject_ref)
SELECT pg_temp.made_up_id(6, person), 'sign_up', pg_temp.made_up_id(2, person) FROM people;
INSERT INTO accounts.app_messages (id, client_id, kind, subject)
VALUES (pg_temp.made_up_id(7, 9), 'daibx', 'erase', pg_temp.made_up_id(1, 9));

INSERT INTO accounts.accounts_sessions (id, user_id)
SELECT pg_temp.made_up_id(10, person), pg_temp.made_up_id(1, person) FROM people;
INSERT INTO accounts.accounts_session_tokens (id, accounts_session_id, kind, token_hash, expires_at)
SELECT pg_temp.made_up_id(11, person), pg_temp.made_up_id(10, person), 'access', pg_temp.made_up_hash(11, person), now() FROM people;
INSERT INTO accounts.authorization_requests (id, client_id, redirect_uri, state, nonce, code_challenge, expires_at)
SELECT pg_temp.made_up_id(12, person), 'daibx', 'http://localhost/callback', 'state', 'nonce', repeat('a', 43), now() FROM people;
INSERT INTO accounts.authorization_codes (
    id, code_hash, client_id, user_id, accounts_session_id, redirect_uri, code_challenge, nonce, auth_time, expires_at
)
SELECT pg_temp.made_up_id(13, person), pg_temp.made_up_hash(13, person), 'daibx', pg_temp.made_up_id(1, person),
       pg_temp.made_up_id(10, person), 'http://localhost/callback', repeat('a', 43), 'nonce', now(), now()
FROM people;
INSERT INTO accounts.auth_challenges (id, user_id, purpose, token_hash, expires_at)
SELECT pg_temp.made_up_id(14, person), pg_temp.made_up_id(1, person), 'mfa_verify', pg_temp.made_up_hash(14, person), now() FROM people;
INSERT INTO accounts.email_tokens (id, user_id, purpose, token_hash, expires_at)
SELECT pg_temp.made_up_id(15, person), pg_temp.made_up_id(1, person), 'verify_email', pg_temp.made_up_hash(15, person), now() FROM people;
INSERT INTO accounts.remembered_devices (id, user_id, token_hash, expires_at)
SELECT pg_temp.made_up_id(16, person), pg_temp.made_up_id(1, person), pg_temp.made_up_hash(16, person), now() FROM people;
INSERT INTO accounts.auth_throttles (key) SELECT 'sign_in:' || person FROM people;
INSERT INTO accounts.pending_sign_in_alerts (id, user_id, signed_in_at, sign_in_method)
SELECT pg_temp.made_up_id(17, person), pg_temp.made_up_id(1, person), now(), 'authenticator' FROM people;

INSERT INTO users (id, security_ref, name, email)
SELECT pg_temp.made_up_id(1, person), pg_temp.made_up_id(20, person), 'Person ' || person, 'person' || person || '@example.test' FROM people;
INSERT INTO categories (id, user_id, name, color)
SELECT pg_temp.made_up_id(21, person), pg_temp.made_up_id(1, person), 'Work', '#112233' FROM people;
UPDATE users SET tracked_category_id = categories.id FROM categories WHERE categories.user_id = users.id;
INSERT INTO task_groups (id, user_id, name)
SELECT pg_temp.made_up_id(22, person), pg_temp.made_up_id(1, person), 'Group of ' || person FROM people;
INSERT INTO boards (id, user_id, name)
SELECT pg_temp.made_up_id(23, person), pg_temp.made_up_id(1, person), 'Board' FROM people;
INSERT INTO board_lists (id, user_id, board_id, position, name)
SELECT pg_temp.made_up_id(24, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(23, person), 0, 'To do' FROM people;
INSERT INTO board_properties (id, user_id, board_id, position, name, kind)
SELECT pg_temp.made_up_id(25, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(23, person), 0, 'Size', 'choice' FROM people;
INSERT INTO property_options (id, user_id, property_id, position, name)
SELECT pg_temp.made_up_id(26, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(25, person), 0, 'Small' FROM people;
INSERT INTO cards (id, user_id, board_id, list_id, position, title, notes)
SELECT pg_temp.made_up_id(27, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(23, person),
       pg_temp.made_up_id(24, person), 0, 'Card of ' || person, E'A note\twith a tab,\na new line and \\ a slash'
FROM people;
INSERT INTO card_property_values (user_id, board_id, card_id, property_id, option_id)
SELECT pg_temp.made_up_id(1, person), pg_temp.made_up_id(23, person), pg_temp.made_up_id(27, person),
       pg_temp.made_up_id(25, person), pg_temp.made_up_id(26, person)
FROM people;
INSERT INTO card_moves (id, user_id, card_id, moved_at, to_list_name, reason)
SELECT pg_temp.made_up_id(28, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(27, person), now(), 'To do', 'by_hand' FROM people;
INSERT INTO card_schedules (id, user_id, board_id, card_id, kind, target_list_id, time_zone, local_start)
SELECT pg_temp.made_up_id(29, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(23, person),
       pg_temp.made_up_id(27, person), 'once', pg_temp.made_up_id(24, person), 'Asia/Manila', now()
FROM people;
INSERT INTO schedule_runs (id, user_id, schedule_id, occurrence_at, ran_at, how, moved)
SELECT pg_temp.made_up_id(30, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(29, person), now(), now(), 'on_time', true FROM people;
INSERT INTO card_triggers (card_id, kind, user_id, board_id, list_id)
SELECT pg_temp.made_up_id(27, person), 'started', pg_temp.made_up_id(1, person), pg_temp.made_up_id(23, person), pg_temp.made_up_id(24, person) FROM people;
INSERT INTO tasks (id, user_id, group_id, position, name, card_id)
SELECT pg_temp.made_up_id(31, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(22, person), 0, 'Task of ' || person, pg_temp.made_up_id(27, person) FROM people;
INSERT INTO event_series (id, user_id, title, time_zone, local_start, duration_minutes, repeat_rule)
SELECT pg_temp.made_up_id(32, person), pg_temp.made_up_id(1, person), 'Gym', 'Asia/Manila', now(), 60,
       '{"frequency":"daily","interval":1,"ends":{"never":true}}'
FROM people;
INSERT INTO event_exceptions (series_id, user_id, original_start)
SELECT pg_temp.made_up_id(32, person), pg_temp.made_up_id(1, person), now() FROM people;
INSERT INTO calendar_events (id, user_id, kind, title, task_id, starts_at, ends_at)
SELECT pg_temp.made_up_id(33, person), pg_temp.made_up_id(1, person), 'tracked', 'Tracked', pg_temp.made_up_id(31, person), now() - interval '1 hour', now() FROM people;
INSERT INTO activity_entries (id, user_id, occurred_at, kind, task_id, title)
SELECT pg_temp.made_up_id(34, person), pg_temp.made_up_id(1, person), now(), 'started', pg_temp.made_up_id(31, person), 'Task' FROM people;
INSERT INTO security_events (id, event_type, subject_ref)
SELECT pg_temp.made_up_id(35, person), 'sign_in_succeeded', pg_temp.made_up_id(20, person) FROM people;

INSERT INTO sessions (id, user_id)
SELECT pg_temp.made_up_id(40, person), pg_temp.made_up_id(1, person) FROM people;
INSERT INTO session_tokens (id, session_id, kind, token_hash, expires_at)
SELECT pg_temp.made_up_id(41, person), pg_temp.made_up_id(40, person), 'access', pg_temp.made_up_hash(41, person), now() FROM people;
INSERT INTO sign_in_requests (id, state_hash, nonce, code_verifier_sealed, return_path, expires_at)
SELECT pg_temp.made_up_id(42, person), pg_temp.made_up_hash(42, person), repeat('n', 43), 'sealed', '/tasks', now() FROM people;
INSERT INTO backchannel_jtis (jti) SELECT 'message-' || person FROM people;
INSERT INTO auth_throttles (key) SELECT 'write:' || person FROM people;
INSERT INTO push_devices (id, user_id, session_id, endpoint, p256dh, auth_secret, device_name, time_zone)
SELECT pg_temp.made_up_id(43, person), pg_temp.made_up_id(1, person), pg_temp.made_up_id(40, person),
       'https://push.example.test/' || person, repeat('p', 87), repeat('s', 22), 'Phone', 'Asia/Manila'
FROM people;
INSERT INTO push_deliveries (device_id, user_id, kind, subject_key, due_at)
SELECT pg_temp.made_up_id(43, person), pg_temp.made_up_id(1, person), 'check_in', 'subject', now() FROM people;

COMMIT;
