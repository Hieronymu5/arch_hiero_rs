use super::*;
use crate::model::{MessageKind, NotePlacement};
use hiero_core::model::ElementId;
use hiero_editor::DiagramEditor;

#[test]
fn the_help_says_how_to_order_messages() {
    assert!(Sequence::HELP.contains("Add return"));
    assert!(Sequence::HELP.contains("up or down"));
}

#[test]
fn calls_get_their_returns_and_messages_step_through_the_order() {
    let mut eng = crate::test_engine();
    let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
    let first = eng.add_connection(&user, &app).unwrap();
    let second = eng.add_connection(&user, &app).unwrap();
    add_return(&mut eng, &first);
    let back = eng.connections()[1].clone();
    assert_eq!(back.props.kind, Some(MessageKind::Return));
    assert_eq!((back.source_id, back.target_id), (app, user));
    assert_eq!(eng.selected_connection, Some(back.id.clone()));
    assert_eq!(eng.connections()[2].id, second);
    // Up and down move the selected message.
    eng.select_connection(&second);
    assert!(Sequence::connection_key(&mut eng, Dir::Up, false));
    assert_eq!(eng.connections()[1].id, second);
    assert!(!step_message(&mut eng, &first, false));
    assert_eq!(
        eng.announcement,
        "Message from User to Application is already first."
    );
    // Dragging it to the bottom puts it last.
    let far = Point::new(0.0, 10_000.0);
    Sequence::commit_slide(
        &mut eng,
        Slide {
            id: &second,
            start: far,
            pointer: far,
            offset: far.y,
        },
    );
    assert_eq!(eng.connections()[2].id, second);
}

#[test]
fn notes_are_added_and_step_beside_and_over_participants() {
    let mut eng = crate::test_engine();
    let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
    eng.add_connection(&user, &app).unwrap();
    // Clicked in the palette: over the first participant, last.
    Sequence::add_palette_extra(&mut eng, 0, None);
    let id = eng.selected_connection.clone().unwrap();
    let note = eng.connection(&id).unwrap().clone();
    assert!(note.props.is_note());
    assert_eq!((&note.source_id, &note.target_id), (&user, &user));
    assert_eq!(eng.connections()[1].id, id);
    assert_eq!(eng.announcement, "Note over User added, 2 of 2.");
    // Right steps through right of the user, left of the application, and over it.
    let names = |eng: &mut Engine<Sequence>, dir, shift, times| {
        (0..times)
            .map(|_| {
                Sequence::connection_key(eng, dir, shift);
                eng.announcement.clone()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&mut eng, Dir::Right, false, 5),
        [
            "Note right of User.",
            "Note left of Application.",
            "Note over Application.",
            "Note right of Application.",
            "Note right of Application is already rightmost.",
        ]
    );
    assert_eq!(
        names(&mut eng, Dir::Left, false, 3),
        [
            "Note over Application.",
            "Note left of Application.",
            "Note right of User.",
        ]
    );
    // Shift makes it reach further along the row: over both.
    assert_eq!(
        names(&mut eng, Dir::Right, true, 2),
        [
            "Note over User and Application.",
            "Note over User and Application already reaches the last participant.",
        ]
    );
    let note = eng.connection(&id).unwrap();
    assert_eq!((&note.source_id, &note.target_id), (&user, &app));
    assert_eq!(note.props.note_placement, None);
    // A spanning note steps along the row keeping its span: here it can't.
    assert_eq!(
        names(&mut eng, Dir::Left, false, 1),
        ["Note over User and Application is already leftmost."]
    );
    assert_eq!(
        names(&mut eng, Dir::Left, true, 2),
        [
            "Note over User.",
            "Note over User is already over one participant.",
        ]
    );
    // Up moves it earlier, as a message.
    assert!(Sequence::connection_key(&mut eng, Dir::Up, false));
    assert_eq!(eng.connections()[0].id, id);
    assert_eq!(eng.announcement, "Note over User moved to 1 of 2.");
    eng.remove_connection(&id);
    assert_eq!(eng.announcement, "Note over User removed.");
}

#[test]
fn notes_dropped_or_dragged_go_beside_or_over_the_nearest_participant() {
    let mut eng = crate::test_engine();
    let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
    let call = eng.add_connection(&user, &app).unwrap();
    let center = |eng: &Engine<Sequence>, id: &ElementId| eng.laid(id).unwrap().rect.center();
    let first = timeline_of(&eng, eng.layout(), None).messages[0].y();
    // Dropped well right of the application's lifeline, above the call: right of it, first.
    let at = Point::new(center(&eng, &app).x + 80.0, first - 30.0);
    Sequence::add_palette_extra(&mut eng, 0, Some(at));
    let id = eng.connections()[0].id.clone();
    let note = eng.connection(&id).unwrap();
    assert_eq!(note.source_id, app);
    assert_eq!(note.props.note_placement, Some(NotePlacement::Right));
    assert_eq!(eng.connections()[1].id, call);
    // Dragged onto the user's lifeline, below the call: over the user, last.
    let drawn = timeline_of(&eng, eng.layout(), None);
    let start = drawn.note(&id).unwrap().rect.center();
    let pointer = Point::new(
        start.x + center(&eng, &user).x - center(&eng, &app).x - 80.0 - 14.0,
        10_000.0,
    );
    let slide = Slide {
        id: &id,
        start,
        pointer,
        offset: pointer.y,
    };
    assert!(Sequence::slides_freely(&eng, &id));
    Sequence::commit_slide(&mut eng, slide);
    let note = eng.connection(&id).unwrap();
    assert_eq!((&note.source_id, &note.target_id), (&user, &user));
    assert_eq!(note.props.note_placement, None);
    assert_eq!(eng.connections()[1].id, id);
    assert_eq!(eng.announcement, "Note over User moved to 2 of 2.");
    // Its text, and a message's, take several lines, so they're typed in place over them.
    assert!(Sequence::arrow_text_wraps(&note.props));
    assert!(Sequence::arrow_text_wraps(&eng.connections()[0].props));
}

#[test]
fn tags_hide_messages_and_leave_the_participants_showing() {
    use hiero_core::tags::{DiagramScene, DiagramTag};
    use hiero_editor::Editor;
    let mut eng = crate::test_engine();
    let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
    let first = eng.add_connection(&user, &app).unwrap();
    let second = eng.add_connection(&app, &user).unwrap();
    eng.set_connection_tags(&first, vec!["one".into()]);
    let mut editor = Editor::new(eng, egui::Id::unique("sequence"));
    let tag = |id: &str| DiagramTag {
        id: id.into(),
        name: id.to_uppercase(),
    };
    let scene = |id: &str, tags: &[&str]| DiagramScene {
        id: id.into(),
        name: id.into(),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
    };
    editor.set_tags(
        &[tag("one"), tag("two")],
        &[scene("a", &["two"]), scene("b", &["one"])],
    );
    // Hiding a tag hides its messages; one in no tag, and the participants, always show.
    editor.toggle_tag("one");
    assert!(editor.arrows_tag_hidden().iter().eq([&first]));
    assert!(editor.tag_hidden().is_empty());
    editor.toggle_tag("one");
    assert!(editor.arrows_tag_hidden().is_empty());
    // Viewing opens on the last scene, which shows the first message's tag.
    editor.set_viewing(true);
    assert!(editor.arrows_tag_hidden().is_empty());
    editor.go_to_scene(0, 0.0);
    assert_eq!(
        editor.arrows_tag_hidden().into_iter().collect::<Vec<_>>(),
        [first]
    );
    assert!(!editor.arrows_tag_hidden().contains(&second));
}
