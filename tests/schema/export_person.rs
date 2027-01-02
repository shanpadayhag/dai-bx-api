use serde_json::Value;
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::support::seed_user;

const EXPORT_STATEMENT: &str = include_str!("../../ops/export-person.sql");
const TABLES_WITHOUT_A_PERSON: [&str; 3] =
    ["_sqlx_migrations", "backchannel_jtis", "sign_in_requests"];
const WITHHELD_COLUMNS: [&str; 6] = [
    "accounts_id_token",
    "auth_secret",
    "endpoint",
    "p256dh",
    "search_vector",
    "token_hash",
];

const PERSON_WITH_EVERYTHING: &str = r#"
DO $seed$
DECLARE
    person_id uuid := '{person_id}';
    session_id uuid := gen_random_uuid();
    category_id uuid := gen_random_uuid();
    group_id uuid := gen_random_uuid();
    task_id uuid := gen_random_uuid();
    board_id uuid := gen_random_uuid();
    list_id uuid := gen_random_uuid();
    property_id uuid := gen_random_uuid();
    option_id uuid := gen_random_uuid();
    card_id uuid := gen_random_uuid();
    schedule_id uuid := gen_random_uuid();
    series_id uuid := gen_random_uuid();
    device_id uuid := gen_random_uuid();
BEGIN
    INSERT INTO sessions (id, user_id, accounts_id_token) VALUES (session_id, person_id, '{word}-secret-token');
    INSERT INTO session_tokens (id, session_id, kind, token_hash, expires_at)
    VALUES (gen_random_uuid(), session_id, 'access', sha256(convert_to(session_id::text, 'UTF8')), now());
    INSERT INTO categories (id, user_id, name, color) VALUES (category_id, person_id, '{word} category', '#112233');
    INSERT INTO task_groups (id, user_id, name) VALUES (group_id, person_id, '{word} group');
    INSERT INTO boards (id, user_id, name) VALUES (board_id, person_id, '{word} board');
    INSERT INTO board_lists (id, user_id, board_id, position, name) VALUES (list_id, person_id, board_id, 0, '{word} list');
    INSERT INTO board_properties (id, user_id, board_id, position, name, kind)
    VALUES (property_id, person_id, board_id, 0, '{word} property', 'choice');
    INSERT INTO property_options (id, user_id, property_id, position, name)
    VALUES (option_id, person_id, property_id, 0, '{word} option');
    INSERT INTO cards (id, user_id, board_id, list_id, position, title, notes)
    VALUES (card_id, person_id, board_id, list_id, 0, '{word} card', '{word} notes');
    INSERT INTO card_property_values (user_id, board_id, card_id, property_id, option_id)
    VALUES (person_id, board_id, card_id, property_id, option_id);
    INSERT INTO card_moves (id, user_id, card_id, moved_at, reason) VALUES (gen_random_uuid(), person_id, card_id, now(), 'by_hand');
    INSERT INTO card_triggers (card_id, kind, user_id, board_id, list_id) VALUES (card_id, 'started', person_id, board_id, list_id);
    INSERT INTO card_schedules (id, user_id, board_id, card_id, kind, time_zone, local_start)
    VALUES (schedule_id, person_id, board_id, card_id, 'once', 'Asia/Manila', '2026-11-20 09:00');
    INSERT INTO schedule_runs (id, user_id, schedule_id, occurrence_at, ran_at, how, moved)
    VALUES (gen_random_uuid(), person_id, schedule_id, now(), now(), 'on_time', true);
    INSERT INTO event_series (id, user_id, title, time_zone, local_start, duration_minutes, repeat_rule)
    VALUES (series_id, person_id, '{word} series', 'Asia/Manila', '2026-11-20 09:00', 30, '{}');
    INSERT INTO event_exceptions (series_id, user_id, original_start) VALUES (series_id, person_id, now());
    INSERT INTO tasks (id, user_id, group_id, position, name) VALUES (task_id, person_id, group_id, 0, '{word} task');
    INSERT INTO calendar_events (id, user_id, kind, title, task_id, starts_at)
    VALUES (gen_random_uuid(), person_id, 'tracked', '{word} event', task_id, now());
    INSERT INTO activity_entries (id, user_id, occurred_at, kind, title)
    VALUES (gen_random_uuid(), person_id, now(), 'started', '{word} activity');
    INSERT INTO push_devices (id, user_id, session_id, endpoint, p256dh, auth_secret, device_name, time_zone)
    VALUES (device_id, person_id, session_id, 'https://push.test/{word}-secret', repeat('p', 87), repeat('a', 22), '{word} phone', 'Asia/Manila');
    INSERT INTO push_deliveries (device_id, user_id, kind, subject_key, due_at)
    VALUES (device_id, person_id, 'check_in', '{word} item', now());
    INSERT INTO auth_throttles (key) VALUES ('write:' || person_id), ('test_push:' || device_id);
    INSERT INTO security_events (id, event_type, subject_ref)
    SELECT gen_random_uuid(), 'session_revoked', security_ref FROM users WHERE users.id = person_id;
END
$seed$"#;

async fn seed_person_with_everything(db_pool: &PgPool, word: &str) -> Uuid {
    let person_id = seed_user(db_pool, &format!("{word}@example.com")).await;
    let seed_statement = PERSON_WITH_EVERYTHING
        .replace("{person_id}", &person_id.to_string())
        .replace("{word}", word);
    sqlx::raw_sql(sqlx::AssertSqlSafe(seed_statement))
        .execute(db_pool)
        .await
        .expect("seeding a person's rows should succeed");
    person_id
}

async fn export_person(db_pool: &PgPool, account_email: &str) -> Vec<Value> {
    let exported_documents: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(
        EXPORT_STATEMENT.replace(":'account_email'", "$1"),
    ))
    .bind(account_email)
    .fetch_all(db_pool)
    .await
    .expect("the export should run");
    exported_documents
        .iter()
        .map(|document| serde_json::from_str(document).expect("the export should be JSON"))
        .collect()
}

#[sqlx::test]
async fn an_export_holds_every_table_and_column_kept_about_a_person(db_pool: PgPool) {
    seed_person_with_everything(&db_pool, "ana").await;
    let kept_columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns
         JOIN information_schema.tables USING (table_schema, table_name)
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'",
    )
    .fetch_all(&db_pool)
    .await
    .expect("catalog query should succeed");

    let exported = export_person(&db_pool, "Ana@Example.com").await;

    assert_eq!(exported.len(), 1);
    for (table_name, column_name) in kept_columns {
        if TABLES_WITHOUT_A_PERSON.contains(&table_name.as_str()) {
            continue;
        }
        let exported_row = match table_name.as_str() {
            "users" => &exported[0]["person"],
            "session_tokens" => &exported[0]["sessions"][0]["tokens"][0],
            _ => &exported[0][&table_name][0],
        };
        assert_eq!(
            exported_row.get(&column_name).is_some(),
            !WITHHELD_COLUMNS.contains(&column_name.as_str()),
            "{table_name}.{column_name}"
        );
    }
    assert_eq!(
        exported[0]["auth_throttles"].as_array().map(Vec::len),
        Some(2)
    );
}

#[sqlx::test]
async fn an_export_holds_no_secret_and_nothing_about_anyone_else(db_pool: PgPool) {
    seed_person_with_everything(&db_pool, "ana").await;
    let other_person_id = seed_person_with_everything(&db_pool, "ben").await;

    let exported_text = export_person(&db_pool, "ana@example.com").await[0].to_string();

    assert!(exported_text.contains("ana notes"));
    for absent_text in ["secret", "ben", &other_person_id.to_string()] {
        assert!(!exported_text.contains(absent_text), "{absent_text}");
    }
    assert!(
        export_person(&db_pool, "nobody@example.com")
            .await
            .is_empty()
    );
}
