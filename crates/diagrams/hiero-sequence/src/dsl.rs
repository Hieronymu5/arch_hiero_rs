//! A sequence diagram as text, in the DSL of bramp's js-sequence-diagrams
//! (<https://bramp.github.io/js-sequence-diagrams/>): written from the diagram, read back into
//! it, and split into coloured pieces for its editor. Follows the prototype's `sequence-dsl.ts`.
//!
//! ```text
//! Title: Order Flow
//!
//! participant User
//! participant "Orders\nKeeps the orders as Orders"
//!
//! User->Orders: Place order
//! Orders-->>User: Receipt
//! Note over User,Orders: Paid
//! ```
//!
//! `->` is a call, `->>` an asynchronous message, and `-->>` a return. Notes are `Note left of`,
//! `Note right of`, or `Note over` one participant or two, and the ones between.

mod apply;
mod highlight;
mod parse;
mod write;

pub use apply::{apply, find_dashed_filled};
pub use highlight::highlight;
pub use parse::{DashedFilled, DslError, ParsedDsl, ParsedMessage, ParsedParticipant, parse_dsl};
pub use write::{write_dsl, write_stored};

/// The arrows, longest first, so each is read whole.
const ARROWS: [&str; 6] = ["-->>", "->>", "-->", "->", "--", "-"];

#[cfg(test)]
mod tests;
