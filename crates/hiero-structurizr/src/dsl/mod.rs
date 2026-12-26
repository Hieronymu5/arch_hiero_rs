//! The Structurizr DSL (<https://docs.structurizr.com/dsl>): reading it into a workspace, as
//! Structurizr's own Java parser does, following the prototype's `dsl/` folder.

pub mod colors;
pub mod highlight;
pub mod model;
pub mod parser;
pub mod text;
pub mod views;
pub mod writer;

pub use parser::{DslError, DslFile, DslParseResult, parse_dsl};
pub use writer::{DslWriteResult, quote, write_dsl};
