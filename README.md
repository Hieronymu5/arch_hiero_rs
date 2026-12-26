# Arch Hiero

A fast, native diagramming app for enterprise architecture, written in Rust with
[egui](https://github.com/emilk/egui) and wgpu. It targets macOS today, with Windows and Linux
planned.

It draws these kinds of diagram:

- **Conceptual**: actors, domains, the applications in them, components and data, and the
  arrows between them, with connectors and transformations.
- **Conceptual - High Level**: a landscape at a glance: blocks in groups, and wide arrows.
- **Physical**: networks divided into zones, users, servers, databases, appliances, and
  storage, and the traffic between them with its protocol and port.
- **Deployed component**: layers of components, each with its protocols, bulleted
  description, tech stack, and instance count.
- **C4**: context, container, component, landscape, deployment, and dynamic diagrams, following
  <https://c4model.com>.
- **C4 Model**: a whole [Structurizr](https://structurizr.com) workspace, whose views are drawn
  from its model, edited on its views, in forms, or as DSL.
- **Entity Relationship**: a database's tables and views, with their attributes and keys, and
  the relationships between them with crow's feet.
- **Flowchart** and **Sequence**.

Structurizr workspaces (DSL or JSON) import as C4 diagrams or as a C4 Model, and C4 diagrams and
models export back to Structurizr: see [docs/structurizr.md](docs/structurizr.md).

Diagrams are kept in a local SQLite database. Every change is saved as you make it; **Save**
(⌘S) records a numbered version you can go back to, export, or delete from the diagram's
history; **Save as Draft** stops editing without one, for changes not ready to be a version. Undo and redo (⌘Z, ⇧⌘Z) last until you quit. Diagrams can be exported as SVG,
draw.io, Structurizr (C4), or a `.zip` diagram file that imports again on any machine
(prototype files too).

## Run

```sh
cargo run -p hiero-app --release
```

By default the database lives in `~/Library/Application Support/ArchHiero/arch-hiero.sqlite3`
on macOS. The Database menu on the diagram list switches to another database, opens an existing
one, or creates a new one anywhere, and remembers the recent ones. The app and the MCP server
start on the database used last. (`ARCH_HIERO_DB` picks one for a single run.) A new database
starts empty; while there are no diagrams, the list offers to load samples, one of each type.

## Agents (MCP)

`arch-hiero-mcp` is a local [MCP](https://modelcontextprotocol.io) server over stdio. Agents
can list, read, create, and edit diagrams (with each type's own rules), save and revert
versions, and import and export files. Changes appear in the app as they're made, and can be
undone there.

```sh
# From a built bundle
claude mcp add arch-hiero -- /Applications/ArchHiero.app/Contents/MacOS/arch-hiero-mcp
# Or during development
claude mcp add arch-hiero -- cargo run -q --manifest-path "$PWD/Cargo.toml" -p hiero-mcp
```

Other clients use the same command in their MCP configuration, for example `.mcp.json`:

```json
{ "mcpServers": { "arch-hiero": { "command": "/Applications/ArchHiero.app/Contents/MacOS/arch-hiero-mcp" } } }
```

## Build the app bundle

```sh
./scripts/bundle-macos.sh                 # target/bundle/ArchHiero.app
./scripts/bundle-macos.sh --sign "Developer ID Application: …"
```

Contributor and agent guidelines: [AGENTS.md](AGENTS.md). Design and specs: [docs/](docs/).

## License

[MIT](LICENSE). The bundled Inter font is under the [SIL Open Font License](crates/hiero-core/assets/fonts/OFL.txt).
