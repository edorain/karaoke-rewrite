use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A bearer token issued by the server. Debug output always redacts its value.
#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct SessionToken([u8; 16]);

impl SessionToken {
    /// Constructs a token from the bytes supplied by the session issuer.
    #[must_use]
    pub const fn new(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionToken([redacted])")
    }
}

/// A token whose representation is not exactly 32 hexadecimal digits.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
#[error("invalid session token")]
pub struct InvalidToken;

impl TryFrom<String> for SessionToken {
    type Error = InvalidToken;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 32 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(InvalidToken);
        }
        u128::from_str_radix(&value, 16)
            .map(|number| Self(number.to_be_bytes()))
            .map_err(|_error| InvalidToken)
    }
}

impl From<SessionToken> for String {
    fn from(token: SessionToken) -> Self {
        format!("{:032x}", u128::from_be_bytes(token.0))
    }
}
