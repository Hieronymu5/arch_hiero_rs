# Checking changes

How to see a change working without clicking through the app by hand. Every run that touches
the app uses a scratch database (`ARCH_HIERO_DB`), whose settings are kept beside it.

## A drawing, without the app

- `scripts/render.sh <file.zip> <folder> [name]` draws a diagram file and its sub diagrams as SVG and
  PNG, with no window, database, or settings. Look at the PNGs. Prefer it to a screenshot when
  only the drawing matters.
- `cargo test -p hiero-registry --test golden` compares each sample diagram's SVG and draw.io
  file with its copies in `crates/hiero-registry/tests/golden/`. When a change is meant to move
  things, it fails and writes `<name>.new.svg` or `<name>.new.drawio` beside each changed copy,
  and lists what moved in each: every element whose place or size changed ("Orders DB: x +20"),
  or that the change is in arrows, text, or style. Open the files only when that looks wrong,
  then run it again with `UPDATE_GOLDEN=1` and commit the new copies.

## The editor, in a test

`hiero_editor::testing::Window<T>` (the `testing` feature, which a diagram crate takes as a
dev-dependency) runs a type's editor with no screen and drives it with clicks, drags, double
clicks, keys, and typing, a frame at a time. `Window::with(json!([...]))` starts it on elements
as stored, and `w.at(x, y)` gives a canvas point's place on screen. See the tests in
`hiero-conceptual/src/ui/tests.rs` and at the end of `hiero-physical/src/ui.rs`.

## The app, without clicking

`scripts/shot.sh [-i file.zip] [-s] [-o name] [-e] [-c clicks] out.png` takes a screenshot on a fresh
scratch database, viewing the diagram in a maximized window, and lists the labelled widgets in
`out.labels.txt`. Run it with no arguments to see all its options. It sets the variables below.

The app reads these environment variables (see `crates/hiero-app/src/devtools.rs`):

- `ARCH_HIERO_DB=<path>`: use a scratch database instead of the real one. Always do this when testing. The run's
  settings (`app.ron`) are then kept beside it, as `<path>.app.ron`, so the user's are never touched.
- `ARCH_HIERO_SAMPLES=1`: load the sample diagrams on start, when the database is empty.
- `ARCH_HIERO_OPEN=<diagram name>` or `ARCH_HIERO_NEW=<type>`: open or create a diagram on start. Several names separated by ` > ` open in turn, as clicking from one to the next would.
- `ARCH_HIERO_IMPORT=<file>`: import a file on start, as Import Diagram does: a diagram's `.zip`, an ArchiMate
  model exchange `.xml`, or a Structurizr `workspace.dsl` or `workspace.json` (or a zip holding one), which opens the dialog asking how.
- `ARCH_HIERO_SELECT=<element name>`: select an element.
- `ARCH_HIERO_VIEW=1`: view the open diagram rather than edit it.
- `ARCH_HIERO_THEME=light|dark`: show this run in that theme, without saving it.
- `ARCH_HIERO_WINDOW=maximized|fullscreen|windowed`: make the window so once the app has started; several
  separated by `,`, such as `fullscreen,windowed`, a few seconds apart. Screenshots show only what the app
  draws: to see what macOS puts over it in full screen, capture the screen with `screencapture -x`.
- `ARCH_HIERO_DETAILS=1`: show the open diagram's Settings page; `appearance`, `tags`, `scenes`, `about`, or
  `sub diagrams` in place of `1` opens it on that tab.
- `ARCH_HIERO_MODEL_TAB=views|properties|dsl|json|styles|snapshots`: for an open C4 model, show that tab; for an open
  sequence diagram, `diagram` or `dsl`.
- `ARCH_HIERO_CLICKS=x,y;x,y`: click at those points (from the window's top left) once the app has settled, one after another, before the screenshot; `x,y>x2,y2` drags from one point to the other. A click that isn't a point names a widget by its label, such as `Perspective;Crate`, and clicks its middle once it shows (an exact label first, else the smallest that starts with it). An element's name or an arrow's text on the canvas works too; `canvas:customer` looks only there, for when a widget has the same label. Prefer names: points move when the toolbar changes.
- `ARCH_HIERO_LABELS=<file>`: once the clicks are made, write each labelled widget's label and middle there, and what's on the canvas as `canvas:<name>`, to find what a click can name.
- `ARCH_HIERO_SCREENSHOT=<file.png>` (with optional `ARCH_HIERO_SCREENSHOT_AFTER=<seconds>`): save a screenshot of the window and quit. Look at it.

`cargo run -p hiero-mcp --example agent_edit -- <db> <diagram name>` edits a diagram from another process, to check the app's live reload.
