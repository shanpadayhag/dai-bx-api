use jiff::civil::{Date, Time};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::core::wall_clock::{WallClockWindow, format_wall_clock_time};
use crate::features::boards::entities::board::CardKind;
use crate::features::task_groups::entities::uncheck_cutoffs::UncheckCutoffs;
use crate::features::tasks::entities::group_import::ReferencedCard;
use crate::features::tasks::entities::task::{
    ChangedCardTask, CompletedLinkedTask, NewTask, Task, TaskCard, TaskChanges, TaskDue,
    TaskPlanning, TaskPriority, TrackableTask,
};

pub struct TaskPlanningColumns {
    pub priority: String,
    pub due_date_text: Option<String>,
    pub due_time_text: Option<String>,
    pub plan_window_start_text: Option<String>,
    pub plan_window_end_text: Option<String>,
}

fn decode_text<T: std::str::FromStr>(stored_text: Option<&str>) -> Result<Option<T>, sqlx::Error>
where
    T::Err: std::error::Error + Send + Sync + 'static,
{
    stored_text
        .map(|stored_text| {
            stored_text
                .parse::<T>()
                .map_err(|parse_error| sqlx::Error::Decode(Box::new(parse_error)))
        })
        .transpose()
}

impl TaskPlanningColumns {
    pub fn into_task_planning(self) -> Result<TaskPlanning, sqlx::Error> {
        let priority = TaskPriority::parse(&self.priority).ok_or_else(|| {
            sqlx::Error::Decode(format!("unknown task priority {}", self.priority).into())
        })?;
        let due = decode_text::<Date>(self.due_date_text.as_deref())?
            .map(|date| -> Result<TaskDue, sqlx::Error> {
                Ok(TaskDue {
                    date,
                    time: decode_text::<Time>(self.due_time_text.as_deref())?,
                })
            })
            .transpose()?;
        let plan_window = match (
            decode_text::<Time>(self.plan_window_start_text.as_deref())?,
            decode_text::<Time>(self.plan_window_end_text.as_deref())?,
        ) {
            (Some(start), Some(end)) => WallClockWindow::new(start, end),
            _ => None,
        };
        Ok(TaskPlanning {
            priority,
            due,
            plan_window,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskPlace {
    pub parent_id: Option<Uuid>,
    pub position: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupTaskCount {
    pub open_task_count: i64,
    pub task_count: i64,
}

#[derive(Default)]
pub struct PostgresTaskSource;

impl PostgresTaskSource {
    pub async fn list_for_group(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        uncheck_cutoff_millis: Option<i64>,
    ) -> Result<Vec<Task>, sqlx::Error> {
        let task_rows = sqlx::query!(
            r#"SELECT tasks.id,
                      tasks.parent_id,
                      tasks.position,
                      tasks.name,
                      (tasks.completed_at >= coalesce(to_timestamp($2::bigint / 1000.0), '-infinity')) IS TRUE AS "is_done!",
                      tasks.estimate_minutes,
                      tasks.priority,
                      to_char(tasks.due_date, 'YYYY-MM-DD') AS due_date_text,
                      to_char(tasks.due_time, 'HH24:MI') AS due_time_text,
                      to_char(tasks.plan_window_start, 'HH24:MI') AS plan_window_start_text,
                      to_char(tasks.plan_window_end, 'HH24:MI') AS plan_window_end_text,
                      cards.id AS "card_id?",
                      cards.board_id AS "card_board_id?",
                      boards.name AS "card_board_name?",
                      cards.list_id AS "card_list_id?",
                      board_lists.name AS "card_list_name?",
                      (SELECT count(*)
                       FROM calendar_events
                       WHERE calendar_events.task_id = tasks.id
                          OR calendar_events.card_id = cards.id) AS "tracked_event_count!"
               FROM tasks
               LEFT JOIN cards ON cards.task_id = tasks.id
               LEFT JOIN boards ON boards.id = cards.board_id
               LEFT JOIN board_lists ON board_lists.id = cards.list_id
               WHERE tasks.group_id = $1
               ORDER BY tasks.parent_id NULLS FIRST, tasks.position, tasks.id"#,
            task_group_id,
            uncheck_cutoff_millis,
        )
        .fetch_all(executor)
        .await?;
        task_rows
            .into_iter()
            .map(|task_row| {
                Ok(Task {
                    id: task_row.id,
                    parent_id: task_row.parent_id,
                    position: task_row.position,
                    is_done: task_row.is_done,
                    estimate_minutes: task_row.estimate_minutes,
                    card: match (
                        task_row.card_id,
                        task_row.card_board_id,
                        task_row.card_board_name,
                    ) {
                        (Some(card_id), Some(card_board_id), Some(card_board_name)) => {
                            Some(TaskCard {
                                id: card_id,
                                title: task_row.name.clone(),
                                board_id: card_board_id,
                                board_name: card_board_name,
                                list_id: task_row.card_list_id,
                                list_name: task_row.card_list_name,
                            })
                        }
                        _ => None,
                    },
                    name: task_row.name,
                    tracked_event_count: task_row.tracked_event_count,
                    planning: TaskPlanningColumns {
                        priority: task_row.priority,
                        due_date_text: task_row.due_date_text,
                        due_time_text: task_row.due_time_text,
                        plan_window_start_text: task_row.plan_window_start_text,
                        plan_window_end_text: task_row.plan_window_end_text,
                    }
                    .into_task_planning()?,
                })
            })
            .collect()
    }

    pub async fn list_referenced_cards(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        card_ids: &[Uuid],
    ) -> Result<Vec<ReferencedCard>, sqlx::Error> {
        sqlx::query_as!(
            ReferencedCard,
            r#"SELECT id AS "id!",
                      board_id AS "board_id!",
                      title AS "title!",
                      kind AS "kind!: CardKind"
               FROM card_items
               WHERE user_id = $1 AND id = ANY($2)"#,
            user_id,
            card_ids,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn find_group_id(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        task_id: Uuid,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT group_id FROM tasks WHERE id = $1 AND user_id = $2",
            task_id,
            user_id,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn find_trackable(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        task_id: Uuid,
        uncheck_cutoffs: &UncheckCutoffs,
    ) -> Result<Option<TrackableTask>, sqlx::Error> {
        sqlx::query_as!(
            TrackableTask,
            r#"SELECT tasks.name AS "name!",
                      ARRAY(
                          SELECT card_tasks.card_id
                          FROM card_tasks
                          WHERE card_tasks.task_id = tasks.id
                          ORDER BY card_tasks.board_id, card_tasks.card_id
                      ) AS "card_ids!",
                      tasks.parent_id IS NULL AS "is_top_level!",
                      (tasks.completed_at >= coalesce(to_timestamp(uncheck_cutoffs.cutoff_millis / 1000.0), '-infinity')) IS TRUE AS "is_done!"
               FROM tasks
               LEFT JOIN unnest($3::uuid[], $4::bigint[])
                    AS uncheck_cutoffs(group_id, cutoff_millis)
                    ON uncheck_cutoffs.group_id = tasks.group_id
               WHERE tasks.id = $1 AND tasks.user_id = $2"#,
            task_id,
            user_id,
            &uncheck_cutoffs.group_ids,
            &uncheck_cutoffs.cutoff_millis,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn is_on_a_board(
        &self,
        executor: impl PgExecutor<'_>,
        task_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM cards WHERE task_id = $1) AS "is_on_a_board!""#,
            task_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn find_depth(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_id: Uuid,
    ) -> Result<Option<i32>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"WITH RECURSIVE task_ancestry AS (
                   SELECT id, parent_id, 1 AS depth
                   FROM tasks
                   WHERE id = $1 AND group_id = $2
                   UNION ALL
                   SELECT tasks.id, tasks.parent_id, task_ancestry.depth + 1
                   FROM tasks
                   JOIN task_ancestry ON tasks.id = task_ancestry.parent_id
               )
               SELECT max(depth) AS "depth" FROM task_ancestry"#,
            task_id,
            task_group_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn next_position(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        parent_task_id: Option<Uuid>,
    ) -> Result<i32, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT coalesce(max(position) + 1, 0) AS "next_position!"
               FROM tasks
               WHERE group_id = $1 AND parent_id IS NOT DISTINCT FROM $2"#,
            task_group_id,
            parent_task_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn insert(
        &self,
        executor: impl PgExecutor<'_>,
        new_task: &NewTask,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "INSERT INTO tasks (id, user_id, group_id, parent_id, position, name)
             VALUES ($1, $2, $3, $4, $5, $6)",
            new_task.id,
            new_task.user_id,
            new_task.group_id,
            new_task.parent_id,
            new_task.position,
            new_task.name,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn complete_task_and_descendants(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_id: Uuid,
        uncheck_cutoff_millis: Option<i64>,
    ) -> Result<Vec<CompletedLinkedTask>, sqlx::Error> {
        sqlx::query_as!(
            CompletedLinkedTask,
            r#"WITH RECURSIVE task_subtree AS (
                 SELECT id
                 FROM tasks
                 WHERE id = $1 AND group_id = $2
                 UNION ALL
                 SELECT tasks.id
                 FROM tasks
                 JOIN task_subtree ON tasks.parent_id = task_subtree.id
             ),
             completed_tasks AS (
                 UPDATE tasks
                 SET completed_at = now(), updated_at = now()
                 WHERE id IN (SELECT id FROM task_subtree)
                   AND (completed_at >= coalesce(to_timestamp($3::bigint / 1000.0), '-infinity'))
                       IS NOT TRUE
                 RETURNING id, name
             )
             SELECT card_tasks.card_id AS "card_id!", completed_tasks.name
             FROM completed_tasks
             JOIN card_tasks ON card_tasks.task_id = completed_tasks.id
             ORDER BY card_tasks.board_id, card_tasks.card_id"#,
            task_id,
            task_group_id,
            uncheck_cutoff_millis,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn complete_card_tasks(
        &self,
        executor: impl PgExecutor<'_>,
        card_id: Uuid,
        locked_group_ids: &[Uuid],
        uncheck_cutoffs: &UncheckCutoffs,
    ) -> Result<Vec<ChangedCardTask>, sqlx::Error> {
        sqlx::query_as!(
            ChangedCardTask,
            r#"WITH RECURSIVE open_tasks AS (
                 SELECT tasks.id, tasks.parent_id
                 FROM tasks
                 LEFT JOIN unnest($3::uuid[], $4::bigint[])
                      AS uncheck_cutoffs(group_id, cutoff_millis)
                      ON uncheck_cutoffs.group_id = tasks.group_id
                 WHERE tasks.group_id = ANY($2)
                   AND (tasks.completed_at
                        >= coalesce(to_timestamp(uncheck_cutoffs.cutoff_millis / 1000.0),
                                    '-infinity')) IS NOT TRUE
             ),
             completing_tasks AS (
                 SELECT open_tasks.id
                 FROM open_tasks
                 JOIN card_tasks ON card_tasks.task_id = open_tasks.id
                 WHERE card_tasks.card_id = $1
                 UNION
                 SELECT open_tasks.id
                 FROM open_tasks
                 JOIN completing_tasks ON open_tasks.parent_id = completing_tasks.id
             )
             UPDATE tasks
             SET completed_at = now(), updated_at = now()
             WHERE id IN (SELECT id FROM completing_tasks)
             RETURNING id,
                       id IN (
                           SELECT card_tasks.task_id FROM card_tasks WHERE card_tasks.card_id = $1
                       ) AS "is_linked!",
                       (parent_id IS NOT NULL) AS "is_subtask!""#,
            card_id,
            locked_group_ids,
            &uncheck_cutoffs.group_ids,
            &uncheck_cutoffs.cutoff_millis,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn reopen_card_tasks(
        &self,
        executor: impl PgExecutor<'_>,
        card_id: Uuid,
        task_ids: &[Uuid],
        locked_group_ids: &[Uuid],
        uncheck_cutoffs: &UncheckCutoffs,
    ) -> Result<Vec<ChangedCardTask>, sqlx::Error> {
        sqlx::query_as!(
            ChangedCardTask,
            r#"WITH RECURSIVE done_tasks AS (
                 SELECT tasks.id, tasks.parent_id
                 FROM tasks
                 LEFT JOIN unnest($4::uuid[], $5::bigint[])
                      AS uncheck_cutoffs(group_id, cutoff_millis)
                      ON uncheck_cutoffs.group_id = tasks.group_id
                 WHERE tasks.group_id = ANY($3)
                   AND tasks.completed_at
                       >= coalesce(to_timestamp(uncheck_cutoffs.cutoff_millis / 1000.0),
                                   '-infinity')
             ),
             kept_tasks AS (
                 SELECT id FROM done_tasks WHERE id <> ALL($2)
                 UNION
                 SELECT done_tasks.id
                 FROM done_tasks
                 JOIN kept_tasks ON done_tasks.parent_id = kept_tasks.id
             )
             UPDATE tasks
             SET completed_at = NULL, updated_at = now()
             WHERE id = ANY($2)
               AND group_id = ANY($3)
               AND completed_at IS NOT NULL
               AND id NOT IN (SELECT id FROM kept_tasks)
             RETURNING id,
                       id IN (
                           SELECT card_tasks.task_id FROM card_tasks WHERE card_tasks.card_id = $1
                       ) AS "is_linked!",
                       (parent_id IS NOT NULL) AS "is_subtask!""#,
            card_id,
            task_ids,
            locked_group_ids,
            &uncheck_cutoffs.group_ids,
            &uncheck_cutoffs.cutoff_millis,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn insert_many(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        task_group_id: Uuid,
        new_tasks: &[NewTask],
    ) -> Result<(), sqlx::Error> {
        let task_ids: Vec<Uuid> = new_tasks.iter().map(|new_task| new_task.id).collect();
        let parent_task_ids: Vec<Option<Uuid>> = new_tasks
            .iter()
            .map(|new_task| new_task.parent_id)
            .collect();
        let positions: Vec<i32> = new_tasks.iter().map(|new_task| new_task.position).collect();
        let task_names: Vec<&str> = new_tasks
            .iter()
            .map(|new_task| new_task.name.as_str())
            .collect();
        sqlx::query!(
            r#"INSERT INTO tasks (id, user_id, group_id, parent_id, position, name)
               SELECT new_task.id, $1, $2, new_task.parent_id, new_task.position, new_task.name
               FROM UNNEST($3::uuid[], $4::uuid[], $5::integer[], $6::text[])
                    WITH ORDINALITY AS new_task (id, parent_id, position, name, insert_order)
               ORDER BY new_task.insert_order"#,
            user_id,
            task_group_id,
            &task_ids,
            &parent_task_ids as &[Option<Uuid>],
            &positions,
            &task_names as &[&str],
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn reopen_task_and_ancestors(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_id: Uuid,
        uncheck_cutoff_millis: Option<i64>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "WITH RECURSIVE task_ancestry AS (
                 SELECT id, parent_id
                 FROM tasks
                 WHERE id = $1 AND group_id = $2
                 UNION ALL
                 SELECT tasks.id, tasks.parent_id
                 FROM tasks
                 JOIN task_ancestry ON tasks.id = task_ancestry.parent_id
             )
             UPDATE tasks
             SET completed_at = NULL, updated_at = now()
             WHERE id IN (SELECT id FROM task_ancestry)
               AND (completed_at >= coalesce(to_timestamp($3::bigint / 1000.0), '-infinity'))
                   IS TRUE",
            task_id,
            task_group_id,
            uncheck_cutoff_millis,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn update(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_id: Uuid,
        task_changes: &TaskChanges,
    ) -> Result<bool, sqlx::Error> {
        let changed_due = task_changes.due_change.flatten();
        let changed_plan_window = task_changes.plan_window_change.flatten();
        let update_outcome = sqlx::query!(
            "UPDATE tasks
             SET name = coalesce($3, name),
                 estimate_minutes = CASE WHEN $4 THEN $5 ELSE estimate_minutes END,
                 priority = coalesce($6, priority),
                 due_date = CASE WHEN $7 THEN $8::text::date ELSE due_date END,
                 due_time = CASE WHEN $7 THEN $9::text::time ELSE due_time END,
                 plan_window_start = CASE WHEN $10 THEN $11::text::time ELSE plan_window_start END,
                 plan_window_end = CASE WHEN $10 THEN $12::text::time ELSE plan_window_end END,
                 updated_at = now()
             WHERE id = $1 AND group_id = $2",
            task_id,
            task_group_id,
            task_changes.name.as_deref(),
            task_changes.estimate_change.is_some(),
            task_changes.estimate_change.flatten(),
            task_changes.priority.map(TaskPriority::as_str),
            task_changes.due_change.is_some(),
            changed_due.map(|due| due.date.to_string()),
            changed_due
                .and_then(|due| due.time)
                .map(format_wall_clock_time),
            task_changes.plan_window_change.is_some(),
            changed_plan_window.map(|plan_window| format_wall_clock_time(plan_window.start)),
            changed_plan_window.map(|plan_window| format_wall_clock_time(plan_window.end)),
        )
        .execute(executor)
        .await?;
        Ok(update_outcome.rows_affected() == 1)
    }

    pub async fn delete(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_id: Uuid,
    ) -> Result<Option<TaskPlace>, sqlx::Error> {
        sqlx::query_as!(
            TaskPlace,
            "DELETE FROM tasks WHERE id = $1 AND group_id = $2 RETURNING parent_id, position",
            task_id,
            task_group_id,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn close_position_gap(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_place: TaskPlace,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE tasks
             SET position = position - 1
             WHERE group_id = $1 AND parent_id IS NOT DISTINCT FROM $2 AND position > $3",
            task_group_id,
            task_place.parent_id,
            task_place.position,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn find_place(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_id: Uuid,
    ) -> Result<Option<TaskPlace>, sqlx::Error> {
        sqlx::query_as!(
            TaskPlace,
            "SELECT parent_id, position FROM tasks WHERE id = $1 AND group_id = $2",
            task_id,
            task_group_id,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn subtree_contains(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        subtree_root_id: Uuid,
        candidate_task_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"WITH RECURSIVE task_subtree AS (
                   SELECT id FROM tasks WHERE id = $1 AND group_id = $2
                   UNION ALL
                   SELECT tasks.id
                   FROM tasks
                   JOIN task_subtree ON tasks.parent_id = task_subtree.id
               )
               SELECT EXISTS (SELECT 1 FROM task_subtree WHERE id = $3) AS "is_contained!""#,
            subtree_root_id,
            task_group_id,
            candidate_task_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn subtree_height(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        subtree_root_id: Uuid,
    ) -> Result<i32, sqlx::Error> {
        sqlx::query_scalar!(
            r#"WITH RECURSIVE task_subtree AS (
                   SELECT id, 1 AS level FROM tasks WHERE id = $1 AND group_id = $2
                   UNION ALL
                   SELECT tasks.id, task_subtree.level + 1
                   FROM tasks
                   JOIN task_subtree ON tasks.parent_id = task_subtree.id
               )
               SELECT coalesce(max(level), 0) AS "height!" FROM task_subtree"#,
            subtree_root_id,
            task_group_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn subtree_has_open_task(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        subtree_root_id: Uuid,
        uncheck_cutoff_millis: Option<i64>,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"WITH RECURSIVE task_subtree AS (
                   SELECT id, completed_at FROM tasks WHERE id = $1 AND group_id = $2
                   UNION ALL
                   SELECT tasks.id, tasks.completed_at
                   FROM tasks
                   JOIN task_subtree ON tasks.parent_id = task_subtree.id
               )
               SELECT EXISTS (
                   SELECT 1
                   FROM task_subtree
                   WHERE (completed_at >= coalesce(to_timestamp($3::bigint / 1000.0), '-infinity'))
                         IS NOT TRUE
               ) AS "has_open_task!""#,
            subtree_root_id,
            task_group_id,
            uncheck_cutoff_millis,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn count_siblings_except(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        parent_task_id: Option<Uuid>,
        excluded_task_id: Uuid,
    ) -> Result<i32, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT count(*)::integer AS "sibling_count!"
               FROM tasks
               WHERE group_id = $1 AND parent_id IS NOT DISTINCT FROM $2 AND id <> $3"#,
            task_group_id,
            parent_task_id,
            excluded_task_id,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn open_position_gap(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        task_place: TaskPlace,
        excluded_task_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE tasks
             SET position = position + 1
             WHERE group_id = $1 AND parent_id IS NOT DISTINCT FROM $2
               AND position >= $3 AND id <> $4",
            task_group_id,
            task_place.parent_id,
            task_place.position,
            excluded_task_id,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn place(
        &self,
        executor: impl PgExecutor<'_>,
        source_group_id: Uuid,
        task_id: Uuid,
        destination_group_id: Uuid,
        task_place: TaskPlace,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE tasks
             SET group_id = $3, parent_id = $4, position = $5,
                 priority = CASE WHEN $4::uuid IS NULL THEN priority ELSE 'normal' END,
                 due_date = CASE WHEN $4::uuid IS NULL THEN due_date END,
                 due_time = CASE WHEN $4::uuid IS NULL THEN due_time END,
                 plan_window_start = CASE WHEN $4::uuid IS NULL THEN plan_window_start END,
                 plan_window_end = CASE WHEN $4::uuid IS NULL THEN plan_window_end END,
                 updated_at = now()
             WHERE id = $1 AND group_id = $2",
            task_id,
            source_group_id,
            destination_group_id,
            task_place.parent_id,
            task_place.position,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn count_for_group(
        &self,
        executor: impl PgExecutor<'_>,
        task_group_id: Uuid,
        uncheck_cutoff_millis: Option<i64>,
    ) -> Result<GroupTaskCount, sqlx::Error> {
        sqlx::query_as!(
            GroupTaskCount,
            r#"SELECT count(*) FILTER (
                          WHERE (completed_at >= coalesce(to_timestamp($2::bigint / 1000.0), '-infinity'))
                                IS NOT TRUE
                      ) AS "open_task_count!",
                      count(*) AS "task_count!"
               FROM tasks
               WHERE group_id = $1"#,
            task_group_id,
            uncheck_cutoff_millis,
        )
        .fetch_one(executor)
        .await
    }
}

#[cfg(test)]
pub mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::features::task_groups::entities::task_group::TaskGroupDetails;

    use crate::features::task_groups::actions::create_task_group::CreateTaskGroup;
    use crate::features::users::actions::create_user::CreateUser;
    use crate::features::users::entities::user::NewUser;

    pub async fn seed_user_id(db_pool: &PgPool, email: &str) -> Uuid {
        CreateUser::new()
            .execute(
                db_pool,
                &NewUser {
                    name: String::from("Shan Padayhag"),
                    email: email.to_owned(),
                },
            )
            .await
            .expect("creating should run")
            .expect("the email should be free")
            .id
    }

    pub async fn seed_task_group(db_pool: &PgPool, user_id: Uuid) -> TaskGroupDetails {
        CreateTaskGroup::new()
            .execute(db_pool, user_id, "Today")
            .await
            .expect("the group should be created")
    }

    pub async fn seed_task(
        db_pool: &PgPool,
        user_id: Uuid,
        task_group_id: Uuid,
        parent_task_id: Option<Uuid>,
    ) -> Uuid {
        let task_source = PostgresTaskSource;
        let next_position = task_source
            .next_position(db_pool, task_group_id, parent_task_id)
            .await
            .expect("the next position should be found");
        let new_task = NewTask {
            id: Uuid::now_v7(),
            user_id,
            group_id: task_group_id,
            parent_id: parent_task_id,
            position: next_position,
            name: String::from("A task"),
        };
        task_source
            .insert(db_pool, &new_task)
            .await
            .expect("the task should be inserted");
        new_task.id
    }

    #[sqlx::test]
    async fn reads_whether_the_owner_s_task_is_top_level_and_done(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let other_person_id = seed_user_id(&db_pool, "other@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let top_level_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let subtask_id =
            seed_task(&db_pool, owner_id, task_group.id, Some(top_level_task_id)).await;
        let done_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        PostgresTaskSource
            .complete_task_and_descendants(&db_pool, task_group.id, done_task_id, None)
            .await
            .expect("completing should run");

        let mut trackable_tasks = Vec::new();
        for task_id in [top_level_task_id, subtask_id, done_task_id] {
            trackable_tasks.push(
                PostgresTaskSource
                    .find_trackable(&db_pool, owner_id, task_id, &UncheckCutoffs::default())
                    .await
                    .expect("the read should run")
                    .expect("the task should be found"),
            );
        }
        let foreign_read = PostgresTaskSource
            .find_trackable(
                &db_pool,
                other_person_id,
                top_level_task_id,
                &UncheckCutoffs::default(),
            )
            .await
            .expect("the read should run");

        let start_answers: Vec<(bool, bool, bool)> = trackable_tasks
            .iter()
            .map(|trackable_task| {
                (
                    trackable_task.is_top_level,
                    trackable_task.is_done,
                    trackable_task.can_start(),
                )
            })
            .collect();
        assert_eq!(
            start_answers,
            vec![
                (true, false, true),
                (false, false, false),
                (true, true, false)
            ]
        );
        assert_eq!(trackable_tasks[0].name, "A task");
        assert_eq!(foreign_read, None);
    }

    #[sqlx::test]
    async fn appends_siblings_in_order_per_parent(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let first_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        seed_task(&db_pool, owner_id, task_group.id, None).await;
        seed_task(&db_pool, owner_id, task_group.id, Some(first_task_id)).await;

        let listed_places: Vec<(Option<Uuid>, i32)> = PostgresTaskSource
            .list_for_group(&db_pool, task_group.id, None)
            .await
            .expect("listing should run")
            .into_iter()
            .map(|task| (task.parent_id, task.position))
            .collect();

        assert_eq!(
            listed_places,
            vec![(None, 0), (None, 1), (Some(first_task_id), 0)]
        );
    }

    #[sqlx::test]
    async fn measures_depth_only_inside_the_group(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let other_group = seed_task_group(&db_pool, owner_id).await;
        let top_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let middle_task_id = seed_task(&db_pool, owner_id, task_group.id, Some(top_task_id)).await;
        let bottom_task_id =
            seed_task(&db_pool, owner_id, task_group.id, Some(middle_task_id)).await;
        let task_source = PostgresTaskSource;

        let bottom_depth = task_source
            .find_depth(&db_pool, task_group.id, bottom_task_id)
            .await
            .expect("depth should run");
        let wrong_group_depth = task_source
            .find_depth(&db_pool, other_group.id, bottom_task_id)
            .await
            .expect("depth should run");

        assert_eq!(bottom_depth, Some(3));
        assert_eq!(wrong_group_depth, None);
    }

    #[sqlx::test]
    async fn reopens_a_task_and_its_done_ancestors_only(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let top_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let middle_task_id = seed_task(&db_pool, owner_id, task_group.id, Some(top_task_id)).await;
        seed_task(&db_pool, owner_id, task_group.id, Some(middle_task_id)).await;
        let neighbour_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        for done_task_id in [top_task_id, neighbour_task_id] {
            PostgresTaskSource
                .complete_task_and_descendants(&db_pool, task_group.id, done_task_id, None)
                .await
                .expect("completing should run");
        }

        PostgresTaskSource
            .reopen_task_and_ancestors(&db_pool, task_group.id, middle_task_id, None)
            .await
            .expect("reopening should run");

        let open_task_ids: Vec<Uuid> = PostgresTaskSource
            .list_for_group(&db_pool, task_group.id, None)
            .await
            .expect("listing should run")
            .into_iter()
            .filter(|task| !task.is_done)
            .map(|task| task.id)
            .collect();
        assert_eq!(open_task_ids, vec![top_task_id, middle_task_id]);
    }

    #[sqlx::test]
    async fn completes_a_task_and_its_open_descendants_only(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let top_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let middle_task_id = seed_task(&db_pool, owner_id, task_group.id, Some(top_task_id)).await;
        let bottom_task_id =
            seed_task(&db_pool, owner_id, task_group.id, Some(middle_task_id)).await;
        let neighbour_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;

        PostgresTaskSource
            .complete_task_and_descendants(&db_pool, task_group.id, middle_task_id, None)
            .await
            .expect("completing should run");

        let done_task_ids: Vec<Uuid> = PostgresTaskSource
            .list_for_group(&db_pool, task_group.id, None)
            .await
            .expect("listing should run")
            .into_iter()
            .filter(|task| task.is_done)
            .map(|task| task.id)
            .collect();
        assert_eq!(done_task_ids, vec![middle_task_id, bottom_task_id]);
        assert!(!done_task_ids.contains(&top_task_id));
        assert!(!done_task_ids.contains(&neighbour_task_id));
    }

    #[sqlx::test]
    async fn deletes_and_closes_the_gap_among_siblings(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        seed_task(&db_pool, owner_id, task_group.id, None).await;
        let doomed_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        seed_task(&db_pool, owner_id, task_group.id, None).await;
        let task_source = PostgresTaskSource;

        let task_place = task_source
            .delete(&db_pool, task_group.id, doomed_task_id)
            .await
            .expect("delete should run")
            .expect("the task should exist");
        task_source
            .close_position_gap(&db_pool, task_group.id, task_place)
            .await
            .expect("closing the gap should run");

        let remaining_positions: Vec<i32> = task_source
            .list_for_group(&db_pool, task_group.id, None)
            .await
            .expect("listing should run")
            .into_iter()
            .map(|task| task.position)
            .collect();
        assert_eq!(remaining_positions, vec![0, 1]);
    }

    #[sqlx::test]
    async fn updates_only_inside_the_given_group(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let other_group = seed_task_group(&db_pool, owner_id).await;
        let task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let rename = TaskChanges {
            name: Some(String::from("Renamed")),
            estimate_change: Some(Some(30)),
            ..TaskChanges::default()
        };
        let task_source = PostgresTaskSource;

        let wrong_group_update = task_source
            .update(&db_pool, other_group.id, task_id, &rename)
            .await
            .expect("update should run");
        let right_group_update = task_source
            .update(&db_pool, task_group.id, task_id, &rename)
            .await
            .expect("update should run");

        assert!(!wrong_group_update);
        assert!(right_group_update);
    }

    #[sqlx::test]
    async fn finds_subtree_membership_height_and_open_tasks(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let top_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let middle_task_id = seed_task(&db_pool, owner_id, task_group.id, Some(top_task_id)).await;
        let bottom_task_id =
            seed_task(&db_pool, owner_id, task_group.id, Some(middle_task_id)).await;
        let neighbour_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let task_source = PostgresTaskSource;
        task_source
            .complete_task_and_descendants(&db_pool, task_group.id, middle_task_id, None)
            .await
            .expect("completing should run");

        assert!(
            task_source
                .subtree_contains(&db_pool, task_group.id, top_task_id, bottom_task_id)
                .await
                .expect("the check should run")
        );
        assert!(
            !task_source
                .subtree_contains(&db_pool, task_group.id, middle_task_id, neighbour_task_id)
                .await
                .expect("the check should run")
        );
        assert_eq!(
            task_source
                .subtree_height(&db_pool, task_group.id, top_task_id)
                .await
                .expect("the height should run"),
            3
        );
        assert!(
            task_source
                .subtree_has_open_task(&db_pool, task_group.id, top_task_id, None)
                .await
                .expect("the check should run")
        );
        assert!(
            !task_source
                .subtree_has_open_task(&db_pool, task_group.id, middle_task_id, None)
                .await
                .expect("the check should run")
        );
    }

    #[sqlx::test]
    async fn opens_a_gap_and_places_a_task_into_it(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let task_group = seed_task_group(&db_pool, owner_id).await;
        let first_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let second_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let moving_task_id = seed_task(&db_pool, owner_id, task_group.id, None).await;
        let task_source = PostgresTaskSource;
        let target_place = TaskPlace {
            parent_id: None,
            position: 1,
        };

        task_source
            .open_position_gap(&db_pool, task_group.id, target_place, moving_task_id)
            .await
            .expect("opening the gap should run");
        task_source
            .place(
                &db_pool,
                task_group.id,
                moving_task_id,
                task_group.id,
                target_place,
            )
            .await
            .expect("placing should run");

        let ordered_task_ids: Vec<Uuid> = {
            let mut listed_tasks = task_source
                .list_for_group(&db_pool, task_group.id, None)
                .await
                .expect("listing should run");
            listed_tasks.sort_by_key(|task| task.position);
            listed_tasks.into_iter().map(|task| task.id).collect()
        };
        assert_eq!(
            ordered_task_ids,
            vec![first_task_id, moving_task_id, second_task_id]
        );
        assert_eq!(
            task_source
                .count_siblings_except(&db_pool, task_group.id, None, moving_task_id)
                .await
                .expect("counting should run"),
            2
        );
        assert_eq!(
            task_source
                .count_for_group(&db_pool, task_group.id, None)
                .await
                .expect("counting should run"),
            GroupTaskCount {
                open_task_count: 3,
                task_count: 3,
            }
        );
    }
}
