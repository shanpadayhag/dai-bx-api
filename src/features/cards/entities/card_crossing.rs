use uuid::Uuid;

use crate::features::boards::entities::board::BoardSummary;
use crate::features::boards::entities::list_entry_automation::ListEntryAutomation;
use crate::features::cards::entities::card::CardPlace;
use crate::features::cards::entities::card_move::CardMoveReason;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLockScope {
    pub board_id: Uuid,
    pub has_automations: bool,
    pub linked_group_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedCard {
    pub board_summary: BoardSummary,
    pub locked_group_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardCrossing<'a> {
    pub card_id: Uuid,
    pub from_place: CardPlace,
    pub to_list_id: Option<Uuid>,
    pub reason: CardMoveReason,
    pub locked_group_ids: Option<&'a [Uuid]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossedLists {
    pub user_id: Uuid,
    pub card_title: String,
    pub stops_clock_on_leave: bool,
    pub on_enter: Option<ListEntryAutomation>,
}
