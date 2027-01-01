# Arch Hiero

A fast, native diagramming app for enterprise architecture, written in Rust with
[egui](https://github.com/emilk/egui) and wgpu. It targets macOS today, with Windows and Linux
planned.

It draws these kinds of diagram:

<!-- types: written by scripts/regen.sh, from DiagramTypeId -->
- **Conceptual**: Actors, domains, applications, the components, processes, entities, and files in them, and jobs.
- **Deployed Component**: Components in layers, such as network zones, with protocols, tech stacks, and instance counts.
- **Physical**: Users, servers, databases, load balancers, firewalls, gateways, storage, and icons of your own in zones and networks.
- **C4**: The C4 model: people, systems, containers (websites, services, queues, databases, and more), and components, in boundaries. Its subtype (context, container, component, landscape, deployment, or dynamic) names the view.
- **Flowchart**: The steps of a process, its decisions, starts, and ends, with optional swimlanes.
- **Sequence**: Participants in a row, and the messages between them in time order, with activations and notes.
- **State**: The states a thing can be in, such as an order, with starts, ends, forks, joins, and groups laid over them.
- **Conceptual - High Level**: A landscape at a glance: blocks in groups, groups in groups or empty, each with its own color, font size, and border.
- **C4 Model**: A whole Structurizr workspace: one model, every view drawn from it (context, each system's containers, each container's components, each environment's deployment), with no elements of its own.
- **ArchiMate 4**: An enterprise architecture in ArchiMate 4: elements of its seven domains, nested to show what's part of what.
- **Entity Relationship**: A database: tables and views, each listing its attributes with types and keys.
<!-- /types -->

C4 diagrams follow <https://c4model.com>.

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
starts empty; while there are no diagrams, the list offers to load samples of every type. When a
later version changes them, or you do, **Load Latest** beside *Samples* replaces the ones that
differ; what they were stays in History.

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
