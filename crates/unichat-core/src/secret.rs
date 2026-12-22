use std::fmt;

/// A value that must stay out of logs and ordinary configuration.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value itself, for the one place that needs it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// Keeps UniChat's backend session in the system's secret storage.
///
/// Calls may block while the desktop asks to unlock the storage.
pub trait SecretStore: Send + Sync {
    fn load(&self) -> Result<Option<Secret>, SecretStoreError>;

    /// Replaces the stored secret.
    fn save(&self, secret: &Secret) -> Result<(), SecretStoreError>;

    /// Deleting a secret that does not exist does nothing.
    fn delete(&self) -> Result<(), SecretStoreError>;
}

/// Why the system's secret storage could not be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretStoreError(pub String);

impl fmt::Display for SecretStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "secret storage unavailable: {}", self.0)
    }
}

impl std::error::Error for SecretStoreError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_value() {
        assert_eq!(
            format!("{:?}", Some(Secret::new("hunter2"))),
            "Some(Secret(…))"
        );
    }
}
