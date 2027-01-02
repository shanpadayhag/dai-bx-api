DO $$
DECLARE
    rows_before text;
    rows_after text;
    undone_card_count bigint;
BEGIN
    LOCK TABLE task_groups, tasks, cards IN SHARE ROW EXCLUSIVE MODE;

    SELECT concat_ws(
        ' ',
        (SELECT count(*) FROM task_groups),
        (SELECT count(*) FROM tasks),
        (SELECT count(*) FROM tasks WHERE completed_at IS NOT NULL),
        (SELECT count(*) FROM cards)
    ) INTO rows_before;

    UPDATE tasks
    SET card_id = cards.id
    FROM cards
    WHERE cards.task_id = tasks.id AND tasks.card_id IS DISTINCT FROM cards.id;

    WITH named_cards AS (
        SELECT
            cards.id,
            tasks.name AS task_name,
            tasks.due_date,
            tasks.due_time,
            substring(cards.notes FROM '^Was called: ([^\n]+)(?:\n|$)') AS old_title,
            regexp_replace(cards.notes, '^Was called: [^\n]+(?:\n|$)', '') AS notes
        FROM cards
        JOIN tasks ON tasks.id = cards.task_id
    ),
    dated_cards AS (
        SELECT
            named_cards.*,
            regexp_match(notes, '^Was due: (\d{4}-\d{2}-\d{2})(?: (\d{2}:\d{2}))?(?:\n|$)') AS old_due
        FROM named_cards
    )
    UPDATE cards
    SET task_id = NULL,
        title = coalesce(dated_cards.old_title, dated_cards.task_name),
        due_date = CASE WHEN old_due IS NULL THEN dated_cards.due_date ELSE old_due[1]::date END,
        due_time = CASE WHEN old_due IS NULL THEN dated_cards.due_time ELSE old_due[2]::time END,
        notes = regexp_replace(
            dated_cards.notes, '^Was due: \d{4}-\d{2}-\d{2}(?: \d{2}:\d{2})?(?:\n|$)', ''
        )
    FROM dated_cards
    WHERE cards.id = dated_cards.id;
    GET DIAGNOSTICS undone_card_count = ROW_COUNT;

    UPDATE cards
    SET group_id = NULL, title = task_groups.name
    FROM task_groups
    WHERE task_groups.id = cards.group_id;

    SELECT concat_ws(
        ' ',
        (SELECT count(*) FROM task_groups),
        (SELECT count(*) FROM tasks),
        (SELECT count(*) FROM tasks WHERE completed_at IS NOT NULL),
        (SELECT count(*) FROM cards)
    ) INTO rows_after;

    IF rows_after <> rows_before OR EXISTS (SELECT FROM cards WHERE title IS NULL) THEN
        RAISE EXCEPTION 'Nothing was changed: the counts differ, % before and % after', rows_before, rows_after;
    END IF;

    RAISE NOTICE 'Cards that are no longer tasks: %.', undone_card_count;
END
$$;
