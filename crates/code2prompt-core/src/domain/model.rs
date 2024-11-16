// a central, dependency-free location for shared data models.
use crate::common::HashMap;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// Method for sorting files in the output.
#[derive(ValueEnum, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileSortMethod {
    #[default]
    NameAsc,
    NameDesc,
    DateAsc,
    DateDesc,
}

impl FileSortMethod {
    /// Cycle to the next sort method.
    pub fn next(&self) -> Self {
        match self {
            FileSortMethod::NameAsc => FileSortMethod::NameDesc,
            FileSortMethod::NameDesc => FileSortMethod::DateAsc,
            FileSortMethod::DateAsc => FileSortMethod::DateDesc,
            FileSortMethod::DateDesc => FileSortMethod::NameAsc,
        }
    }

    /// Cycle to the previous sort method.
    pub fn previous(&self) -> Self {
        match self {
            FileSortMethod::NameAsc => FileSortMethod::DateDesc,
            FileSortMethod::NameDesc => FileSortMethod::NameAsc,
            FileSortMethod::DateAsc => FileSortMethod::NameDesc,
            FileSortMethod::DateDesc => FileSortMethod::DateAsc,
        }
    }
}

impl std::fmt::Display for FileSortMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileSortMethod::NameAsc => write!(f, "Name (A→Z)"),
            FileSortMethod::NameDesc => write!(f, "Name (Z→A)"),
            FileSortMethod::DateAsc => write!(f, "Date (Old→New)"),
            FileSortMethod::DateDesc => write!(f, "Date (New→Old)"),
        }
    }
}

/// Caches the user's last TUI selections for a given repository.
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct LastSelection {
    pub extensions: Vec<String>,
    pub directories: Vec<String>,
}

/// A wrapper for the HashMap of template variables to be cached.
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct TemplateVariables(pub HashMap<String, String>);
