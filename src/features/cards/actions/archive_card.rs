use sqlx::PgPool;
use uuid::Uuid;

use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::archive_card_in_transaction::ArchiveCardInTransaction;
use crate::features::cards::actions::lock_card_for_move::LockCardForMove;
use crate::features::cards::entities::card_archive::{ArchiveHow, CardArchive};
use crate::features::cards::error::CardError;

pub struct ArchiveCard<'a> {
    db_pool: &'a PgPool,
    lock_card_for_move: LockCardForMove,
    archive_card_in_transaction: ArchiveCardInTransaction,
}

impl<'a> ArchiveCard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_for_move: LockCardForMove::new(),
            archive_card_in_transaction: ArchiveCardInTransaction::new(),
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        now: UtcInstant,
    ) -> Result<(), CardError> {
        let mut archive_transaction = self.db_pool.begin().await?;
        let locked_card = self
            .lock_card_for_move
            .execute(&mut archive_transaction, user_id, card_id)
            .await?;
        self.archive_card_in_transaction
            .execute(
                &mut archive_transaction,
                locked_card.board_summary.id,
                card_id,
                locked_card.locked_group_ids.as_deref(),
                CardArchive {
                    archived_at: now,
                    how: ArchiveHow::ByHand,
                },
            )
            .await?;
        archive_transaction.commit().await?;
        Ok(())
    }
}
