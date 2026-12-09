use sqlx::PgExecutor;

#[derive(Default)]
pub struct PostgresBackchannelJtiSource;

impl PostgresBackchannelJtiSource {
    pub async fn record_if_new(
        &self,
        executor: impl PgExecutor<'_>,
        jti: &str,
    ) -> Result<bool, sqlx::Error> {
        let recorded_row_count = sqlx::query!(
            "INSERT INTO backchannel_jtis (jti) VALUES ($1) ON CONFLICT (jti) DO NOTHING",
            jti,
        )
        .execute(executor)
        .await?
        .rows_affected();
        Ok(recorded_row_count == 1)
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    #[sqlx::test]
    async fn records_a_message_id_only_the_first_time(db_pool: PgPool) {
        let jti_source = PostgresBackchannelJtiSource;

        assert!(
            jti_source
                .record_if_new(&db_pool, "message-1")
                .await
                .expect("recording should run")
        );
        assert!(
            !jti_source
                .record_if_new(&db_pool, "message-1")
                .await
                .expect("recording should run")
        );
        assert!(
            jti_source
                .record_if_new(&db_pool, "message-2")
                .await
                .expect("recording should run")
        );
    }
}
