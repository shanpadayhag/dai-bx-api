use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::features::calendar_events::entities::calendar_event::StoppedEvent;
use crate::features::cards::entities::card::CardPlace;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveEffects {
    pub from_list_id: Uuid,
    pub from_position: i32,
    pub started_event_id: Option<Uuid>,
    pub stopped_events: Vec<StoppedEvent>,
    pub completed_task_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveEffectCounts {
    pub move_id: Uuid,
    pub started_clock: bool,
    pub stopped_clock_count: usize,
    pub completed_task_count: usize,
}

impl MoveEffects {
    pub fn none_from(from_place: CardPlace) -> Self {
        Self {
            from_list_id: from_place.list_id,
            from_position: from_place.position,
            started_event_id: None,
            stopped_events: Vec::new(),
            completed_task_ids: Vec::new(),
        }
    }

    pub fn into_happened(self) -> Option<Self> {
        let has_happened = self.started_event_id.is_some()
            || !self.stopped_events.is_empty()
            || !self.completed_task_ids.is_empty();
        has_happened.then_some(self)
    }

    pub fn counts(&self, move_id: Uuid) -> MoveEffectCounts {
        MoveEffectCounts {
            move_id,
            started_clock: self.started_event_id.is_some(),
            stopped_clock_count: self.stopped_events.len(),
            completed_task_count: self.completed_task_ids.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_effects() -> MoveEffects {
        MoveEffects::none_from(CardPlace {
            list_id: Uuid::now_v7(),
            position: 2,
        })
    }

    #[test]
    fn a_move_that_did_nothing_has_no_effects() {
        assert_eq!(no_effects().into_happened(), None);
        for effects in [
            MoveEffects {
                started_event_id: Some(Uuid::now_v7()),
                ..no_effects()
            },
            MoveEffects {
                stopped_events: vec![StoppedEvent {
                    event_id: Uuid::now_v7(),
                    ends_at_millis: 1_000,
                }],
                ..no_effects()
            },
            MoveEffects {
                completed_task_ids: vec![Uuid::now_v7()],
                ..no_effects()
            },
        ] {
            assert_eq!(effects.clone().into_happened(), Some(effects));
        }
    }

    #[test]
    fn counts_what_happened() {
        let move_id = Uuid::now_v7();
        let effects = MoveEffects {
            started_event_id: Some(Uuid::now_v7()),
            completed_task_ids: vec![Uuid::now_v7(), Uuid::now_v7()],
            ..no_effects()
        };

        assert_eq!(
            effects.counts(move_id),
            MoveEffectCounts {
                move_id,
                started_clock: true,
                stopped_clock_count: 0,
                completed_task_count: 2,
            }
        );
    }
}
