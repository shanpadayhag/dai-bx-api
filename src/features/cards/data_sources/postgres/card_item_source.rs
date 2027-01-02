use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::boards::entities::board::BoardSummary;
use crate::features::cards::entities::card_item::{
    BoardItem, CardLink, CardSubject, CardTakeover, ItemCard, NewItemCard,
};

#[derive(Default)]
pub struct PostgresCardItemSource;

impl PostgresCardItemSource {
    pub async fn find_link(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        card_id: Uuid,
    ) -> Result<Option<CardLink>, sqlx::Error> {
        let link_row = sqlx::query!(
            r#"SELECT board_id AS "board_id!", task_id, group_id
               FROM card_items
               WHERE id = $1 AND user_id = $2"#,
            card_id,
            user_id,
        )
        .fetch_optional(executor)
        .await?;
        Ok(link_row.map(|link_row| CardLink {
            board_id: link_row.board_id,
            subject: match (link_row.task_id, link_row.group_id) {
                (Some(task_id), Some(task_group_id)) => CardSubject::Task {
                    task_id,
                    task_group_id,
                },
                (None, Some(task_group_id)) => CardSubject::Group { task_group_id },
                (_, None) => CardSubject::Alone,
            },
        }))
    }

    pub async fn lock_boards(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        board_ids: &[Uuid],
    ) -> Result<Vec<BoardSummary>, sqlx::Error> {
        sqlx::query_as!(
            BoardSummary,
            "SELECT id, name
             FROM boards
             WHERE user_id = $1 AND id = ANY($2)
             ORDER BY id
             FOR UPDATE",
            user_id,
            board_ids,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn list_item_cards(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        board_item: BoardItem,
    ) -> Result<Vec<ItemCard>, sqlx::Error> {
        let (task_id, task_group_id) = match board_item {
            BoardItem::Task(task_id) => (Some(task_id), None),
            BoardItem::Group(task_group_id) => (None, Some(task_group_id)),
        };
        sqlx::query_as!(
            ItemCard,
            r#"SELECT id AS "card_id!", board_id AS "board_id!"
               FROM card_items
               WHERE user_id = $1 AND (task_id = $2 OR group_id = $3)
               ORDER BY board_id, id"#,
            user_id,
            task_id,
            task_group_id,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn is_top_level_task(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        task_id: Uuid,
    ) -> Result<Option<bool>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT parent_id IS NULL AS "is_top_level!"
               FROM tasks
               WHERE id = $1 AND user_id = $2"#,
            task_id,
            user_id,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn is_on_a_board(
        &self,
        executor: impl PgExecutor<'_>,
        board_item: BoardItem,
    ) -> Result<bool, sqlx::Error> {
        let (task_id, task_group_id) = match board_item {
            BoardItem::Task(task_id) => (Some(task_id), None),
            BoardItem::Group(task_group_id) => (None, Some(task_group_id)),
        };
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT FROM cards WHERE task_id = $1 OR group_id = $2
               ) AS "is_on_a_board!""#,
            task_id,
            task_group_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn group_has_tasks(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT FROM tasks WHERE group_id = $1
               ) AS "group_has_tasks!""#,
            task_group_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn open_top_place(
        &self,
        executor: impl PgExecutor<'_>,
        list_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE cards SET position = position + 1 WHERE list_id = $1",
            list_id,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn insert_on_top(
        &self,
        executor: impl PgExecutor<'_>,
        new_item_card: NewItemCard,
        card_notes: &str,
    ) -> Result<(), sqlx::Error> {
        let (task_id, task_group_id) = match new_item_card.board_item {
            BoardItem::Task(task_id) => (Some(task_id), None),
            BoardItem::Group(task_group_id) => (None, Some(task_group_id)),
        };
        sqlx::query!(
            "INSERT INTO cards (id, user_id, board_id, list_id, position, notes, task_id, group_id)
             VALUES ($1, $2, $3, $4, 0, $5, $6, $7)",
            new_item_card.id,
            new_item_card.user_id,
            new_item_card.board_id,
            new_item_card.list_id,
            card_notes,
            task_id,
            task_group_id,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn take_over_lone_cards(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        card_takeovers: &[CardTakeover],
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        let (card_ids, task_ids): (Vec<Uuid>, Vec<Uuid>) = card_takeovers
            .iter()
            .map(|card_takeover| (card_takeover.card_id, card_takeover.task_id))
            .unzip();
        sqlx::query_scalar!(
            "WITH wanted_links AS (
                 SELECT DISTINCT ON (card_id) card_id, task_id
                 FROM unnest($2::uuid[], $3::uuid[])
                      WITH ORDINALITY AS wanted_links(card_id, task_id, link_order)
                 ORDER BY card_id, link_order
             ),
             lone_cards AS (
                 SELECT cards.id,
                        wanted_links.task_id,
                        cards.due_date,
                        cards.due_time,
                        concat_ws(
                            E'\\n',
                            CASE WHEN cards.title <> tasks.name THEN 'Was called: ' || cards.title END,
                            CASE WHEN tasks.due_date IS NOT NULL
                                      AND cards.due_date IS NOT NULL
                                      AND (cards.due_date, cards.due_time)
                                          IS DISTINCT FROM (tasks.due_date, tasks.due_time)
                                 THEN concat_ws(
                                     ' ',
                                     'Was due:',
                                     to_char(cards.due_date, 'YYYY-MM-DD'),
                                     to_char(cards.due_time, 'HH24:MI')
                                 )
                            END,
                            nullif(cards.notes, '')
                        ) AS notes
                 FROM wanted_links
                 JOIN cards ON cards.id = wanted_links.card_id AND cards.user_id = $1
                 JOIN tasks ON tasks.id = wanted_links.task_id AND tasks.user_id = $1
                 WHERE cards.title IS NOT NULL AND tasks.parent_id IS NULL
             ),
             dated_tasks AS (
                 UPDATE tasks
                 SET due_date = lone_cards.due_date, due_time = lone_cards.due_time, updated_at = now()
                 FROM lone_cards
                 WHERE tasks.id = lone_cards.task_id
                   AND tasks.due_date IS NULL
                   AND lone_cards.due_date IS NOT NULL
             )
             UPDATE cards
             SET task_id = lone_cards.task_id,
                 title = NULL,
                 due_date = NULL,
                 due_time = NULL,
                 notes = CASE
                     WHEN char_length(lone_cards.notes) <= 20000 THEN lone_cards.notes
                     ELSE cards.notes
                 END,
                 updated_at = now()
             FROM lone_cards
             WHERE cards.id = lone_cards.id
             RETURNING cards.id",
            user_id,
            &card_ids,
            &task_ids,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn become_group(
        &self,
        executor: impl PgExecutor<'_>,
        card_id: Uuid,
        task_group_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE cards SET group_id = $2, title = NULL, updated_at = now() WHERE id = $1",
            card_id,
            task_group_id,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn leave_group(
        &self,
        executor: impl PgExecutor<'_>,
        card_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE cards
             SET title = task_groups.name, group_id = NULL, updated_at = now()
             FROM task_groups
             WHERE cards.id = $1 AND task_groups.id = cards.group_id",
            card_id,
        )
        .execute(executor)
        .await?;
        Ok(())
    }
}
