use hiero_core::engine::{Conn, El};
use hiero_core::highlight::TokenKind;
use hiero_core::model::{ConnectionId, Element, ElementId};

use super::*;
use crate::model::ComponentType;
use crate::model::{
    MessageKind, NotePlacement, Sequence, SequenceKind, SequenceMessage, SequenceProps,
};
use crate::rules::left_to_right;
use crate::timeline::TOP;
use hiero_core::model::Connection;

fn participant(id: &str, kind: SequenceKind, label: &str, x: f64) -> El<Sequence> {
    Element {
        id: ElementId(id.into()),
        kind,
        label: label.into(),
        description: None,
        parent_id: None,
        sub_diagram_id: None,
        tags: Vec::new(),
        props: SequenceProps::default(),
        width: None,
        height: None,
        x,
        y: TOP,
    }
}

fn message(from: &str, to: &str, kind: Option<MessageKind>, label: Option<&str>) -> Conn<Sequence> {
    Connection {
        id: ConnectionId(format!("{from}-{to}")),
        source_id: ElementId(from.into()),
        target_id: ElementId(to.into()),
        tags: Vec::new(),
        props: SequenceMessage {
            kind,
            note_placement: None,
            label: label.map(Into::into),
        },
    }
}

fn note(from: &str, to: &str, placement: Option<NotePlacement>, label: &str) -> Conn<Sequence> {
    Connection {
        id: ConnectionId(format!("note-{from}-{to}")),
        props: SequenceMessage::note(placement, Some(label.into())),
        ..message(from, to, None, None)
    }
}

#[test]
fn writes_the_title_participants_from_left_to_right_and_messages() {
    let mut db = participant("db", SequenceKind::Component, "Orders DB", 520.0);
    db.props.component_type = Some(ComponentType::Database);
    let elements = [
        participant("app", SequenceKind::Application, "Application", 260.0),
        participant("user", SequenceKind::Actor, "User", 40.0),
        db,
    ];
    let messages = [
        message("user", "app", None, Some("Place order")),
        message("app", "app", None, Some("Validate")),
        message("app", "db", Some(MessageKind::Async), Some("Store event")),
        message("app", "user", Some(MessageKind::Return), Some("Receipt")),
        note("user", "user", Some(NotePlacement::Left), "Waits"),
        note("db", "user", None, "All\ndone"),
        note("app", "app", None, "Busy"),
        note("db", "db", Some(NotePlacement::Right), "Stored"),
    ];
    assert_eq!(
        write_dsl("Order Flow", &elements, &messages),
        [
            "Title: Order Flow",
            "",
            "participant User",
            "participant Application",
            "participant Orders DB",
            "",
            "User->Application: Place order",
            "Application->Application: Validate",
            "Application->>Orders DB: Store event",
            "Application-->>User: Receipt",
            "Note left of User: Waits",
            "Note over User,Orders DB: All\\ndone",
            "Note over Application: Busy",
            "Note right of Orders DB: Stored",
            "",
        ]
        .join("\n")
    );
}

#[test]
fn aliases_names_that_cant_stand_as_they_are() {
    let mut worker = participant("c", SequenceKind::Application, "Worker", 480.0);
    worker.description = Some("Runs jobs".into());
    let mut db = participant("d", SequenceKind::Component, "Note taker", 700.0);
    db.props.component_type = Some(ComponentType::Database);
    db.description = Some("Unseen on figures".into());
    let elements = [
        participant("a", SequenceKind::Application, "Order-Service", 40.0),
        participant("b", SequenceKind::Application, "Order-Service", 260.0),
        worker,
        db,
        participant("e", SequenceKind::Actor, "Service \"A\"", 920.0),
    ];
    let messages = [
        message("a", "b", None, Some("Forward")),
        message("c", "d", None, Some("Store")),
        message("e", "a", None, None),
    ];
    assert_eq!(
        write_dsl("", &elements, &messages),
        [
            "participant \"Order-Service as Order_Service\"",
            "participant \"Order-Service as Order_Service_2\"",
            "participant \"Worker\\nRuns jobs as Worker\"",
            "participant \"Note taker as Note_taker\"",
            "participant \"Service 'A' as Service_A\"",
            "",
            "Order_Service->Order_Service_2: Forward",
            "Worker->Note_taker: Store",
            "Service_A->Order_Service: ",
            "",
        ]
        .join("\n")
    );
}

#[test]
fn leaves_out_messages_to_no_one_and_names_ending_in_an_alias() {
    let elements = [
        participant("1", SequenceKind::Actor, "Act as Client", 40.0),
        participant("2", SequenceKind::Application, "API: v1", 260.0),
    ];
    let messages = [message("1", "missing", None, Some("Drop"))];
    assert_eq!(
        write_dsl("Check", &elements, &messages),
        [
            "Title: Check",
            "",
            "participant \"Act as Client as Act_as_Client\"",
            "participant \"API: v1 as API_v1\"",
            "",
        ]
        .join("\n")
    );
}

#[test]
fn reads_titles_participants_messages_and_comments() {
    let text = [
        "# Comment before title",
        "Title: Order Flow",
        "participant \"Web App\\nReact UI as Web\"",
        "participant \"API\" as API # trailing comment",
        "Web->API: Create order #1",
        "API->>Worker: Enqueue",
        "API-->Web: Ack",
        "Worker--API: Internal",
        "Note over Web,API: Shared\\nNote",
        "Web->API: Two\\nlines",
    ]
    .join("\n");
    let parsed = parse_dsl(&text, DashedFilled::Convert).unwrap();
    assert_eq!(parsed.title.as_deref(), Some("Order Flow"));
    assert_eq!(parsed.converted_dashed, 2);
    let p = |key: &str, label: &str, description: Option<&str>| ParsedParticipant {
        key: key.into(),
        label: label.into(),
        description: description.map(Into::into),
    };
    assert_eq!(
        parsed.participants,
        [
            p("Web", "Web App", Some("React UI")),
            p("API", "API", None),
            p("Worker", "Worker", None),
        ]
    );
    let m = |source: &str, target: &str, kind, label: &str, line| ParsedMessage {
        source: source.into(),
        target: target.into(),
        kind,
        placement: None,
        label: Some(label.into()),
        line,
    };
    assert_eq!(
        parsed.messages,
        [
            m("Web", "API", None, "Create order #1", 5),
            m("API", "Worker", Some(MessageKind::Async), "Enqueue", 6),
            m("API", "Web", Some(MessageKind::Return), "Ack", 7),
            m("Worker", "API", Some(MessageKind::Return), "Internal", 8),
            m("Web", "API", Some(MessageKind::Note), "Shared\nNote", 9),
            m("Web", "API", None, "Two\nlines", 10),
        ]
    );
    assert!(parsed.left_out.is_empty());
    let beside = parse_dsl("Note right of A: Hi\nNote left of B:", DashedFilled::Error)
        .unwrap()
        .messages;
    assert_eq!(beside[0].placement, Some(NotePlacement::Right));
    assert_eq!(
        (beside[0].source.as_str(), beside[0].target.as_str()),
        ("A", "A")
    );
    assert_eq!(beside[1].placement, Some(NotePlacement::Left));
    assert_eq!(beside[1].label, None);
}

#[test]
fn what_it_writes_reads_back() {
    let mut worker = participant("w", SequenceKind::Application, "Order-Service", 260.0);
    worker.description = Some("Takes orders".into());
    let elements = [participant("u", SequenceKind::Actor, "User", 40.0), worker];
    let messages = [
        message("u", "w", None, Some("Order: 2 cakes")),
        message("w", "u", Some(MessageKind::Return), None),
        note("w", "u", None, "Two\nlines"),
    ];
    let parsed = parse_dsl(
        &write_dsl("Flow", &elements, &messages),
        DashedFilled::Error,
    )
    .unwrap();
    assert_eq!(parsed.title.as_deref(), Some("Flow"));
    assert_eq!(parsed.participants[1].label, "Order-Service");
    assert_eq!(
        parsed.participants[1].description.as_deref(),
        Some("Takes orders")
    );
    assert_eq!(parsed.messages[0].label.as_deref(), Some("Order: 2 cakes"));
    assert_eq!(parsed.messages[1].kind, Some(MessageKind::Return));
    assert_eq!(parsed.messages[1].label, None);
    let over = &parsed.messages[2];
    assert_eq!(over.kind, Some(MessageKind::Note));
    assert_eq!(
        (over.source.as_str(), over.target.as_str()),
        ("User", "Order_Service")
    );
    assert_eq!(over.label.as_deref(), Some("Two\nlines"));
}

#[test]
fn marks_dashed_arrows_with_a_filled_head_as_errors_when_typed() {
    let text = "participant User\nparticipant App\nUser->\nUser-->App: Done";
    let error = parse_dsl(text, DashedFilled::Error).unwrap_err();
    assert_eq!(error.line, Some(3));
    let live = find_dashed_filled(text).unwrap();
    assert_eq!(live.line, Some(4));
    assert!(
        live.message
            .contains("Dashed arrows with a filled head (-->)")
    );
    assert!(live.message.contains("at line 4;"));
    assert_eq!(find_dashed_filled("User-->>App: Done"), None);
}

#[test]
fn says_where_it_cant_be_read() {
    let error = |text: &str| parse_dsl(text, DashedFilled::Convert).unwrap_err();
    assert_eq!(error("A->B: ok\nA B").line, Some(2));
    assert!(error("participant \"A").message.contains("Unclosed quote"));
    assert!(
        error("Note left of A,B: x")
            .message
            .contains("Only \"Note over\"")
    );
    assert!(error("A->B").message.contains("Expected \":\""));
    assert!(
        error(&format!("A->B: {}", "x".repeat(101)))
            .message
            .contains("at most 100")
    );
}

#[test]
fn keeps_matching_participants_and_adds_applications() {
    let mut eng = crate::test_engine();
    let user = eng.elements()[0].id.clone();
    eng.replace(&user, |mut e| {
        e.props.color = Some(crate::model::ParticipantColor::Green);
        e
    });
    let parsed = parse_dsl(
        "Title: Flow\nUser->Application: Hello\nApplication->Billing: Charge\nBilling-->>User: Paid",
        DashedFilled::Error,
    )
    .unwrap();
    apply(&mut eng, &parsed);
    let elements = eng.elements();
    let names: Vec<_> = left_to_right(elements)
        .into_iter()
        .map(|i| (elements[i].label.as_str(), elements[i].kind))
        .collect();
    assert_eq!(
        names,
        [
            ("User", SequenceKind::Actor),
            ("Application", SequenceKind::Application),
            ("Billing", SequenceKind::Application),
        ]
    );
    assert_eq!(elements[0].id, user);
    assert_eq!(
        elements[0].props.color,
        Some(crate::model::ParticipantColor::Green)
    );
    assert_eq!(eng.connections().len(), 3);
    assert_eq!(eng.connections()[2].props.kind, Some(MessageKind::Return));
    // In a row, one after another.
    let xs: Vec<f64> = left_to_right(elements)
        .into_iter()
        .map(|i| elements[i].x)
        .collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn every_character_is_in_a_highlighted_piece() {
    let sample = "Title: Demo\n# comment\nparticipant \"User\" as U\nU->>App: Line 1\\nLine 2\nNote over U: Note\n  App-->>U: ok # not a comment\n";
    let tokens = highlight(sample);
    assert_eq!(
        tokens.iter().map(|t| t.text.as_str()).collect::<String>(),
        sample
    );
    let has = |kind, text: &str| {
        tokens
            .iter()
            .any(|t| t.kind == Some(kind) && t.text == text)
    };
    assert!(has(TokenKind::Keyword, "Title"));
    assert!(has(TokenKind::Keyword, "as"));
    assert!(has(TokenKind::Keyword, "Note over"));
    assert!(has(TokenKind::Comment, "# comment"));
    assert!(has(TokenKind::Operator, "->>"));
    assert!(has(TokenKind::String, "\"User\""));
}
