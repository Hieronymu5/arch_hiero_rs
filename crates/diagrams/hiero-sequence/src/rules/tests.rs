use super::*;
use crate::model::{LABEL_MAX, NotePlacement};
use crate::test_engine as engine;

fn row(eng: &SEngine) -> Vec<String> {
    let elements = eng.elements();
    left_to_right(elements)
        .into_iter()
        .map(|i| elements[i].label.clone())
        .collect()
}

#[test]
fn a_new_diagram_has_a_user_and_an_application_in_a_row() {
    let eng = engine();
    assert_eq!(row(&eng), ["User", "Application"]);
    let laid = eng.layout();
    assert!(laid.iter().all(|e| e.rect.y == TOP));
    assert_eq!(laid[0].rect.x, LEFT);
    assert_eq!(laid[1].rect.x, LEFT + laid[0].rect.width + GAP);
}

#[test]
fn a_message_moves_onto_another_participant_in_its_place_but_a_note_doesnt() {
    use hiero_core::engine::ArrowEnd;
    let mut eng = engine();
    eng.add_at_free_position(SequenceKind::Component);
    let ids: Vec<ElementId> = eng.elements().iter().map(|e| e.id.clone()).collect();
    let first = eng.add_connection(&ids[0], &ids[1]).unwrap();
    let second = eng.add_connection(&ids[1], &ids[0]).unwrap();
    assert!(eng.reconnect(&first, ArrowEnd::Target, &ids[2]));
    let order: Vec<&hiero_core::model::ConnectionId> =
        eng.connections().iter().map(|c| &c.id).collect();
    assert_eq!(order, [&first, &second]);
    assert_eq!(eng.connection(&first).unwrap().target_id, ids[2]);
    // To itself, as a message can be.
    assert!(eng.reconnect(&first, ArrowEnd::Target, &ids[0]));
    let mut note = eng.connection(&second).unwrap().props.clone();
    note.kind = Some(MessageKind::Note);
    eng.set_connection_props(&second, note);
    assert!(!eng.can_reconnect(&second, ArrowEnd::Target, &ids[2]));
    assert_eq!(
        eng.next_reconnect_target(&second, ArrowEnd::Source, 1),
        None
    );
}

#[test]
fn added_participants_go_at_the_end_of_the_row() {
    let mut eng = engine();
    eng.add_at_free_position(SequenceKind::Component);
    assert_eq!(row(&eng), ["User", "Application", "Component"]);
    assert_eq!(eng.announcement, "Component, 3 of 3 added.");
}

#[test]
fn participants_change_places_by_dragging_or_with_the_arrow_keys() {
    let mut eng = engine();
    eng.add_at_free_position(SequenceKind::Component);
    // Dragged to the left of the user, and down: it stays in the row, first.
    let component = eng.laid(&"id3".into()).unwrap().clone();
    let placement = eng.move_placement(&component, Point::new(0.0, 300.0));
    eng.commit_move(&"id3".into(), placement);
    assert_eq!(row(&eng), ["Component", "User", "Application"]);
    assert!(eng.layout().iter().all(|e| e.rect.y == TOP));
    // The arrow keys move it one place at a time.
    eng.arrow_key(&"id3".into(), Dir::Right, false);
    assert_eq!(row(&eng), ["User", "Component", "Application"]);
    assert_eq!(eng.announcement, "Component moved to 2 of 3.");
    eng.arrow_key(&"id1".into(), Dir::Left, false);
    assert_eq!(eng.announcement, "User is already first.");
    eng.arrow_key(&"id1".into(), Dir::Down, false);
    assert_eq!(row(&eng), ["User", "Component", "Application"]);
}

#[test]
fn an_arrow_key_moves_selected_participants_together_not_past_each_other() {
    let mut eng = engine();
    eng.add_at_free_position(SequenceKind::Component);
    eng.selection = vec!["id1".into(), "id2".into()];
    eng.arrow_key(&"id1".into(), Dir::Right, false);
    assert_eq!(row(&eng), ["User", "Application", "Component"]);
    assert_eq!(eng.announcement, "User and Application moved.");
}

#[test]
fn messages_repeat_go_to_the_sender_and_answer_calls() {
    let mut eng = engine();
    let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
    let call = eng.add_connection(&user, &app).unwrap();
    assert_eq!(
        eng.announcement,
        "Call from User to Application added, 1 of 1."
    );
    // The answer to a call starts as a return.
    let back = eng.add_connection(&app, &user).unwrap();
    assert_eq!(
        eng.connection(&back).unwrap().props.kind,
        Some(MessageKind::Return)
    );
    // Another call the same way, and one to itself.
    assert!(eng.add_connection(&user, &app).is_some());
    let own = eng.add_connection(&app, &app).unwrap();
    assert_eq!(eng.connection(&own).unwrap().props.kind, None);
    assert_eq!(eng.connections().len(), 4);
    eng.move_connection(&own, 0);
    assert_eq!(eng.connections()[0].id, own);
    assert_eq!(eng.connections()[1].id, call);
}

#[test]
fn files_keep_placements_to_notes_and_long_text_to_notes() {
    let check = |arrow: Value| check_file_arrow(arrow.as_object().unwrap(), "The note");
    let long = "x".repeat(LABEL_MAX + 1);
    assert!(check(serde_json::json!({"kind": "note", "label": long})).is_ok());
    assert_eq!(
        check(serde_json::json!({"label": long})).unwrap_err(),
        "The note: Text must be 100 characters or fewer."
    );
    assert_eq!(
        check(serde_json::json!({"kind": "async", "notePlacement": "left"})).unwrap_err(),
        "The note: “notePlacement” is only for notes."
    );
    assert_eq!(
        check(serde_json::json!({
            "kind": "note", "notePlacement": "left", "sourceId": "a", "targetId": "b"
        }))
        .unwrap_err(),
        "The note: A note to the left or right must be on a single participant."
    );
    assert!(check(serde_json::json!({"kind": "note", "sourceId": "a", "targetId": "b"})).is_ok());
    // A placement on a message is dropped.
    let message = normalized_arrow(SequenceMessage {
        note_placement: Some(NotePlacement::Right),
        ..SequenceMessage::default()
    });
    assert_eq!(message.note_placement, None);
}

#[test]
fn participants_move_apart_to_fit_the_text_between_them() {
    let mut eng = engine();
    let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
    let before = eng.laid(&app).unwrap().rect.x;
    let id = eng.add_connection(&user, &app).unwrap();
    eng.set_connection_props(
        &id,
        SequenceMessage {
            label: Some("x".repeat(60)),
            ..SequenceMessage::default()
        },
    );
    let after = eng.laid(&app).unwrap().rect.x;
    assert!(after > before);
    let centers: Vec<f64> = eng.layout().iter().map(|e| e.rect.center().x).collect();
    let text = 60.0 * crate::timeline::LABEL_SIZE * 0.55;
    assert!(centers[1] - centers[0] >= text);
}
