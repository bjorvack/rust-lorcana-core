//! Typed expression vocabulary evaluated by the runtime.
//!
//! Card definitions describe behavior with these types; the runtime
//! evaluates them without branching on card identity. The families are not
//! interchangeable: a cost's unordered `All` is not an effect's ordered
//! `Sequence`, and a trigger's independent conditions are not one compound
//! predicate.
//!
//! Field shapes follow [`docs/expression-semantics.md`](https://example.invalid)
//! and the golden expression matrix sketches; unknown future variants fail
//! validation loudly until their runtime exists.

pub mod ability;
pub mod cost;
pub mod effects;
pub mod keyword;
pub mod values;

pub use ability::*;
pub use cost::*;
pub use effects::*;
pub use keyword::*;
pub use values::*;
