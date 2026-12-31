use uuid::Uuid;

pub const WRITE_LIMIT: i32 = 600;
pub const WRITE_WINDOW_SECONDS: i64 = 10 * 60;
pub const TEST_PUSH_LIMIT: i32 = 5;
pub const TEST_PUSH_WINDOW_SECONDS: i64 = 60 * 60;
pub const BROWSER_ERROR_REPORT_LIMIT: i32 = 20;
pub const BROWSER_ERROR_REPORT_WINDOW_SECONDS: i64 = 60 * 60;

pub fn write_key(user_id: Uuid) -> String {
    format!("write:{user_id}")
}

pub fn test_push_key(device_id: Uuid) -> String {
    format!("test_push:{device_id}")
}

pub fn browser_error_report_key(user_id: Uuid) -> String {
    format!("browser_error:{user_id}")
}
