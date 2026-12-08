//! One error type with a message for the user.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NookError(pub String);

impl NookError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for NookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NookError {}

impl From<String> for NookError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<NookError> for String {
    fn from(error: NookError) -> Self {
        error.0
    }
}

pub type Result<T> = std::result::Result<T, NookError>;

/// `nook_err!("{} is not running.", name)`.
#[macro_export]
macro_rules! nook_err {
    ($($arg:tt)*) => { $crate::error::NookError(format!($($arg)*)) };
}
