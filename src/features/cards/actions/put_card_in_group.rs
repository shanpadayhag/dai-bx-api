use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::build_card_detail::BuildCardDetail;
use crate::features::cards::actions::find_card_title::FindCardTitle;
use crate::features::cards::actions::take_over_cards::TakeOverCards;
use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card::CardDetail;
use crate::features::cards::entities::card_item::{CardLink, CardSubject, CardTakeover};
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::lock_task_group::LockTaskGroup;
use crate::features::tasks::actions::add_task_in_transaction::AddTaskInTransaction;

fn check_alone(card_link: CardLink) -> Result<CardLink, CardError> {
    match card_link.subject {
        CardSubject::Alone => Ok(card_link),
        CardSubject::Task { .. } => Err(CardError::Conflict(String::from(
            "This card is already in a group.",
        ))),
        CardSubject::Group { .. } => Err(CardError::Conflict(String::from(
            "This card is already a group of its own.",
        ))),
    }
}

pub struct PutCardInGroup<'a> {
    db_pool: &'a PgPool,
    lock_task_group: LockTaskGroup,
    find_card_title: FindCardTitle,
    add_task_in_transaction: AddTaskInTransaction,
    take_over_cards: TakeOverCards,
    build_card_detail: BuildCardDetail,
    postgres_card_item_source: PostgresCardItemSource,
}

impl<'a> PutCardInGroup<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_task_group: LockTaskGroup::new(),
            find_card_title: FindCardTitle::new(),
            add_task_in_transaction: AddTaskInTransaction::new(),
            take_over_cards: TakeOverCards::new(),
            build_card_detail: BuildCardDetail::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        task_group_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<CardDetail, CardError> {
        let mut put_transaction = self.db_pool.begin().await?;
        let card_link = check_alone(
            self.postgres_card_item_source
                .find_link(&mut *put_transaction, user_id, card_id)
                .await?
                .ok_or(CardError::NotFound)?,
        )?;
        self.lock_task_group
            .execute(&mut *put_transaction, user_id, task_group_id)
            .await?;
        self.postgres_card_item_source
            .lock_boards(&mut *put_transaction, user_id, &[card_link.board_id])
            .await?;
        check_alone(
            self.postgres_card_item_source
                .find_link(&mut *put_transaction, user_id, card_id)
                .await?
                .ok_or(CardError::NotFound)?,
        )?;
        let card_title = self
            .find_card_title
            .execute(&mut put_transaction, user_id, card_id)
            .await?;
        let task_id = self
            .add_task_in_transaction
            .execute(
                &mut put_transaction,
                user_id,
                task_group_id,
                &card_title,
                None,
                None,
            )
            .await?;
        self.take_over_cards
            .execute(
                &mut put_transaction,
                user_id,
                &[card_link.board_id],
                &[CardTakeover { card_id, task_id }],
            )
            .await?;
        let card_detail = self
            .build_card_detail
            .execute(
                &mut put_transaction,
                user_id,
                card_id,
                request_time_zone,
                now,
            )
            .await?;
        put_transaction.commit().await?;
        Ok(card_detail)
    }
}
