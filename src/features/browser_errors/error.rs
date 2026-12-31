use crate::core::error::AppError;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BrowserErrorReportError {
    #[error("this isn't a page of the app")]
    UnknownPage,
    #[error("this isn't a version of the app")]
    InvalidVersion,
    #[error("this isn't one of the app's files")]
    UnknownFile,
    #[error("a report holds at most 10 places in the code")]
    TooManyFrames,
}

impl From<BrowserErrorReportError> for AppError {
    fn from(report_error: BrowserErrorReportError) -> Self {
        AppError::Validation(report_error.to_string())
    }
}
