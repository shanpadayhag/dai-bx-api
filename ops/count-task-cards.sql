WITH links AS (
    SELECT
        tasks.card_id,
        tasks.parent_id IS NOT NULL AS is_subtask,
        tasks.name <> cards.title AS has_other_name,
        tasks.due_date IS NOT NULL AND cards.due_date IS NOT NULL
            AND (tasks.due_date, tasks.due_time) IS DISTINCT FROM (cards.due_date, cards.due_time) AS has_other_due,
        tasks.due_date IS NULL AND cards.due_date IS NOT NULL AS has_only_card_due
    FROM tasks
    JOIN cards ON cards.id = tasks.card_id AND cards.user_id = tasks.user_id
),
linked_cards AS (
    SELECT card_id, count(*) FILTER (WHERE NOT is_subtask) AS top_level_task_count
    FROM links
    GROUP BY card_id
),
counts (position, what, amount) AS (
    SELECT 1, 'groups', count(*) FROM task_groups
    UNION ALL SELECT 2, 'tasks', count(*) FROM tasks
    UNION ALL SELECT 3, 'cards', count(*) FROM cards
    UNION ALL SELECT 4, 'tasks that point at a card', count(*) FROM links
    UNION ALL SELECT 5, 'cards with a task', count(*) FROM linked_cards
    UNION ALL SELECT 6, 'cards with several tasks', count(*) FROM linked_cards WHERE top_level_task_count > 1
    UNION ALL SELECT 7, 'cards with only subtasks', count(*) FROM linked_cards WHERE top_level_task_count = 0
    UNION ALL SELECT 8, 'subtasks that point at a card', count(*) FROM links WHERE is_subtask
    UNION ALL SELECT 9, 'pairs with two names', count(*) FROM links WHERE NOT is_subtask AND has_other_name
    UNION ALL SELECT 10, 'pairs with two due dates', count(*) FROM links WHERE NOT is_subtask AND has_other_due
    UNION ALL SELECT 11, 'pairs where only the card is due', count(*) FROM links WHERE NOT is_subtask AND has_only_card_due
)
SELECT what, amount FROM counts ORDER BY position;
