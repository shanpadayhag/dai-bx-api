ALTER TABLE cards
    ADD COLUMN task_id uuid UNIQUE,
    ADD COLUMN group_id uuid UNIQUE,
    ALTER COLUMN title DROP NOT NULL,
    ADD FOREIGN KEY (task_id, user_id) REFERENCES tasks (id, user_id) ON DELETE CASCADE,
    ADD FOREIGN KEY (group_id, user_id) REFERENCES task_groups (id, user_id) ON DELETE CASCADE,
    ADD CONSTRAINT cards_one_item_check CHECK (num_nonnulls(task_id, group_id) <= 1),
    ADD CONSTRAINT cards_title_place_check CHECK ((title IS NULL) = (num_nonnulls(task_id, group_id) = 1)),
    ADD CONSTRAINT cards_due_place_check CHECK (task_id IS NULL OR num_nonnulls(due_date, due_time) = 0);

ALTER TABLE cards DROP COLUMN search_vector;
ALTER TABLE cards
    ADD COLUMN search_vector tsvector GENERATED ALWAYS AS (
        setweight(to_tsvector('simple'::regconfig, coalesce(title, '')), 'A')
        || setweight(to_tsvector('simple'::regconfig, notes), 'B')
    ) STORED;
CREATE INDEX cards_search_vector_index ON cards USING gin (search_vector);

ALTER TABLE task_groups
    DROP CONSTRAINT task_groups_name_check,
    ADD CONSTRAINT task_groups_name_check CHECK (char_length(name) BETWEEN 1 AND 500 AND name = btrim(name));

ALTER TABLE activity_entries
    DROP CONSTRAINT activity_entries_context_name_check,
    ADD CONSTRAINT activity_entries_context_name_check CHECK (char_length(context_name) BETWEEN 1 AND 500);

CREATE VIEW card_items WITH (security_invoker = true) AS
SELECT
    cards.id,
    cards.user_id,
    cards.board_id,
    cards.list_id,
    CASE
        WHEN cards.task_id IS NOT NULL THEN 'task'
        WHEN cards.group_id IS NOT NULL THEN 'group'
        ELSE 'card'
    END AS kind,
    cards.task_id,
    coalesce(card_task.name, card_group.name, cards.title) AS title,
    coalesce(card_task.due_date, cards.due_date) AS due_date,
    coalesce(card_task.due_time, cards.due_time) AS due_time,
    card_group.id AS group_id,
    card_group.name AS group_name,
    card_task.completed_at
FROM cards
LEFT JOIN tasks AS card_task ON card_task.id = cards.task_id
LEFT JOIN task_groups AS card_group ON card_group.id = coalesce(cards.group_id, card_task.group_id);

CREATE VIEW card_tasks WITH (security_invoker = true) AS
SELECT cards.id AS card_id, cards.user_id, cards.board_id, tasks.id AS task_id, tasks.group_id
FROM cards
JOIN tasks ON tasks.id = cards.task_id
UNION ALL
SELECT cards.id, cards.user_id, cards.board_id, tasks.id, tasks.group_id
FROM cards
JOIN tasks ON tasks.group_id = cards.group_id AND tasks.parent_id IS NULL;

DO $$
DECLARE
    card_view_name text;
    data_api_role_name text;
BEGIN
    FOREACH card_view_name IN ARRAY ARRAY['card_items', 'card_tasks'] LOOP
        FOREACH data_api_role_name IN ARRAY ARRAY['anon', 'authenticated', 'service_role'] LOOP
            IF EXISTS (SELECT FROM pg_roles WHERE rolname = data_api_role_name) THEN
                EXECUTE format('REVOKE ALL ON TABLE %I FROM %I', card_view_name, data_api_role_name);
            END IF;
        END LOOP;
        EXECUTE format('REVOKE ALL ON TABLE %I FROM daibx_app', card_view_name);
        EXECUTE format('GRANT SELECT ON TABLE %I TO daibx_app', card_view_name);
    END LOOP;
END
$$;
