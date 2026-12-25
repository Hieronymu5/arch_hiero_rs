//! Writes each diagram type's kinds of element (what each can contain and connect to), keyed by
//! type id, as the MCP server's `list_diagram_types` gives them in `kinds`, with the Rust name of
//! the type's kind enum: `{"conceptual": {"enum": "ConceptualKind", "kinds": [...]}, ...}`. The
//! architecture diagram generator in `tools/arch-diagrams` reads it.
//!
//! Usage: `cargo run -p hiero-registry --example kinds -- <out.json>`

use hiero_registry::types;
use serde_json::{Map, Value};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("an output file")?;
    let kinds: Map<String, Value> = types()
        .iter()
        .map(|t| {
            let kinds = serde_json::to_value(t.palette())?;
            let entry = serde_json::json!({"enum": t.kind_enum(), "kinds": kinds});
            Ok((t.id().as_str().to_owned(), entry))
        })
        .collect::<Result<_, serde_json::Error>>()?;
    std::fs::write(out, serde_json::to_string_pretty(&kinds)?)?;
    Ok(())
}
