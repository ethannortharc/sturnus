//! What the kernel refuses, by name.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KernelError {
    /// Something was to be set up on a fiber that is disposed (Cordis: `INACTIVE_EFFECT`).
    #[error("cannot create effect on inactive context")]
    InactiveEffect,
    /// An update of a fiber's config that a later one took the place of (Cordis: `UPDATE_SUPERSEDED`).
    #[error("update superseded before it was applied")]
    UpdateSuperseded,
    /// A service asked for where it may not be had, or is not there.
    #[error("{0}")]
    Access(String),
    /// A config that is not what the plugin takes.
    #[error("{0}")]
    Validation(ValidationError),
    /// Anything else, as it was said.
    #[error("{0}")]
    Other(String),
}

impl From<anyhow::Error> for KernelError {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast::<KernelError>() {
            Ok(k) => k,
            Err(e) => KernelError::Other(format!("{e:#}")),
        }
    }
}

/// One thing wrong with a config, and where in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub message: String,
    pub path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub issues: Vec<Issue>,
}

impl ValidationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            issues: vec![Issue {
                message: message.into(),
                path: vec![],
            }],
        }
    }

    pub fn at(message: impl Into<String>, path: &[&str]) -> Self {
        Self {
            issues: vec![Issue {
                message: message.into(),
                path: path.iter().map(|s| s.to_string()).collect(),
            }],
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid config:")?;
        for issue in &self.issues {
            if issue.path.is_empty() {
                write!(f, "\n  - {}", issue.message)?;
            } else {
                write!(f, "\n  - {} (at {})", issue.message, issue.path.join("."))?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for ValidationError {}
