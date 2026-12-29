#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEntryAutomation {
    StartClock,
    CompleteTasks,
}

impl ListEntryAutomation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StartClock => "start_clock",
            Self::CompleteTasks => "complete_tasks",
        }
    }

    pub fn from_stored(stored_automation: &str) -> Option<Self> {
        match stored_automation {
            "start_clock" => Some(Self::StartClock),
            "complete_tasks" => Some(Self::CompleteTasks),
            _ => None,
        }
    }

    pub fn to_text(self) -> &'static str {
        match self {
            Self::StartClock => "startClock",
            Self::CompleteTasks => "completeTasks",
        }
    }

    pub fn parse(automation_text: &str) -> Option<Self> {
        match automation_text {
            "startClock" => Some(Self::StartClock),
            "completeTasks" => Some(Self::CompleteTasks),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTOMATIONS: [ListEntryAutomation; 2] = [
        ListEntryAutomation::StartClock,
        ListEntryAutomation::CompleteTasks,
    ];

    #[test]
    fn reads_back_what_it_stores_and_shows() {
        for automation in AUTOMATIONS {
            assert_eq!(
                ListEntryAutomation::from_stored(automation.as_str()),
                Some(automation)
            );
            assert_eq!(
                ListEntryAutomation::parse(automation.to_text()),
                Some(automation)
            );
        }
    }

    #[test]
    fn knows_no_other_automation() {
        assert_eq!(ListEntryAutomation::from_stored("startClock"), None);
        assert_eq!(ListEntryAutomation::parse("start_clock"), None);
    }
}
