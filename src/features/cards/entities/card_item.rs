use uuid::Uuid;

use crate::features::boards::entities::board::BoardSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardSubject {
    Alone,
    Task { task_id: Uuid, task_group_id: Uuid },
    Group { task_group_id: Uuid },
}

impl CardSubject {
    pub fn task_group_id(self) -> Option<Uuid> {
        match self {
            Self::Alone => None,
            Self::Task { task_group_id, .. } | Self::Group { task_group_id } => Some(task_group_id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardLink {
    pub board_id: Uuid,
    pub subject: CardSubject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedCardItem {
    pub board_summary: BoardSummary,
    pub subject: CardSubject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardItem {
    Task(Uuid),
    Group(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewItemCard {
    pub id: Uuid,
    pub user_id: Uuid,
    pub board_id: Uuid,
    pub list_id: Uuid,
    pub board_item: BoardItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemCard {
    pub card_id: Uuid,
    pub board_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardTakeover {
    pub card_id: Uuid,
    pub task_id: Uuid,
}
