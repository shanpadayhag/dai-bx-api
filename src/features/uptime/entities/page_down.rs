use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageDownReason {
    NotReached,
    Status(u16),
    TextMissing,
}

impl fmt::Display for PageDownReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReached => formatter.write_str("not reached"),
            Self::Status(status_code) => write!(formatter, "answered {status_code}"),
            Self::TextMissing => formatter.write_str("expected text missing"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageDown {
    pub address: String,
    pub reason: PageDownReason,
}
