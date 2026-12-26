use super::*;
use crate::drawio::to_drawio;
use crate::model::{ParticipantColor, SequenceMessage};
use crate::test_engine as engine;
use crate::timeline::{BAR_WIDTH, FIRST_MESSAGE, STEP};
use hiero_core::export::drawio::Heading;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::model::ElementId;
use hiero_core::palette::{BLUE, GREEN};

fn message(
    eng: &mut Engine<Sequence>,
    from: &str,
    to: &str,
    kind: Option<MessageKind>,
    label: &str,
) {
    let id = eng.add_connection(&from.into(), &to.into()).unwrap();
    eng.set_connection_props(
        &id,
        SequenceMessage {
            kind,
            label: Some(label.into()),
            ..SequenceMessage::default()
        },
    );
}

/// A user, an application, and a database, with a call answered and a call left open.
fn ordering() -> Engine<Sequence> {
    let mut eng = engine();
    eng.add_at_free_position(crate::model::SequenceKind::Component);
    message(&mut eng, "id1", "id2", None, "Place order");
    message(&mut eng, "id2", "id3", None, "Save order");
    message(
        &mut eng,
        "id3",
        "id2",
        Some(MessageKind::Return),
        "Order id",
    );
    message(&mut eng, "id2", "id2", None, "Send email");
    message(
        &mut eng,
        "id2",
        "id1",
        Some(MessageKind::Async),
        "Confirmation",
    );
    eng
}

/// Gives element `id` the description `text`, as its properties panel does.
fn describe(eng: &mut Engine<Sequence>, id: &str, text: &str) {
    let id = ElementId::from(id);
    let mut with = eng.element(&id).unwrap().clone();
    with.description = Some(text.into());
    eng.apply_changes(&id, with, None);
}

#[test]
fn a_box_shows_its_description_under_its_bold_name_and_grows_to_fit_it() {
    let mut eng = ordering();
    let height =
        |eng: &Engine<Sequence>, id: &str| eng.laid(&ElementId::from(id)).unwrap().rect.height;
    // One line under the name fits the usual 80 px.
    describe(&mut eng, "id2", "Takes orders");
    assert_eq!(eng.element(&"id2".into()).unwrap().height, None);
    let svg = scene_to_svg("Test", &scene(&eng));
    assert!(svg.contains(r#"font-size="16" font-weight="700">Application</text>"#));
    assert!(svg.contains(r#"font-size="13" font-weight="400">Takes orders</text>"#));
    // Three lines need 24 + 2 + 51 px, and 10 above and below: 100 on the grid.
    describe(&mut eng, "id2", "Takes orders\nSends emails\nKeeps stock");
    assert_eq!(height(&eng, "id2"), 100.0);
    assert_eq!(height(&eng, "id1"), 80.0);
    // The lifelines start under the tallest participant.
    let t = timeline_of(&eng, eng.layout(), None);
    assert_eq!(t.messages[0].y(), TOP + 100.0 + FIRST_MESSAGE);
    let xml = to_drawio(&eng, "Test", None);
    assert!(xml.contains(
        "&lt;b&gt;Application&lt;/b&gt;&lt;br&gt;&lt;span style=&quot;font-size: 13px&quot;&gt;Takes orders&lt;br&gt;Sends emails&lt;br&gt;Keeps stock&lt;/span&gt;"
    ));
    // A component drawn as a database shows only its name, at its figure's size.
    eng.replace(&"id3".into(), |mut e| {
        e.props.component_type = Some(crate::model::ComponentType::Database);
        e
    });
    describe(&mut eng, "id3", "Orders");
    assert!(!scene_to_svg("Test", &scene(&eng)).contains(">Orders</text>"));
    assert_eq!(eng.element(&"id3".into()).unwrap().height, None);
}

#[test]
fn a_message_of_several_lines_is_lower_by_its_lines_above() {
    use crate::timeline::LABEL_LINE_HEIGHT;
    let mut eng = engine();
    message(&mut eng, "id1", "id2", None, "One");
    message(&mut eng, "id2", "id1", None, "Two\nlines\nhere");
    let t = timeline_of(&eng, eng.layout(), None);
    let (first, second) = (&t.messages[0], &t.messages[1]);
    // Two more lines above the second message's line put it two lines lower.
    assert_eq!(second.y(), first.y() + STEP + 2.0 * LABEL_LINE_HEIGHT);
    let (lines, centred) = second.label_lines();
    assert!(centred);
    let ys: Vec<f64> = lines.iter().map(|(_, at)| at.y).collect();
    let base = second.y() - crate::timeline::LABEL_LIFT;
    assert_eq!(
        ys,
        [
            base - 2.0 * LABEL_LINE_HEIGHT,
            base - LABEL_LINE_HEIGHT,
            base
        ]
    );
    // The paper behind them covers all three.
    let paper = second.label_box(eng.measure()).unwrap();
    assert_eq!(paper.height, 2.0 * LABEL_LINE_HEIGHT + LABEL_SIZE + 4.0);
    // Each line is its own text in the SVG, and draw.io breaks them with <br>.
    let svg = scene_to_svg("Test", &scene(&eng));
    for line in ["Two", "lines", "here"] {
        assert!(svg.contains(&format!(">{line}</text>")), "{line}");
    }
    let xml = to_drawio(&eng, "Test", None);
    assert!(xml.contains("Two&lt;br&gt;lines&lt;br&gt;here"));
    // A message to itself centres its lines on its loop.
    let mut eng = engine();
    message(&mut eng, "id1", "id1", None, "Loop\nback");
    let t = timeline_of(&eng, eng.layout(), None);
    let (lines, centred) = t.messages[0].label_lines();
    assert!(!centred);
    let middle = f64::midpoint(lines[0].1.y, lines[1].1.y);
    assert_eq!(middle, t.messages[0].label_at().0.y);
}

#[test]
fn messages_go_down_in_order_between_the_lifelines() {
    let eng = ordering();
    let t = timeline_of(&eng, eng.layout(), None);
    let heads = eng
        .layout()
        .iter()
        .map(|e| head_bottom(&eng, e))
        .fold(0.0, f64::max);
    let ys: Vec<f64> = t.messages.iter().map(Placed::y).collect();
    let first = heads + FIRST_MESSAGE;
    assert_eq!(
        ys,
        [
            first,
            first + STEP,
            first + STEP * 2.0,
            first + STEP * 3.0,
            first + STEP * 4.0 + SELF_HEIGHT
        ]
    );
    let x = |id: &str| eng.laid(&ElementId::from(id)).unwrap().rect.center().x;
    // The call into the application ends on its activation's left side.
    assert_eq!(t.messages[0].from.x, x("id1"));
    assert_eq!(t.messages[0].to.x, x("id2") - BAR_WIDTH / 2.0);
    // The database answers from its activation, which ends there.
    let db_bar = t
        .bars
        .iter()
        .find(|b| b.participant.as_str() == "id3")
        .unwrap();
    assert_eq!(db_bar.rect.y, ys[1]);
    assert_eq!(db_bar.rect.bottom(), ys[2]);
    // The application's call is never answered: its activation lasts to its last message.
    let app_bar = t
        .bars
        .iter()
        .find(|b| b.participant.as_str() == "id2")
        .unwrap();
    assert_eq!(app_bar.rect.y, ys[0]);
    assert_eq!(app_bar.rect.bottom(), ys[4]);
    // The message to itself loops out from the activation's right side.
    assert!(t.messages[3].to_self);
    assert_eq!(t.messages[3].from.x, x("id2") + BAR_WIDTH / 2.0);
    assert!(t.lifelines.iter().all(|l| l.bottom > ys[4]));
}

#[test]
fn a_dragged_message_goes_before_the_first_one_below_it() {
    let eng = ordering();
    let last = eng.connections()[4].id.clone();
    let t = timeline_of(&eng, eng.layout(), None);
    let between_first_two = f64::midpoint(t.messages[0].y(), t.messages[1].y());
    let start = Point::new(0.0, t.messages[4].y());
    let at = Point::new(0.0, between_first_two);
    let moving = Moving {
        id: &last,
        start,
        at,
    };
    let order = ordered(&eng, eng.layout(), Some(moving));
    assert_eq!(order[1].id, last);
    assert_eq!(
        crate::timeline::index_at(
            &eng,
            eng.layout(),
            eng.connections(),
            &last,
            between_first_two
        ),
        1
    );
}

#[test]
fn notes_take_their_place_in_time_beside_and_over_lifelines() {
    use crate::model::NotePlacement;
    use crate::timeline::{LEFT, NOTE_SIDE_GAP};
    let mut eng = ordering();
    let over = eng.add_connection(&"id2".into(), &"id3".into()).unwrap();
    eng.set_connection_props(
        &over,
        SequenceMessage::note(None, Some("Checks the stock first".into())),
    );
    eng.move_connection(&over, 1);
    let left = eng.add_connection(&"id1".into(), &"id1".into()).unwrap();
    eng.set_connection_props(
        &left,
        SequenceMessage::note(Some(NotePlacement::Left), Some("Waits".into())),
    );
    let t = timeline_of(&eng, eng.layout(), None);
    let x = |id: &str| eng.laid(&ElementId::from(id)).unwrap().rect.center().x;
    let note = t.note(&over).unwrap();
    // A little above where the next message would be, which goes below it.
    assert_eq!(note.rect.y, t.messages[0].y() + STEP - 16.0);
    assert_eq!(t.messages[1].y(), note.rect.bottom() + 34.0);
    // Over both lifelines, centred between them, and past each.
    assert!((note.rect.center().x - f64::midpoint(x("id2"), x("id3"))).abs() < 0.01);
    assert!(note.rect.x < x("id2") && note.rect.right() > x("id3"));
    assert_eq!(note.lines, ["Checks the stock first"]);
    // Left of the user, whom the row moves right to make room.
    let beside = t.note(&left).unwrap();
    assert_eq!(beside.rect.right(), x("id1") - NOTE_SIDE_GAP);
    assert!(beside.rect.x >= LEFT);
    // Notes open no activation and aren't messages.
    assert_eq!(t.messages.len(), 5);
    let svg = scene_to_svg("Test", &scene(&eng));
    assert!(svg.contains(">Checks the stock first</text>"));
    assert!(svg.contains(crate::timeline::NOTE_COLORS.fill));
    let drawio = to_drawio(&eng, "Test", None);
    assert!(drawio.contains("shape=note"));
    assert!(drawio.contains("Waits"));
}

#[test]
fn draws_participants_and_lifelines_in_their_colour() {
    let mut eng = ordering();
    eng.replace(&"id2".into(), |mut e| {
        e.props.color = Some(ParticipantColor::Green);
        e
    });
    let svg = scene_to_svg("Test", &scene(&eng));
    assert!(svg.contains(&format!(r#"stroke="{}""#, GREEN.border)));
    assert!(svg.contains(&format!(r#"fill="{}""#, GREEN.fill)));
    assert!(svg.contains(&format!(r#"stroke="{}""#, BLUE.border)));
    assert!(svg.contains("Place order"));
    assert!(svg.contains("stroke-dasharray"));
    let drawio = to_drawio(
        &eng,
        "Test",
        Some(&Heading {
            name: "Orders".into(),
            description: None,
        }),
    );
    assert!(drawio.contains("Place order"));
    assert!(drawio.contains("endArrow=open"));
    assert!(drawio.contains("id2-lifeline"));
    assert!(drawio.contains(GREEN.fill));
}
