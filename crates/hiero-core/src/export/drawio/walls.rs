//! The draw.io stencils of the small firewalls on zones' edges.

use std::sync::LazyLock;

use super::{fmt_num, pack_stencil};
use crate::figures::firewall::{LOW, UPRIGHT, Wall};
use crate::geometry::round2;

/// A wall's stencils: with black mortar, and with white.
type Stencils = LazyLock<[String; 2]>;

static LOW_STENCILS: Stencils = LazyLock::new(|| stencils(LOW, "ArchHiero low firewall"));
static UPRIGHT_STENCILS: Stencils =
    LazyLock::new(|| stencils(UPRIGHT, "ArchHiero vertical low firewall"));

/// The stencil of the firewall on a zone's top or bottom edge, its mortar black or `white`.
pub(super) fn low_firewall(white: bool) -> &'static str {
    &LOW_STENCILS[usize::from(white)]
}

/// The stencil of the firewall on a zone's left or right edge, its mortar black or `white`.
pub(super) fn upright_firewall(white: bool) -> &'static str {
    &UPRIGHT_STENCILS[usize::from(white)]
}

fn stencils(wall: Wall, name: &str) -> [String; 2] {
    let (size, body) = (wall.size(), wall.body());
    let n = |v: f64| fmt_num(round2(v));
    let lines: String = wall
        .mortar()
        .iter()
        .map(|s| {
            format!(
                r#"<move x="{}" y="{}"/><line x="{}" y="{}"/>"#,
                n(s.from.x),
                n(s.from.y),
                n(s.to.x),
                n(s.to.y)
            )
        })
        .collect();
    ["#000000", "#ffffff"].map(|mortar| {
        pack_stencil(&format!(
            concat!(
                r#"<shape name="{}" w="{}" h="{}" aspect="variable" strokewidth="inherit">"#,
                "<connections/>",
                r#"<background><rect x="{}" y="{}" w="{}" h="{}"/></background>"#,
                r#"<foreground><fillstroke/><strokewidth width="{}"/><strokecolor color="{}"/>"#,
                "<path>{}</path><stroke/></foreground></shape>"
            ),
            name,
            n(size.width),
            n(size.height),
            n(body.x),
            n(body.y),
            n(body.width),
            n(body.height),
            n(wall.mortar_width),
            mortar,
            lines
        ))
    })
}
