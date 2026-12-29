use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::boards::entities::list_entry_automation::ListEntryAutomation;
use crate::features::cards::entities::card_crossing::{CardCrossing, CardLockScope, CrossedLists};

#[derive(Default)]
pub struct PostgresCardCrossingSource;

impl PostgresCardCrossingSource {
    pub async fn find_lock_scope(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        card_id: Uuid,
    ) -> Result<Option<CardLockScope>, sqlx::Error> {
        sqlx::query_as!(
            CardLockScope,
            r#"SELECT cards.board_id,
                      EXISTS (
                          SELECT FROM board_lists
                          WHERE board_lists.board_id = cards.board_id
                            AND (board_lists.on_enter IS NOT NULL
                                 OR board_lists.stops_clock_on_leave)
                      ) AS "has_automations!",
                      ARRAY(
                          SELECT DISTINCT tasks.group_id FROM tasks WHERE tasks.card_id = cards.id
                      ) AS "linked_group_ids!"
               FROM cards
               WHERE cards.id = $1 AND cards.user_id = $2"#,
            card_id,
            user_id,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn find_crossed_lists(
        &self,
        executor: impl PgExecutor<'_>,
        card_crossing: CardCrossing<'_>,
    ) -> Result<Option<CrossedLists>, sqlx::Error> {
        let crossed_row = sqlx::query!(
            r#"SELECT cards.user_id,
                      cards.title,
                      coalesce(left_lists.stops_clock_on_leave, false) AS "stops_clock_on_leave!",
                      entered_lists.on_enter AS "on_enter?"
               FROM cards
               LEFT JOIN board_lists AS left_lists ON left_lists.id = $2
               LEFT JOIN board_lists AS entered_lists ON entered_lists.id = $3
               WHERE cards.id = $1"#,
            card_crossing.card_id,
            card_crossing.from_place.list_id,
            card_crossing.to_list_id,
        )
        .fetch_optional(executor)
        .await?;
        Ok(crossed_row.map(|crossed_row| CrossedLists {
            user_id: crossed_row.user_id,
            card_title: crossed_row.title,
            stops_clock_on_leave: crossed_row.stops_clock_on_leave,
            on_enter: crossed_row
                .on_enter
                .as_deref()
                .and_then(ListEntryAutomation::from_stored),
        }))
    }
}
