use sqlx::PgExecutor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThrottleCount {
    pub failures: i32,
    pub blocked_seconds: Option<i64>,
}

pub struct PostgresThrottleSource;

impl PostgresThrottleSource {
    pub async fn record_windowed_failure(
        &self,
        executor: impl PgExecutor<'_>,
        throttle_key: &str,
        failure_limit: i32,
        window_seconds: i64,
    ) -> Result<ThrottleCount, sqlx::Error> {
        sqlx::query_as!(
            ThrottleCount,
            r#"INSERT INTO auth_throttles (key, failures, window_started_at, blocked_until)
               VALUES (
                   $1, 1, now(),
                   CASE WHEN 1 >= $2 THEN now() + make_interval(secs => $3::float8) END
               )
               ON CONFLICT (key) DO UPDATE SET
                   failures = CASE
                       WHEN auth_throttles.window_started_at <= now() - make_interval(secs => $3::float8) THEN 1
                       ELSE auth_throttles.failures + 1
                   END,
                   window_started_at = CASE
                       WHEN auth_throttles.window_started_at <= now() - make_interval(secs => $3::float8) THEN now()
                       ELSE auth_throttles.window_started_at
                   END,
                   blocked_until = CASE
                       WHEN auth_throttles.window_started_at <= now() - make_interval(secs => $3::float8) THEN
                           CASE WHEN 1 >= $2 THEN now() + make_interval(secs => $3::float8) END
                       WHEN auth_throttles.failures + 1 >= $2 THEN
                           auth_throttles.window_started_at + make_interval(secs => $3::float8)
                   END
               RETURNING failures,
                         CASE WHEN blocked_until > now()
                              THEN ceil(extract(epoch FROM blocked_until - now()))::bigint
                         END AS "blocked_seconds""#,
            throttle_key,
            failure_limit,
            window_seconds as f64,
        )
        .fetch_one(executor)
        .await
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    async fn age_window(db_pool: &PgPool, throttle_key: &str, seconds_ago: i64) {
        sqlx::query(
            "UPDATE auth_throttles
             SET window_started_at = now() - make_interval(secs => $2::float8)
             WHERE key = $1",
        )
        .bind(throttle_key)
        .bind(seconds_ago as f64)
        .execute(db_pool)
        .await
        .expect("aging the window should succeed");
    }

    fn assert_close(actual_seconds: Option<i64>, expected_seconds: Option<i64>) {
        match (actual_seconds, expected_seconds) {
            (None, None) => {}
            (Some(actual), Some(expected)) => assert!(
                (expected - 2..=expected).contains(&actual),
                "expected about {expected} seconds, got {actual}"
            ),
            mismatch => panic!("block mismatch: {mismatch:?}"),
        }
    }

    #[sqlx::test]
    async fn blocks_a_windowed_key_at_its_limit_until_the_window_ends(db_pool: PgPool) {
        let throttle_source = PostgresThrottleSource;

        let below_limit_count = throttle_source
            .record_windowed_failure(&db_pool, "write:k", 3, 3600)
            .await
            .expect("recording should succeed");
        throttle_source
            .record_windowed_failure(&db_pool, "write:k", 3, 3600)
            .await
            .expect("recording should succeed");
        let at_limit_count = throttle_source
            .record_windowed_failure(&db_pool, "write:k", 3, 3600)
            .await
            .expect("recording should succeed");

        assert_eq!(below_limit_count.blocked_seconds, None);
        assert_eq!(at_limit_count.failures, 3);
        assert_close(at_limit_count.blocked_seconds, Some(3600));
    }

    #[sqlx::test]
    async fn starts_a_fresh_window_once_the_old_one_has_passed(db_pool: PgPool) {
        let throttle_source = PostgresThrottleSource;
        for _ in 0..3 {
            throttle_source
                .record_windowed_failure(&db_pool, "write:1.2.3.4", 3, 3600)
                .await
                .expect("recording should succeed");
        }
        age_window(&db_pool, "write:1.2.3.4", 3601).await;

        let fresh_window_count = throttle_source
            .record_windowed_failure(&db_pool, "write:1.2.3.4", 3, 3600)
            .await
            .expect("recording should succeed");

        assert_eq!(fresh_window_count.failures, 1);
        assert_eq!(fresh_window_count.blocked_seconds, None);
    }
}
