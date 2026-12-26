//! Shared `PROPS_DOC` text fragments used by diagram crates so common capabilities (arrow
//! routing, border anchors, perspectives) are documented identically in one place.

/// Shared agent documentation for `sourceAnchor` and `targetAnchor`.
#[macro_export]
macro_rules! anchors_doc {
    () => {
        "sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)"
    };
}

/// Shared agent documentation for arrow `routing`, `vertices`, `sourceAnchor`, and `targetAnchor`.
#[macro_export]
macro_rules! arrow_routing_doc {
    () => {
        concat!(
            "Arrows also take {routing: \"elbow\" (bends at right angles, with rounded corners) | \"curved\" (a smooth curve); omit, or \"straight\", for a straight line, vertices: [{x, y}] (corners the line passes through, in canvas pixels, in order from its start, as Structurizr's vertices: an elbowed line turns at right angles at them, a curved one passes smoothly through them; with corners, each end meets the side of its element facing the nearest corner; [] or null for none), ",
            $crate::anchors_doc!(),
            "}."
        )
    };
}

/// Shared agent documentation prefix for element `perspectives`.
#[macro_export]
macro_rules! perspectives_doc {
    () => {
        "Any element can have perspectives: [{name (≤ 100, each once), value? (≤ 200), color? (\"blue\" | \"green\" | \"red\" | \"yellow\" | \"grey\"; omit for the accent), dashed?: true (a dashed badge border), description? (≤ 1000), url? (http or https)}], views of it from one angle, such as {name: \"Security\", value: \"High\"}; while viewing, choosing one badges each element with its value and fades the "
    };
}
