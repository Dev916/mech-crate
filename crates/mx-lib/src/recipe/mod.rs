//! Recipe management
//!
//! Handles parsing, installation, and caching of MechCrate recipes.

mod installer;
pub mod lock;
mod parser;
pub mod validate;

pub use installer::{InitAppOutcome, InstallResult, RecipeInstaller};
pub use parser::{
    ChmodAction, CreateFile, FileMapping, InitApp, PlaceholderDef, PostInstall, PostInstallAction,
    Recipe, RecipeOption, RecipeService, RenameAction, RunAction, SecretKey,
};
