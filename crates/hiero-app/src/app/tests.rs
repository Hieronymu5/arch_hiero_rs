use super::*;
use hiero_core::tags::DiagramScene;

fn tag(id: &str, name: &str) -> DiagramTag {
    DiagramTag {
        id: id.into(),
        name: name.into(),
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        let pid = std::process::id();
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("arch-hiero-app-test-{pid}-{n}"));
            if std::fs::create_dir(&path).is_ok() {
                return Self(path);
            }
        }
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An app on a database of its own, with a physical diagram open for viewing, which starts
/// with zones to change.
fn app_viewing() -> (App, TempDir) {
    let dir = TempDir::new();
    let path = dir.path().join("test.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let diagram = hiero_registry::new_diagram(DiagramTypeId::Physical, "Infra", None);
    let id = store.create(&diagram).unwrap().diagram.meta.id;
    let worker = crate::worker::Worker::start(path.clone(), egui::Context::default()).unwrap();
    let databases = Databases::new(path, hiero_store::locations::Locations::default(), false);
    let mut app = App::new(
        store,
        worker,
        egui::ThemePreference::Light,
        DiagramTypeId::Physical,
        databases,
    );
    app.open_diagram(&id, true);
    (app, dir)
}

/// Changes the open diagram as an edit would: its last element goes.
fn change(app: &mut App) {
    let open = app.open.as_mut().unwrap();
    let before = DiagramSnapshot::of(&open.record);
    open.record.content.elements.pop();
    open.editor.replace_content(&open.record.content).unwrap();
    app.undo_stack(&open_id(app)).push(before);
}

fn open_id(app: &App) -> DiagramId {
    app.open.as_ref().unwrap().record.meta.id.clone()
}

fn elements(app: &App) -> usize {
    app.open.as_ref().unwrap().record.content.elements.len()
}

#[test]
fn cancel_puts_back_the_diagram_as_it_was_when_editing_started() {
    let (mut app, _dir) = app_viewing();
    let count = elements(&app);
    app.start_editing();
    assert!(!app.open.as_ref().unwrap().editor.viewing());
    change(&mut app);
    change(&mut app);
    assert_eq!(elements(&app), count - 2);
    app.cancel_editing();
    let open = app.open.as_ref().unwrap();
    assert!(open.editor.viewing() && open.edit_start.is_none());
    assert_eq!(elements(&app), count);
    // Undo takes the Cancel back.
    app.undo();
    assert_eq!(elements(&app), count - 2);
}

/// Saves a conceptual diagram whose one element opens `opens` and has `perspectives`.
fn linked(app: &mut App, opens: Option<&DiagramId>, perspectives: &[&str]) -> DiagramId {
    let mut diagram = hiero_registry::new_diagram(DiagramTypeId::Conceptual, "Linked", None);
    let perspectives: Vec<_> = perspectives
        .iter()
        .map(|name| serde_json::json!({ "name": name }))
        .collect();
    let mut props = serde_json::Map::new();
    props.insert("perspectives".into(), perspectives.into());
    if let Some(opens) = opens {
        props.insert("subDiagramId".into(), opens.0.clone().into());
    }
    diagram.content.elements = vec![hiero_core::stored::StoredElement {
        id: "crm".into(),
        kind: "actor".into(),
        label: "CRM".into(),
        description: None,
        parent_id: None,
        x: 40.0,
        y: 40.0,
        width: None,
        height: None,
        props,
    }];
    app.store.create(&diagram).unwrap().diagram.meta.id
}

#[test]
fn a_perspective_is_kept_between_linked_diagrams_and_on_coming_back() {
    let (mut app, _dir) = app_viewing();
    let last = linked(&mut app, None, &["Owner"]);
    let middle = linked(&mut app, Some(&last), &["Owner", "Security"]);
    let top = linked(&mut app, Some(&middle), &["Cost", "Security"]);
    let shown = |app: &App| app.open.as_ref().unwrap().editor.perspective();
    let choose = |app: &mut App, name: Option<&str>| {
        app.open.as_mut().unwrap().editor.set_perspective(name);
    };
    let follow = |app: &mut App, id: &DiagramId| {
        app.follow(id, true);
        assert_eq!(open_id(app), *id);
    };
    app.open_diagram(&top, true);
    choose(&mut app, Some("Security"));
    follow(&mut app, &middle);
    assert_eq!(shown(&app).as_deref(), Some("Security"));
    // One it doesn't have isn't shown.
    follow(&mut app, &last);
    assert_eq!(shown(&app), None);
    app.go_back();
    assert_eq!(shown(&app).as_deref(), Some("Security"));
    // Coming back shows each as it was left, with none too.
    choose(&mut app, None);
    follow(&mut app, &last);
    app.go_back();
    assert_eq!((open_id(&app), shown(&app)), (middle, None));
    app.go_back();
    assert_eq!(open_id(&app), top);
    assert_eq!(shown(&app).as_deref(), Some("Security"));
    // Opened from the list, a diagram shows none.
    app.open_diagram(&last, true);
    app.open_diagram(&top, true);
    assert_eq!(shown(&app), None);
}

#[test]
fn settings_changes_are_part_of_the_edit() {
    let (mut app, _dir) = app_viewing();
    let id = open_id(&app);
    let child = hiero_registry::new_diagram(DiagramTypeId::Physical, "Racks", None);
    let child = app
        .store
        .create_under(&child, Some(&id))
        .unwrap()
        .diagram
        .meta
        .id;
    // Opened while viewing, Settings starts editing; Back with nothing changed goes back to
    // viewing.
    app.start_details();
    assert!(!app.open.as_ref().unwrap().editor.viewing());
    app.leave_settings();
    assert!(app.open.as_ref().unwrap().editor.viewing());
    // Back applies the changes, and holds the sub diagram removed until Save.
    app.start_editing();
    app.start_details();
    app.form.name = "Network".into();
    app.form.removed.push(RemovedSubDiagram {
        id: child.clone(),
        name: "Racks".into(),
        sub_diagrams: 0,
    });
    app.leave_settings();
    let open = app.open.as_ref().unwrap();
    assert!(!open.editor.viewing());
    assert_eq!(open.record.meta.name, "Network");
    assert_eq!(open.removals.len(), 1);
    assert!(app.store.get(&child).unwrap().is_some());
    // Opened again, the removal is still marked.
    app.start_details();
    assert_eq!(app.form.removed.len(), 1);
    app.leave_settings();
    // Cancel puts the name back and keeps the sub diagram.
    app.cancel_editing();
    let open = app.open.as_ref().unwrap();
    assert_eq!(open.record.meta.name, "Infra");
    assert!(open.removals.is_empty());
    assert!(app.store.get(&child).unwrap().is_some());
    // Removed again, Save deletes it.
    app.start_editing();
    app.start_details();
    app.form.removed.push(RemovedSubDiagram {
        id: child.clone(),
        name: "Racks".into(),
        sub_diagrams: 0,
    });
    app.leave_settings();
    app.save_editing();
    assert!(app.open.as_ref().unwrap().editor.viewing());
    assert!(app.store.get(&child).unwrap().is_none());
}

#[test]
fn the_toolbar_restyles_the_diagram_as_one_undo_step() {
    use crate::format_bar::Restyle;
    use hiero_core::model::LineWeight;
    let (mut app, _dir) = app_viewing();
    app.start_editing();
    let before = app.open.as_ref().unwrap().record.line_weight();
    assert_ne!(before, LineWeight::Thick);
    app.restyle(Restyle::LineWeight(LineWeight::Thick));
    assert_eq!(
        app.open.as_ref().unwrap().record.line_weight(),
        LineWeight::Thick
    );
    assert_eq!(
        diagram_look(&app.open.as_ref().unwrap().record, None).line_weight,
        LineWeight::Thick
    );
    // The same again changes nothing, so isn't a step.
    app.restyle(Restyle::LineWeight(LineWeight::Thick));
    app.undo();
    assert_eq!(app.open.as_ref().unwrap().record.line_weight(), before);
    assert!(!app.can_undo());
}

#[test]
fn save_asks_for_a_version_only_when_something_changed() {
    let (mut app, _dir) = app_viewing();
    app.start_editing();
    app.save_editing();
    assert!(app.dialog.is_none());
    assert!(app.open.as_ref().unwrap().editor.viewing());
    app.start_editing();
    change(&mut app);
    app.save_editing();
    assert!(matches!(
        app.dialog,
        Some(Dialog::SaveVersion {
            then_view: true,
            ..
        })
    ));
    // Saving it records the version and goes back to viewing.
    app.dialog = None;
    app.save_version_then("Removed a zone", true);
    let open = app.open.as_ref().unwrap();
    assert!(open.editor.viewing() && open.status.saved);
}

#[test]
fn saving_a_sequence_diagrams_dsl_puts_it_in_the_diagrams_place() {
    let (mut app, _dir) = app_viewing();
    let diagram = hiero_registry::new_diagram(DiagramTypeId::Sequence, "Flow", None);
    let id = app.store.create(&diagram).unwrap().diagram.meta.id;
    app.open_diagram(&id, true);
    fn page(app: &mut App) -> &mut crate::sequence_page::SequencePage {
        app.open
            .as_mut()
            .unwrap()
            .editor
            .as_any_mut()
            .and_then(|a| a.downcast_mut::<crate::sequence_page::SequencePage>())
            .unwrap()
    }
    page(&mut app).show_tab_named("dsl");
    app.start_editing();
    // What can't be read keeps it editing, and changes nothing.
    page(&mut app).type_dsl("User-->Application: Hi");
    app.save_editing();
    assert!(app.dialog.is_none() && !app.open.as_ref().unwrap().editor.viewing());
    assert_eq!(
        app.open.as_ref().unwrap().record.content.connections.len(),
        0
    );
    page(&mut app).type_dsl(
            "Title: Checkout\nUser->Application: Pay\nApplication->>Bank: Charge\nApplication-->>User: Paid",
        );
    app.save_editing();
    assert!(matches!(app.dialog, Some(Dialog::SaveVersion { .. })));
    let open = app.open.as_ref().unwrap();
    assert_eq!(open.record.meta.name, "Checkout");
    assert_eq!(open.record.content.elements.len(), 3);
    assert_eq!(open.record.content.connections.len(), 3);
    // One step back puts back the name and what was drawn.
    app.dialog = None;
    app.undo();
    let open = app.open.as_ref().unwrap();
    assert_eq!(open.record.meta.name, "Flow");
    assert_eq!(open.record.content.elements.len(), 2);
    assert_eq!(open.record.content.connections.len(), 0);
}

#[test]
fn notices_and_outcomes_become_toasts_and_a_failed_save_stays_until_one_works() {
    let (mut app, _dir) = app_viewing();
    app.outcome = Some(Outcome::ok("Imported."));
    app.open.as_mut().unwrap().save_failed = Some("disk full".into());
    app.post_messages();
    assert_eq!(app.toasts.messages().len(), 2);
    app.post_messages();
    assert_eq!(app.toasts.messages().len(), 2);
    app.open.as_mut().unwrap().save_failed = None;
    app.post_messages();
    assert_eq!(app.toasts.messages(), ["Imported."]);
}

#[test]
fn the_settings_draft_finds_names_typed_over_that_are_not_valid() {
    let mut form = TagsForm {
        tags: vec![tag("a", "Explore"), tag("b", "Book")],
        scenes: vec![DiagramScene {
            id: "s".into(),
            name: "All".into(),
            tags: vec!["a".into()],
        }],
        ..TagsForm::default()
    };
    assert!(form.tag_problems().is_empty());
    assert!(form.scene_problems().is_empty());
    form.tags[1].name = " explore ".into();
    assert_eq!(form.tag_problems().len(), 2);
    form.tags[1].name = String::new();
    assert_eq!(form.tag_problems().keys().collect::<Vec<_>>(), ["b"]);
    form.scenes[0].tags.clear();
    let problems = form.scene_problems();
    assert!(problems["s"].0.is_none());
    assert!(problems["s"].1.is_some());
}

#[test]
fn the_latest_samples_replace_changed_ones_and_undo_brings_them_back() {
    let (mut app, _dir) = app_viewing();
    app.load_samples();
    assert!(!app.samples_differ);
    let id = DiagramId(hiero_store::SAMPLES_ID.to_owned());
    app.open_diagram(&id, false);
    let count = elements(&app);
    change(&mut app);
    let diagram = app.open.as_ref().unwrap().record.clone();
    let expected = app.open.as_ref().unwrap().revision;
    app.worker
        .call(|reply| Request::SaveNow {
            diagram,
            expected,
            reply,
        })
        .unwrap();
    app.refresh_list();
    assert!(app.samples_differ);
    app.load_samples();
    assert!(!app.samples_differ);
    // It's open, so it shows as the latest at once.
    assert_eq!(elements(&app), count);
    app.undo();
    assert_eq!(elements(&app), count - 1);
}

#[test]
fn a_c4_model_opens_to_edit_when_asked_and_ends_in_viewing() {
    let (mut app, _dir) = app_viewing();
    let model = hiero_registry::new_diagram(DiagramTypeId::C4Model, "Shop", None);
    let id = model.meta.id.clone();
    app.worker
        .call(|reply| Request::Create {
            diagram: model,
            parent: None,
            reply,
        })
        .unwrap();
    let viewing = |app: &App| app.open.as_ref().unwrap().editor.viewing();
    for end in [App::save_editing, App::cancel_editing] {
        app.open_diagram(&id, false);
        app.track_editing();
        assert!(!viewing(&app));
        end(&mut app);
        assert!(viewing(&app));
    }
}
