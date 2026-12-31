use sqlx::PgPool;
use uuid::Uuid;

use crate::features::throttling::data_sources::postgres::throttle_source::PostgresThrottleSource;
use crate::features::throttling::entities::throttle_limit::{
    BROWSER_ERROR_REPORT_LIMIT, BROWSER_ERROR_REPORT_WINDOW_SECONDS, browser_error_report_key,
};
use crate::features::throttling::error::ThrottleError;

pub struct AllowBrowserErrorReport<'a> {
    db_pool: &'a PgPool,
    postgres_throttle_source: PostgresThrottleSource,
}

impl<'a> AllowBrowserErrorReport<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            postgres_throttle_source: PostgresThrottleSource,
        }
    }

    pub async fn execute(&self, user_id: Uuid) -> Result<(), ThrottleError> {
        let report_count = self
            .postgres_throttle_source
            .record_windowed_failure(
                self.db_pool,
                &browser_error_report_key(user_id),
                BROWSER_ERROR_REPORT_LIMIT,
                BROWSER_ERROR_REPORT_WINDOW_SECONDS,
            )
            .await?;
        match report_count.blocked_seconds {
            Some(blocked_seconds) if report_count.failures > BROWSER_ERROR_REPORT_LIMIT => {
                Err(ThrottleError::Blocked {
                    retry_after_seconds: u64::try_from(blocked_seconds).unwrap_or(1),
                })
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test]
    async fn allows_twenty_reports_an_hour_per_person_and_refuses_the_next(db_pool: PgPool) {
        let user_id = Uuid::now_v7();
        let allow_browser_error_report = AllowBrowserErrorReport::new(&db_pool);
        let mut outcomes = Vec::with_capacity(21);
        for _ in 0..21 {
            outcomes.push(allow_browser_error_report.execute(user_id).await.is_ok());
        }

        let other_person_outcome = allow_browser_error_report.execute(Uuid::now_v7()).await;

        assert!(outcomes[..20].iter().all(|is_allowed| *is_allowed));
        assert!(!outcomes[20]);
        assert!(other_person_outcome.is_ok());
    }
}
