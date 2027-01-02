use std::collections::HashSet;

use uuid::Uuid;

use crate::core::utc_instant::UtcInstant;
use crate::features::task_groups::entities::group_timetable::GroupTimetable;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UncheckCutoffs {
    pub group_ids: Vec<Uuid>,
    pub cutoff_millis: Vec<i64>,
    pub next_unchecks: Vec<(Uuid, UtcInstant)>,
}

impl UncheckCutoffs {
    pub fn cutoff_millis_for(&self, task_group_id: Uuid) -> Option<i64> {
        self.group_ids
            .iter()
            .position(|group_id| *group_id == task_group_id)
            .and_then(|group_index| self.cutoff_millis.get(group_index).copied())
    }

    pub fn is_done(&self, task_group_id: Uuid, completed_at: Option<UtcInstant>) -> bool {
        completed_at.is_some_and(|completed_at| {
            self.cutoff_millis_for(task_group_id)
                .is_none_or(|cutoff_millis| completed_at.unix_millis() >= cutoff_millis)
        })
    }

    pub fn next_uncheck_among(
        &self,
        task_group_ids: impl Iterator<Item = Uuid>,
    ) -> Option<UtcInstant> {
        let wanted_group_ids: HashSet<Uuid> = task_group_ids.collect();
        self.next_unchecks
            .iter()
            .filter(|(task_group_id, _)| wanted_group_ids.contains(task_group_id))
            .map(|(_, next_uncheck_at)| *next_uncheck_at)
            .min()
    }

    pub fn from_timetables<'a>(
        group_timetables: impl Iterator<Item = (Uuid, &'a GroupTimetable)>,
    ) -> Self {
        let mut uncheck_cutoffs = Self::default();
        for (group_id, group_timetable) in group_timetables {
            if let Some(last_uncheck_at) = group_timetable.last_uncheck_at {
                uncheck_cutoffs.group_ids.push(group_id);
                uncheck_cutoffs
                    .cutoff_millis
                    .push(last_uncheck_at.unix_millis());
            }
            if let Some(next_uncheck_at) = group_timetable.next_uncheck_at {
                uncheck_cutoffs
                    .next_unchecks
                    .push((group_id, next_uncheck_at));
            }
        }
        uncheck_cutoffs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timetable_with_last_uncheck(last_uncheck_at: Option<UtcInstant>) -> GroupTimetable {
        GroupTimetable {
            is_due_now: true,
            due_until: None,
            next_shows_at: None,
            last_uncheck_at,
            next_uncheck_at: None,
        }
    }

    #[test]
    fn keeps_only_groups_that_have_unchecked() {
        let unchecked_group_id = Uuid::now_v7();
        let unchecked_timetable =
            timetable_with_last_uncheck(Some(UtcInstant::from_unix_millis(1_000)));
        let never_unchecked_timetable = timetable_with_last_uncheck(None);

        let uncheck_cutoffs = UncheckCutoffs::from_timetables(
            [
                (unchecked_group_id, &unchecked_timetable),
                (Uuid::now_v7(), &never_unchecked_timetable),
            ]
            .into_iter(),
        );

        assert_eq!(
            uncheck_cutoffs.cutoff_millis_for(unchecked_group_id),
            Some(1_000)
        );
        assert_eq!(uncheck_cutoffs.cutoff_millis_for(Uuid::now_v7()), None);
        assert_eq!(
            uncheck_cutoffs,
            UncheckCutoffs {
                group_ids: vec![unchecked_group_id],
                cutoff_millis: vec![1_000],
                next_unchecks: Vec::new(),
            }
        );
    }

    #[test]
    fn a_tick_counts_as_done_only_after_the_group_s_last_uncheck() {
        let unchecked_group_id = Uuid::now_v7();
        let unchecked_timetable =
            timetable_with_last_uncheck(Some(UtcInstant::from_unix_millis(1_000)));
        let uncheck_cutoffs = UncheckCutoffs::from_timetables(
            [(unchecked_group_id, &unchecked_timetable)].into_iter(),
        );

        assert!(uncheck_cutoffs.is_done(
            unchecked_group_id,
            Some(UtcInstant::from_unix_millis(1_000))
        ));
        assert!(
            !uncheck_cutoffs.is_done(unchecked_group_id, Some(UtcInstant::from_unix_millis(999)))
        );
        assert!(!uncheck_cutoffs.is_done(unchecked_group_id, None));
        assert!(uncheck_cutoffs.is_done(Uuid::now_v7(), Some(UtcInstant::from_unix_millis(1))));
    }

    #[test]
    fn finds_the_next_uncheck_among_only_the_asked_for_groups() {
        let [early_group_id, late_group_id, other_group_id] = [(); 3].map(|()| Uuid::now_v7());
        let timetable_with_next_uncheck = |next_uncheck_millis| GroupTimetable {
            next_uncheck_at: Some(UtcInstant::from_unix_millis(next_uncheck_millis)),
            ..timetable_with_last_uncheck(None)
        };
        let early_timetable = timetable_with_next_uncheck(2_000);
        let late_timetable = timetable_with_next_uncheck(3_000);
        let other_timetable = timetable_with_next_uncheck(1_000);
        let uncheck_cutoffs = UncheckCutoffs::from_timetables(
            [
                (late_group_id, &late_timetable),
                (early_group_id, &early_timetable),
                (other_group_id, &other_timetable),
            ]
            .into_iter(),
        );

        assert_eq!(
            uncheck_cutoffs.next_uncheck_among([late_group_id, early_group_id].into_iter()),
            Some(UtcInstant::from_unix_millis(2_000))
        );
        assert_eq!(uncheck_cutoffs.next_uncheck_among(std::iter::empty()), None);
    }
}
