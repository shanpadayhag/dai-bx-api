use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct User {
    pub id: Uuid,
    pub security_ref: Uuid,
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct RecordedUser {
    pub id: Uuid,
    pub security_ref: Uuid,
    pub name: String,
    pub email: String,
    pub is_new: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AccountsUser<'a> {
    pub id: Uuid,
    pub name: &'a str,
    pub email: &'a str,
}

#[derive(Debug, Clone)]
pub struct NewUser {
    pub name: String,
    pub email: String,
}
