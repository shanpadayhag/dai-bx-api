use serde::Serialize;

use crate::features::boards::responses::board_response::BoardResponse;
use crate::features::cards::entities::card_move::MovedCard;
use crate::features::cards::entities::move_effects::MoveEffectCounts;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveEffectsResponse {
    pub move_id: String,
    pub started_clock: bool,
    pub stopped_clock_count: usize,
    pub completed_task_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedCardResponse {
    #[serde(flatten)]
    pub board: BoardResponse,
    pub move_effects: Option<MoveEffectsResponse>,
}

impl From<MoveEffectCounts> for MoveEffectsResponse {
    fn from(effect_counts: MoveEffectCounts) -> Self {
        Self {
            move_id: effect_counts.move_id.to_string(),
            started_clock: effect_counts.started_clock,
            stopped_clock_count: effect_counts.stopped_clock_count,
            completed_task_count: effect_counts.completed_task_count,
        }
    }
}

impl From<MovedCard> for MovedCardResponse {
    fn from(moved_card: MovedCard) -> Self {
        Self {
            board: moved_card.board.into(),
            move_effects: moved_card.effect_counts.map(MoveEffectsResponse::from),
        }
    }
}
