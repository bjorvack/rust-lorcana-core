//! Card loading, registry construction, validation, and diagnostics.
//!
//! This crate owns filesystem access. The core engine consumes an already
//! validated registry.

pub mod coverage;
pub mod diagnostics;
pub mod format;
pub mod legality;
pub mod loader;
pub mod migrate;
pub mod registry;
pub mod scenario;
pub mod scenario_family;
pub mod semantic;
pub mod validation;

/// Semantic version exposed by the card-catalog crate.
pub const CATALOG_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::CATALOG_VERSION;

    #[test]
    fn catalog_version_is_exposed() {
        assert_ne!(CATALOG_VERSION, "");
    }
}
