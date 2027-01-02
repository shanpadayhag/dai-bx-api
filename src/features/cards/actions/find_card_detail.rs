use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::build_card_detail::BuildCardDetail;
use crate::features::cards::entities::card::CardDetail;
use crate::features::cards::error::CardError;

pub struct FindCardDetail<'a> {
    db_pool: &'a PgPool,
    build_card_detail: BuildCardDetail,
}

impl<'a> FindCardDetail<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            build_card_detail: BuildCardDetail::new(),
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<CardDetail, CardError> {
        let mut card_connection = self.db_pool.acquire().await?;
        self.build_card_detail
            .execute(
                &mut card_connection,
                user_id,
                card_id,
                request_time_zone,
                now,
            )
            .await
    }
}
