//! One error type with a message for the user.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabwiseError(pub String);

impl TabwiseError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for TabwiseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TabwiseError {}

impl From<String> for TabwiseError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<TabwiseError> for String {
    fn from(error: TabwiseError) -> Self {
        error.0
    }
}

pub type Result<T> = std::result::Result<T, TabwiseError>;

/// `tabwise_err!("{} is not running.", name)`.
#[macro_export]
macro_rules! tabwise_err {
    ($($arg:tt)*) => { $crate::error::TabwiseError(format!($($arg)*)) };
}
