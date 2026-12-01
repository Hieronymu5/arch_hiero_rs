//! The ids of what a workspace is imported as, the same each time it's imported, so importing
//! it again updates those diagrams instead of adding copies. Follows the prototype's
//! `import-ids.ts`, so a workspace imported into either gets the same ids.

use super::workspace::Workspace;

/// What a workspace is known by: its id, when Structurizr gave it one, else its name.
fn identity(workspace: &Workspace) -> String {
    match workspace.id.filter(|id| *id != 0.0) {
        Some(id) if id.fract() == 0.0 => format!("id:{}", id as i64),
        Some(id) => format!("id:{id}"),
        None => format!("name:{}", workspace.name.as_deref().unwrap_or_default()),
    }
}

/// The id of the diagram a view, by its key, becomes, of `diagram_type` ("c4" or
/// "sequence"), as a dynamic view can be either.
pub fn import_id(workspace: &Workspace, view_key: &str, diagram_type: &str) -> String {
    format!(
        "structurizr-{}-{diagram_type}-{}",
        fnv1a(&identity(workspace)),
        safe(view_key)
    )
}

/// The id of the C4 model a workspace becomes.
pub fn model_id(workspace: &Workspace) -> String {
    format!("structurizr-{}-c4-model", fnv1a(&identity(workspace)))
}

/// `text` with what isn't a letter, digit, `-` or `_` written as `.` and its code point.
fn safe(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_string()
            } else {
                format!(".{:x}", u32::from(c))
            }
        })
        .collect()
}

/// The 32-bit FNV-1a hash of `text`'s UTF-8 bytes, as 8 hex digits.
fn fnv1a(text: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_from_the_workspace_and_the_view() {
        // FNV-1a of "" and "a", as published.
        assert_eq!(fnv1a(""), "811c9dc5");
        assert_eq!(fnv1a("a"), "e40c292c");
        let named = Workspace {
            name: Some("Shop".into()),
            ..Workspace::default()
        };
        let id = import_id(&named, "Big Picture!", "c4");
        assert!(id.starts_with("structurizr-") && id.ends_with("-c4-Big.20Picture.21"));
        let numbered = Workspace {
            id: Some(42.0),
            ..named.clone()
        };
        assert_ne!(
            import_id(&numbered, "A", "c4"),
            import_id(&named, "A", "c4")
        );
        assert!(model_id(&named).ends_with("-c4-model"));
    }
}
