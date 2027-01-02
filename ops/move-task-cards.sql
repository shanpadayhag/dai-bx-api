DO $$
DECLARE
    rows_before text;
    rows_after text;
    linked_card_count bigint;
    lone_card_count bigint;
    moved_card_count bigint;
    lone_card_count_after bigint;
BEGIN
    LOCK TABLE task_groups, tasks, cards, calendar_events IN SHARE ROW EXCLUSIVE MODE;

    SELECT concat_ws(
        ' ',
        (SELECT count(*) FROM task_groups),
        (SELECT count(*) FROM tasks),
        (SELECT count(*) FROM tasks WHERE completed_at IS NOT NULL),
        (SELECT count(*) FROM tasks WHERE card_id IS NOT NULL),
        (SELECT count(*) FROM cards),
        (SELECT count(*) FROM calendar_events),
        (SELECT count(*) FROM card_moves),
        (SELECT count(*) FROM activity_entries)
    ) INTO rows_before;

    CREATE TEMPORARY TABLE chosen_links ON COMMIT DROP AS
    SELECT DISTINCT ON (cards.id)
        cards.id AS card_id,
        tasks.id AS task_id,
        cards.due_date,
        cards.due_time,
        concat_ws(
            E'\n',
            CASE WHEN cards.title <> tasks.name THEN 'Was called: ' || cards.title END,
            CASE
                WHEN tasks.due_date IS NOT NULL AND cards.due_date IS NOT NULL
                    AND (tasks.due_date, tasks.due_time) IS DISTINCT FROM (cards.due_date, cards.due_time)
                THEN concat_ws(
                    ' ', 'Was due:', to_char(cards.due_date, 'YYYY-MM-DD'), to_char(cards.due_time, 'HH24:MI')
                )
            END,
            nullif(cards.notes, '')
        ) AS notes
    FROM cards
    JOIN tasks ON tasks.card_id = cards.id AND tasks.user_id = cards.user_id
    WHERE cards.title IS NOT NULL
        AND tasks.parent_id IS NULL
        AND NOT EXISTS (SELECT FROM cards AS other_cards WHERE other_cards.task_id = tasks.id)
    ORDER BY cards.id, tasks.completed_at IS NOT NULL, tasks.created_at DESC, tasks.id DESC;

    SELECT count(*) INTO linked_card_count FROM chosen_links;
    SELECT count(*) INTO lone_card_count FROM cards WHERE title IS NOT NULL;

    IF EXISTS (SELECT FROM chosen_links WHERE char_length(notes) > 20000) THEN
        RAISE EXCEPTION 'Nothing was changed: the old name or due date does not fit in the notes of a card';
    END IF;

    UPDATE tasks
    SET due_date = chosen_links.due_date, due_time = chosen_links.due_time
    FROM chosen_links
    WHERE tasks.id = chosen_links.task_id
        AND tasks.due_date IS NULL
        AND chosen_links.due_date IS NOT NULL;

    UPDATE cards
    SET task_id = chosen_links.task_id, title = NULL, due_date = NULL, due_time = NULL, notes = chosen_links.notes
    FROM chosen_links
    WHERE cards.id = chosen_links.card_id;
    GET DIAGNOSTICS moved_card_count = ROW_COUNT;

    UPDATE calendar_events
    SET task_id = chosen_links.task_id, card_id = NULL
    FROM chosen_links
    WHERE calendar_events.card_id = chosen_links.card_id
        AND calendar_events.ends_at IS NULL
        AND NOT EXISTS (
            SELECT FROM calendar_events AS running_events
            WHERE running_events.task_id = chosen_links.task_id AND running_events.ends_at IS NULL
        );

    SELECT concat_ws(
        ' ',
        (SELECT count(*) FROM task_groups),
        (SELECT count(*) FROM tasks),
        (SELECT count(*) FROM tasks WHERE completed_at IS NOT NULL),
        (SELECT count(*) FROM tasks WHERE card_id IS NOT NULL),
        (SELECT count(*) FROM cards),
        (SELECT count(*) FROM calendar_events),
        (SELECT count(*) FROM card_moves),
        (SELECT count(*) FROM activity_entries)
    ) INTO rows_after;
    SELECT count(*) INTO lone_card_count_after FROM cards WHERE title IS NOT NULL;

    IF rows_after <> rows_before
        OR moved_card_count <> linked_card_count
        OR lone_card_count_after <> lone_card_count - linked_card_count THEN
        RAISE EXCEPTION 'Nothing was changed: the counts differ, % before and % after', rows_before, rows_after;
    END IF;

    RAISE NOTICE 'Cards that became tasks: %. Cards on their own: %.', moved_card_count, lone_card_count_after;
END
$$;
