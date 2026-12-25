//! The MCP server's interface, kept in `tests/tools.json`: each tool's name, description, hints,
//! and input schema, as an agent's `tools/list` gets them. A change to any of them fails here
//! until the file is rewritten, so it shows in review, and agents can read the file rather than
//! start the server. Rewrite it with `UPDATE_TOOLS=1 cargo test -p hiero-mcp --test tools`.

use std::collections::BTreeMap;

use rmcp::ServiceExt;
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};
use serde_json::Value;

/// Each tool's entry, by name.
async fn listed_tools() -> BTreeMap<String, Value> {
    let dir = std::env::temp_dir().join(format!("arch-hiero-mcp-tools-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("tools.sqlite3");
    let transport = TokioChildProcess::new(
        tokio::process::Command::new(env!("CARGO_BIN_EXE_arch-hiero-mcp")).configure(|cmd| {
            cmd.arg("--db").arg(&db);
        }),
    )
    .unwrap();
    let client = ().serve(transport).await.expect("the server starts");
    let tools = client.list_all_tools().await.unwrap();
    client.cancel().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    tools
        .into_iter()
        .map(|t| (t.name.to_string(), serde_json::to_value(&t).unwrap()))
        .collect()
}

#[test]
fn the_tools_are_as_tools_json_lists_them() {
    let tools = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(listed_tools());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tools.json");
    let text = serde_json::to_string_pretty(&tools).unwrap() + "\n";
    if std::env::var_os("UPDATE_TOOLS").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let saved: BTreeMap<String, Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut changes = Vec::new();
    for (name, tool) in &tools {
        match saved.get(name) {
            None => changes.push(format!("{name}: added")),
            Some(old) if old != tool => {
                let fields: Vec<&str> = ["description", "inputSchema", "annotations", "title"]
                    .into_iter()
                    .filter(|f| old.get(f) != tool.get(f))
                    .collect();
                changes.push(format!("{name}: {} changed", fields.join(", ")));
            }
            Some(_) => {}
        }
    }
    changes.extend(
        saved
            .keys()
            .filter(|name| !tools.contains_key(*name))
            .map(|name| format!("{name}: removed")),
    );
    assert!(
        changes.is_empty(),
        "the MCP tools differ from tests/tools.json; if that's meant, run \
         UPDATE_TOOLS=1 cargo test -p hiero-mcp --test tools:\n  {}",
        changes.join("\n  ")
    );
}
