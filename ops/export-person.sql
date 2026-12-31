SELECT jsonb_pretty(jsonb_build_object(
    'exportedAt', now(),
    'person', to_jsonb(person),
    'sessions', (
        SELECT coalesce(jsonb_agg(
            to_jsonb(person_session) - 'accounts_id_token' || jsonb_build_object('tokens', (
                SELECT coalesce(
                    jsonb_agg(to_jsonb(session_token) - 'token_hash' ORDER BY session_token.issued_at, session_token.id),
                    '[]'
                )
                FROM session_tokens AS session_token
                WHERE session_token.session_id = person_session.id
            ))
            ORDER BY person_session.created_at, person_session.id
        ), '[]')
        FROM sessions AS person_session
        WHERE person_session.user_id = person.id
    ),
    'categories', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.created_at, owned_row.id), '[]')
        FROM categories AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'task_groups', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) - 'search_vector' ORDER BY owned_row.created_at, owned_row.id), '[]')
        FROM task_groups AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'tasks', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) - 'search_vector' ORDER BY owned_row.group_id, owned_row.parent_id NULLS FIRST, owned_row.position, owned_row.id), '[]')
        FROM tasks AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'boards', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.created_at, owned_row.id), '[]')
        FROM boards AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'board_lists', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.board_id, owned_row.position, owned_row.id), '[]')
        FROM board_lists AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'board_properties', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.board_id, owned_row.position, owned_row.id), '[]')
        FROM board_properties AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'property_options', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.property_id, owned_row.position, owned_row.id), '[]')
        FROM property_options AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'cards', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) - 'search_vector' ORDER BY owned_row.board_id, owned_row.created_at, owned_row.id), '[]')
        FROM cards AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'card_property_values', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.card_id, owned_row.property_id), '[]')
        FROM card_property_values AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'card_moves', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.moved_at, owned_row.id), '[]')
        FROM card_moves AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'card_triggers', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.card_id, owned_row.kind), '[]')
        FROM card_triggers AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'card_schedules', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.created_at, owned_row.id), '[]')
        FROM card_schedules AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'schedule_runs', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.ran_at, owned_row.id), '[]')
        FROM schedule_runs AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'event_series', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) - 'search_vector' ORDER BY owned_row.created_at, owned_row.id), '[]')
        FROM event_series AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'event_exceptions', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.series_id, owned_row.original_start), '[]')
        FROM event_exceptions AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'calendar_events', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) - 'search_vector' ORDER BY owned_row.starts_at, owned_row.id), '[]')
        FROM calendar_events AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'activity_entries', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.occurred_at, owned_row.id), '[]')
        FROM activity_entries AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'push_devices', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) - ARRAY['endpoint', 'p256dh', 'auth_secret'] ORDER BY owned_row.created_at, owned_row.id), '[]')
        FROM push_devices AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'push_deliveries', (
        SELECT coalesce(jsonb_agg(to_jsonb(owned_row) ORDER BY owned_row.sent_at, owned_row.device_id, owned_row.kind, owned_row.subject_key), '[]')
        FROM push_deliveries AS owned_row
        WHERE owned_row.user_id = person.id
    ),
    'auth_throttles', (
        SELECT coalesce(jsonb_agg(to_jsonb(attempt_counter) ORDER BY attempt_counter.key), '[]')
        FROM auth_throttles AS attempt_counter
        WHERE split_part(attempt_counter.key, ':', 2) = person.id::text
           OR split_part(attempt_counter.key, ':', 2) IN (
               SELECT push_device.id::text FROM push_devices AS push_device WHERE push_device.user_id = person.id
           )
    ),
    'security_events', (
        SELECT coalesce(jsonb_agg(to_jsonb(security_event) ORDER BY security_event.occurred_at, security_event.id), '[]')
        FROM security_events AS security_event
        WHERE security_event.subject_ref = person.security_ref
    )
))
FROM users AS person
WHERE person.email = CAST(:'account_email' AS citext);
