//! A layered layout, for diagrams that come without positions, such as a Structurizr workspace
//! written in its DSL, or that are to be tidied. Elements are put in ranks, so arrows run one
//! way, from rank to rank, either down, up, right, or left, after Sugiyama et al.:
//!
//! 1. Ranks: each element a rank after what points to it, then moved, where that's allowed, to
//!    shorten its arrows, so arrows skip as few ranks as they can. Two elements that the same
//!    thing points to, one pointing to the other, go side by side, their arrow running sideways.
//! 2. Bends: an arrow that skips ranks gets a hidden bend in each rank it crosses, which takes up
//!    room like a thin element, so the rank keeps a gap for it.
//! 3. Order: each rank ordered by where what it's joined to is, sweeping down and up the ranks,
//!    then neighbours swapped wherever that uncrosses arrows, keeping the order with the fewest
//!    crossings.
//! 4. Positions: each element pulled across its rank towards what it's joined to, and a long
//!    arrow's bends most of all, so arrows run as straight as they can and a long one keeps a
//!    straight lane, with elements kept apart.
//!
//! Elements in a container, such as a C4 boundary, are laid out inside it first, and the
//! container, then sized to fit them, is laid out among its own siblings as one element. Arrows
//! that leave a container count, among its siblings, as the container's, pulling it into line
//! with what they join inside it, and inside it they pull what they join towards where the
//! other end was the time before: the whole layout is worked out a few times. It's also tried
//! with each group's members in a few different orders, which are the same each time, and the
//! tidiest is kept: the one whose arrows, drawn straight, cross each other and run through
//! elements least. Everything is on the grid.
//!
//! [`tidiest_layout`] lays a diagram out both down and across the page, keeping the tidier, and
//! [`untidiness_of`] scores any layout, so one laid out by hand can be kept where it's as tidy.
//! This follows the prototype's `c4-auto-layout.ts`, so both lay a diagram out alike.

use std::collections::{HashMap, HashSet};

use crate::geometry::{GRID, Point, Rect};
use crate::layout::MIN_CONTAINER_SIZE;

/// Which way arrows run, from rank to rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutDirection {
    TopBottom,
    BottomTop,
    LeftRight,
    RightLeft,
}

impl LayoutDirection {
    /// As Structurizr names it, such as "TopBottom".
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "TopBottom" => Self::TopBottom,
            "BottomTop" => Self::BottomTop,
            "LeftRight" => Self::LeftRight,
            "RightLeft" => Self::RightLeft,
            _ => return None,
        })
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::LeftRight | Self::RightLeft)
    }

    fn reversed(self) -> bool {
        matches!(self, Self::BottomTop | Self::RightLeft)
    }
}

/// An element to place, of a fixed size unless it holds others.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutNode {
    pub id: String,
    pub width: f64,
    pub height: f64,
    /// The container it's in, which must be one of the nodes.
    pub parent_id: Option<String>,
    /// For a container: the height of its header, above what it holds.
    pub header: f64,
    /// For a container: the gap it keeps round what it holds.
    pub padding: f64,
    /// For a container: the space it keeps below what it holds, such as for its name.
    pub footer: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutEdge {
    pub source_id: String,
    pub target_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOptions {
    pub direction: LayoutDirection,
    /// The gap between ranks, in pixels.
    pub rank_separation: f64,
    /// The gap between elements in the same rank, in pixels.
    pub node_separation: f64,
    /// Where the drawing's top-left corner goes.
    pub origin: Point,
}

/// The gaps the layout keeps, at least, for the text on arrows, and where drawings start: two
/// grid steps in from the canvas's corner.
pub const RANK_SEPARATION: f64 = 120.0;
pub const NODE_SEPARATION: f64 = 60.0;
pub const ORIGIN: Point = Point::new(GRID * 2.0, GRID * 2.0);

/// How many times the whole layout is worked out. Each time after the first, what's inside a
/// container is arranged knowing where what its arrows join outside it was the time before.
const PASSES: usize = 4;
/// How many times the layout is tried, the first time in the order the elements were given,
/// and after that in a different order each time, keeping the tidiest.
const ATTEMPTS: u32 = 8;
/// How many times ranks are tightened, at most.
const RANK_SWEEPS: usize = 30;
/// How many times the order within ranks is improved, down and then up.
const ORDER_SWEEPS: usize = 24;
/// How many times positions across ranks are improved, alternately down and up.
const PLACEMENT_SWEEPS: usize = 80;
/// How much untidier a drawing counts for each time it's taller than it's wide, beyond square.
const TALLNESS: f64 = 4.0;
/// The directions a whole diagram is tried in, the first preferred where they're as tidy.
pub const DIRECTIONS: [LayoutDirection; 2] =
    [LayoutDirection::TopBottom, LayoutDirection::LeftRight];

/// How hard a piece of an arrow pulls its ends into line.
const PULL_ELEMENTS: f64 = 1.0;
const PULL_END: f64 = 2.0;
const PULL_BENDS: f64 = 8.0;
const PULL_OUTSIDE: f64 = 1.0;

/// JavaScript's `Math.round`: halves go up.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn up_to_grid(v: f64) -> f64 {
    (v / GRID).ceil() * GRID
}

fn snap_point(p: Point) -> Point {
    Point::new(js_round(p.x / GRID) * GRID, js_round(p.y / GRID) * GRID)
}

/// A piece of an arrow, from an element or bend in one rank to one in the next.
#[derive(Debug, Clone)]
struct Link {
    upper: String,
    lower: String,
    weight: f64,
    upper_offset: f64,
    lower_offset: f64,
}

struct Layers {
    ranks: Vec<Vec<String>>,
    links: Vec<Link>,
    bends: HashSet<String>,
    /// Elements joined by a sideways arrow, each way, in the order they were paired.
    partner: Vec<(String, String)>,
}

impl Layers {
    fn partner_of(&self, id: &str) -> Option<&str> {
        self.partner
            .iter()
            .find(|(a, _)| a == id)
            .map(|(_, b)| b.as_str())
    }
}

/// Where something outside a group, joined to one of its members, is.
#[derive(Debug, Clone)]
struct Anchor {
    member: String,
    across: Option<f64>,
    along: f64,
    offset: f64,
}

struct Context<'a> {
    by_id: &'a HashMap<String, &'a LayoutNode>,
    children_of: &'a [(Option<String>, Vec<String>)],
    edges: &'a [LayoutEdge],
    options: LayoutOptions,
    relative: HashMap<String, Rect>,
    previous: Option<&'a HashMap<String, Rect>>,
}

fn children<'a>(
    children_of: &'a [(Option<String>, Vec<String>)],
    parent: Option<&str>,
) -> &'a [String] {
    children_of
        .iter()
        .find(|(p, _)| p.as_deref() == parent)
        .map_or(&[], |(_, ids)| ids.as_slice())
}

fn children_by_parent(
    nodes: &[&LayoutNode],
    by_id: &HashMap<String, &LayoutNode>,
) -> Vec<(Option<String>, Vec<String>)> {
    let mut out: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for node in nodes {
        let parent = node.parent_id.clone().filter(|p| by_id.contains_key(p));
        match out.iter_mut().find(|(p, _)| *p == parent) {
            Some((_, ids)) => ids.push(node.id.clone()),
            None => out.push((parent, vec![node.id.clone()])),
        }
    }
    out
}

/// Where each of `nodes` goes, by id. A container is given the size that holds what's in it,
/// but no smaller than its own nor than `MIN_CONTAINER_SIZE`.
pub fn layered_layout(
    nodes: &[LayoutNode],
    edges: &[LayoutEdge],
    options: LayoutOptions,
) -> HashMap<String, Rect> {
    let by_id: HashMap<String, &LayoutNode> = nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let all: Vec<&LayoutNode> = nodes.iter().collect();
    let children_of = children_by_parent(&all, &by_id);
    let gridded = LayoutOptions {
        origin: snap_point(options.origin),
        rank_separation: up_to_grid(options.rank_separation),
        node_separation: up_to_grid(options.node_separation),
        ..options
    };
    let mut best: Option<(HashMap<String, Rect>, f64)> = None;
    for attempt in 0..ATTEMPTS {
        if best.as_ref().is_some_and(|(_, score)| *score == 0.0) {
            break;
        }
        // The first time in the order given; after that, each group's members shuffled.
        let mut random = Seeded::new(attempt);
        let order: Vec<(Option<String>, Vec<String>)> = if attempt == 0 {
            children_of.clone()
        } else {
            children_of
                .iter()
                .map(|(parent, ids)| (parent.clone(), shuffled(ids, &mut random)))
                .collect()
        };
        let top: Vec<String> = children(&order, None).to_vec();
        let mut previous: Option<HashMap<String, Rect>> = None;
        for _ in 0..PASSES {
            let mut context = Context {
                by_id: &by_id,
                children_of: &order,
                edges,
                options: gridded,
                relative: HashMap::new(),
                previous: previous.as_ref(),
            };
            lay_out_group(None, &top, &mut context);
            // The absolute positions: each group's members offset by where its container is.
            let mut placed = HashMap::new();
            place(&top, gridded.origin, &context, &order, &mut placed);
            let score = untidiness(&placed, &by_id, &order, edges);
            if best.as_ref().is_none_or(|(_, s)| score < *s) {
                best = Some((placed.clone(), score));
            }
            if score == 0.0 || edges.is_empty() {
                break;
            }
            previous = Some(placed);
        }
        if edges.is_empty() {
            break;
        }
    }
    best.map(|(placed, _)| placed).unwrap_or_default()
}

fn place(
    ids: &[String],
    offset: Point,
    context: &Context<'_>,
    order: &[(Option<String>, Vec<String>)],
    placed: &mut HashMap<String, Rect>,
) {
    for id in ids {
        let rect = context.relative[id];
        let at = Rect::new(
            offset.x + rect.x,
            offset.y + rect.y,
            rect.width,
            rect.height,
        );
        placed.insert(id.clone(), at);
        let node = context.by_id[id];
        let inner = children(order, Some(id));
        if !inner.is_empty() {
            place(
                inner,
                Point::new(at.x + node.padding, at.y + node.header),
                context,
                order,
                placed,
            );
        }
    }
}

/// How untidy `placed`, where each of `nodes` is, is, lower being tidier: how many of `edges`,
/// drawn straight between their elements' middles, cross, twice how many elements they run
/// through, other than those they join or that hold them, twice how many pairs of elements
/// overlap, and more the taller the drawing is than it's wide.
pub fn untidiness_of(
    nodes: &[LayoutNode],
    edges: &[LayoutEdge],
    placed: &HashMap<String, Rect>,
) -> f64 {
    let kept: Vec<&LayoutNode> = nodes
        .iter()
        .filter(|n| placed.contains_key(&n.id))
        .collect();
    let by_id: HashMap<String, &LayoutNode> = kept.iter().map(|n| (n.id.clone(), *n)).collect();
    let children_of = children_by_parent(&kept, &by_id);
    let leaves: Vec<Rect> = kept
        .iter()
        .filter(|n| children(&children_of, Some(&n.id)).is_empty())
        .map(|n| placed[&n.id])
        .collect();
    let mut overlapping = 0.0;
    for (i, a) in leaves.iter().enumerate() {
        for b in &leaves[i + 1..] {
            if a.overlaps(b) {
                overlapping += 1.0;
            }
        }
    }
    let rects: Vec<Rect> = kept.iter().map(|n| placed[&n.id]).collect();
    let width = rects
        .iter()
        .map(Rect::right)
        .fold(f64::NEG_INFINITY, f64::max)
        - rects.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let height = rects
        .iter()
        .map(Rect::bottom)
        .fold(f64::NEG_INFINITY, f64::max)
        - rects.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let tallness = if width > 0.0 {
        (height / width - 1.0).max(0.0)
    } else {
        0.0
    };
    untidiness(placed, &by_id, &children_of, edges) + overlapping * 2.0 + tallness * TALLNESS
}

/// `nodes` laid out by [`layered_layout`] in each of `directions`, keeping whichever is tidier
/// by [`untidiness_of`], the first where they're as tidy, with how untidy that is.
pub fn tidiest_layout(
    nodes: &[LayoutNode],
    edges: &[LayoutEdge],
    spacing: LayoutOptions,
    directions: &[LayoutDirection],
) -> (HashMap<String, Rect>, f64) {
    let mut best: Option<(HashMap<String, Rect>, f64)> = None;
    for direction in directions {
        let placed = layered_layout(
            nodes,
            edges,
            LayoutOptions {
                direction: *direction,
                ..spacing
            },
        );
        let score = untidiness_of(nodes, edges, &placed);
        if best.as_ref().is_none_or(|(_, s)| score < *s) {
            best = Some((placed, score));
        }
    }
    best.unwrap_or_default()
}

/// An edge between two members, and the elements, in or the same as them, that it joins.
struct Joined {
    source: String,
    target: String,
    from: String,
    to: String,
}

/// An edge between a member, or something in it, and something outside the group.
struct Leaving {
    member: String,
    inside: String,
    outside: String,
    coming_in: bool,
}

#[derive(Debug, Clone, Copy)]
struct Size2 {
    width: f64,
    height: f64,
}

/// Lays out `members`, siblings in `container` or at the top, after laying out what each of
/// them holds. Adds each one's position, from the group's top left, and size to `relative`, and
/// returns the size of the whole group.
fn lay_out_group(container: Option<&str>, members: &[String], context: &mut Context<'_>) -> Size2 {
    let options = context.options;
    let mut sizes: HashMap<String, Size2> = HashMap::new();
    for id in members {
        let node = context.by_id[id];
        let inner_ids = children(context.children_of, Some(id)).to_vec();
        if inner_ids.is_empty() {
            sizes.insert(
                id.clone(),
                Size2 {
                    width: up_to_grid(node.width),
                    height: up_to_grid(node.height),
                },
            );
            continue;
        }
        let inner = lay_out_group(Some(id), &inner_ids, context);
        sizes.insert(
            id.clone(),
            Size2 {
                width: up_to_grid(
                    node.width
                        .max(MIN_CONTAINER_SIZE.width)
                        .max(inner.width + node.padding * 2.0),
                ),
                height: up_to_grid(
                    node.height
                        .max(MIN_CONTAINER_SIZE.height)
                        .max(node.header + inner.height + node.padding + node.footer),
                ),
            },
        );
    }
    let horizontal = options.direction.horizontal();
    let reversed = options.direction.reversed();
    let along = |s: Size2| if horizontal { s.width } else { s.height };
    let across = |s: Size2| if horizontal { s.height } else { s.width };
    let across_start = |p: Point| if horizontal { p.y } else { p.x };
    let along_start = |p: Point| if horizontal { p.x } else { p.y };
    let rect_size = |r: &Rect| Size2 {
        width: r.width,
        height: r.height,
    };

    // Where `endpoint`, in `member` or `member` itself, is across, from the member's middle.
    let by_id = context.by_id;
    let offset_in = |relative: &HashMap<String, Rect>, member: &str, endpoint: &str| -> f64 {
        if endpoint == member {
            return 0.0;
        }
        let mut at = across(rect_size(&relative[endpoint])) / 2.0;
        let mut id = endpoint.to_owned();
        while id != member {
            let parent = by_id[&id].parent_id.clone().unwrap_or_default();
            let rect = relative[&id];
            let parent_node = by_id[&parent];
            at += across_start(Point::new(rect.x, rect.y))
                + if horizontal {
                    parent_node.header
                } else {
                    parent_node.padding
                };
            id = parent;
        }
        at - across(sizes[member]) / 2.0
    };

    let (inner, outer) = group_edges(members, by_id, context.edges);
    let mut offsets: HashMap<(String, String), Vec<f64>> = HashMap::new();
    for e in &inner {
        let a = offset_in(&context.relative, &e.source, &e.from);
        let b = offset_in(&context.relative, &e.target, &e.to);
        offsets
            .entry((e.source.clone(), e.target.clone()))
            .or_default()
            .push(a);
        offsets
            .entry((e.target.clone(), e.source.clone()))
            .or_default()
            .push(b);
    }
    let offset_of = |member: &str, other: &str| -> f64 {
        offsets
            .get(&(member.to_owned(), other.to_owned()))
            .map_or(0.0, |all| all.iter().sum::<f64>() / all.len() as f64)
    };

    // Where what members join outside the group was, from the group's start, the time before.
    let frame = frame_of(container, members, context);
    let anchors: Vec<Anchor> = outer
        .iter()
        .map(|l| {
            let offset = offset_in(&context.relative, &l.member, &l.inside);
            let at = context.previous.and_then(|p| p.get(&l.outside));
            match (frame, at) {
                (Some(frame), Some(at)) => {
                    let middle = at.center();
                    let fraction = ((along_start(middle) - frame.along) / frame.length.max(1.0))
                        .clamp(0.0, 1.0);
                    Anchor {
                        member: l.member.clone(),
                        across: Some(across_start(middle) - frame.across),
                        along: if reversed { 1.0 - fraction } else { fraction },
                        offset,
                    }
                }
                _ => Anchor {
                    member: l.member.clone(),
                    across: None,
                    along: if l.coming_in { 0.0 } else { 1.0 },
                    offset,
                },
            }
        })
        .collect();

    let mut pairs: Vec<(String, String)> = Vec::new();
    for e in &inner {
        let pair = (e.source.clone(), e.target.clone());
        if !pairs.contains(&pair) {
            pairs.push(pair);
        }
    }
    let ranked = rank_members(members, &pairs, &anchors);
    let mut layers = with_bends(&ranked.ranks, &ranked.edges, &offset_of);
    for (source, target) in &ranked.flat {
        layers.partner.push((source.clone(), target.clone()));
        layers.partner.push((target.clone(), source.clone()));
    }
    let breadth_of = |layers: &Layers, id: &str| {
        if layers.bends.contains(id) {
            0.0
        } else {
            across(sizes[id])
        }
    };
    // Elements side by side, joined by a sideways arrow, keep the room between ranks, for its text.
    let separation = |layers: &Layers, a: &str, b: &str| {
        if layers.partner_of(a) == Some(b) {
            options.node_separation.max(options.rank_separation)
        } else {
            options.node_separation
        }
    };
    order_layers(&mut layers, members, &anchors, frame.map(|f| f.breadth));
    let centres = place_across(&layers, &breadth_of, &separation, &anchors);

    // Each element's start across its rank, on the grid and still apart.
    let mut element_ranks: Vec<Vec<String>> = layers
        .ranks
        .iter()
        .map(|rank| {
            rank.iter()
                .filter(|id| !layers.bends.contains(*id))
                .cloned()
                .collect()
        })
        .collect();
    let mut starts: Vec<(String, f64)> = Vec::new();
    for rank in &element_ranks {
        let mut next = f64::NEG_INFINITY;
        for (i, id) in rank.iter().enumerate() {
            let wanted = centres[id] - breadth_of(&layers, id) / 2.0;
            let min = if i > 0 {
                next + separation(&layers, &rank[i - 1], id)
            } else {
                next
            };
            let start = min.max(js_round(wanted / GRID) * GRID);
            starts.push((id.clone(), start));
            next = start + breadth_of(&layers, id);
        }
    }
    // Moved so the group starts at its start.
    let first = starts.iter().map(|(_, s)| *s).fold(f64::INFINITY, f64::min);
    let breadth = starts
        .iter()
        .map(|(id, s)| s - first + breadth_of(&layers, id))
        .fold(0.0, f64::max);
    let start_of: HashMap<&str, f64> = starts.iter().map(|(id, s)| (id.as_str(), *s)).collect();

    if reversed {
        element_ranks.reverse();
    }
    let rank_depth: Vec<f64> = element_ranks
        .iter()
        .map(|rank| rank.iter().map(|id| along(sizes[id])).fold(0.0, f64::max))
        .collect();
    let mut depth = 0.0;
    let count = element_ranks.len();
    for (r, rank) in element_ranks.iter().enumerate() {
        // Each element centred along its rank.
        for id in rank {
            let size = sizes[id];
            let offset = up_to_grid((rank_depth[r] - along(size)) / 2.0);
            let at = start_of[id.as_str()] - first;
            let rect = if horizontal {
                Rect::new(depth + offset, at, size.width, size.height)
            } else {
                Rect::new(at, depth + offset, size.width, size.height)
            };
            context.relative.insert(id.clone(), rect);
        }
        depth += rank_depth[r]
            + if r + 1 < count {
                options.rank_separation
            } else {
                0.0
            };
    }
    if horizontal {
        Size2 {
            width: depth,
            height: breadth,
        }
    } else {
        Size2 {
            width: breadth,
            height: depth,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    across: f64,
    along: f64,
    breadth: f64,
    length: f64,
}

/// Where the group of `members` in `container` started, across and along, and how broad and
/// long it was, the time before, if there was one.
fn frame_of(container: Option<&str>, members: &[String], context: &Context<'_>) -> Option<Frame> {
    let previous = context.previous?;
    let horizontal = context.options.direction.horizontal();
    let start = match container {
        Some(c) => {
            let rect = previous.get(c)?;
            let node = context.by_id[c];
            Point::new(rect.x + node.padding, rect.y + node.header)
        }
        None => context.options.origin,
    };
    let rects: Vec<&Rect> = members.iter().filter_map(|id| previous.get(id)).collect();
    let right = rects
        .iter()
        .map(|r| r.right())
        .fold(f64::NEG_INFINITY, f64::max)
        - start.x;
    let bottom = rects
        .iter()
        .map(|r| r.bottom())
        .fold(f64::NEG_INFINITY, f64::max)
        - start.y;
    Some(if horizontal {
        Frame {
            across: start.y,
            along: start.x,
            breadth: bottom,
            length: right,
        }
    } else {
        Frame {
            across: start.x,
            along: start.y,
            breadth: right,
            length: bottom,
        }
    })
}

/// The edges between `members`: one from or to something inside a member counts as that
/// member's, and one within a member doesn't count. Edges leaving the group are given apart.
fn group_edges(
    members: &[String],
    by_id: &HashMap<String, &LayoutNode>,
    edges: &[LayoutEdge],
) -> (Vec<Joined>, Vec<Leaving>) {
    let member_set: HashSet<&str> = members.iter().map(String::as_str).collect();
    let member_of = |id: &str| -> Option<String> {
        let mut seen = HashSet::new();
        let mut at = Some(id.to_owned());
        while let Some(current) = at {
            if !seen.insert(current.clone()) {
                return None;
            }
            if member_set.contains(current.as_str()) {
                return Some(current);
            }
            at = by_id.get(&current).and_then(|n| n.parent_id.clone());
        }
        None
    };
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for e in edges {
        if !by_id.contains_key(&e.source_id) || !by_id.contains_key(&e.target_id) {
            continue;
        }
        let source = member_of(&e.source_id);
        let target = member_of(&e.target_id);
        match (source, target) {
            (Some(source), Some(target)) => {
                if source != target {
                    inner.push(Joined {
                        source,
                        target,
                        from: e.source_id.clone(),
                        to: e.target_id.clone(),
                    });
                }
            }
            (Some(source), None) if !is_within(&e.target_id, &source, by_id) => {
                outer.push(Leaving {
                    member: source,
                    inside: e.source_id.clone(),
                    outside: e.target_id.clone(),
                    coming_in: false,
                });
            }
            (None, Some(target)) if !is_within(&e.source_id, &target, by_id) => {
                outer.push(Leaving {
                    member: target,
                    inside: e.target_id.clone(),
                    outside: e.source_id.clone(),
                    coming_in: true,
                });
            }
            _ => {}
        }
    }
    (inner, outer)
}

/// Whether `container` holds `id`, however deep, or is it.
fn is_within(container: &str, id: &str, by_id: &HashMap<String, &LayoutNode>) -> bool {
    let mut seen = HashSet::new();
    let mut at = Some(id.to_owned());
    while let Some(current) = at {
        if current == container {
            return true;
        }
        if !seen.insert(current.clone()) {
            return false;
        }
        at = by_id.get(&current).and_then(|n| n.parent_id.clone());
    }
    false
}

struct Ranked {
    ranks: Vec<Vec<String>>,
    edges: Vec<(String, String)>,
    flat: Vec<(String, String)>,
}

/// `members` in ranks, with `edges` turned round where that breaks loops, so each runs from an
/// earlier rank to a later one, or sideways within one. Members joined to nothing fill the
/// ranks with fewest elements. An arrow between two members that something else points to both
/// of, or that both point to the same thing, may run sideways, joining them side by side.
fn rank_members(members: &[String], edges: &[(String, String)], anchors: &[Anchor]) -> Ranked {
    let mut oriented: Vec<(String, String)> = Vec::new();
    for e in acyclic(members, edges) {
        if !oriented.contains(&e) {
            oriented.push(e);
        }
    }
    let joins: HashSet<(String, String)> = oriented.iter().cloned().collect();
    let has = |a: &str, b: &str| joins.contains(&(a.to_owned(), b.to_owned()));
    let shared = |(b, c): &(String, String), points_to: bool| {
        members.iter().any(|x| {
            x != b
                && x != c
                && if points_to {
                    has(x, b) && has(x, c)
                } else {
                    has(b, x) && has(c, x)
                }
        })
    };
    // Those between what the same thing points to first, so what uses both stays above them.
    let candidates: Vec<(String, String)> = oriented
        .iter()
        .filter(|e| shared(e, true))
        .chain(
            oriented
                .iter()
                .filter(|e| !shared(e, true) && shared(e, false)),
        )
        .cloned()
        .collect();
    let touched: HashSet<&str> = oriented
        .iter()
        .flat_map(|(a, b)| [a.as_str(), b.as_str()])
        .collect();
    let mut outside: HashMap<String, Vec<f64>> = HashMap::new();
    for a in anchors {
        outside.entry(a.member.clone()).or_default().push(a.along);
    }
    let loose: Vec<String> = members
        .iter()
        .filter(|id| !touched.contains(id.as_str()) && !outside.contains_key(*id))
        .cloned()
        .collect();
    let joined: Vec<String> = members
        .iter()
        .filter(|id| !loose.contains(id))
        .cloned()
        .collect();

    let mut sideways: HashSet<(String, String)> = HashSet::new();
    let mut paired: HashSet<String> = HashSet::new();
    let rank_without = |sideways: &HashSet<(String, String)>| {
        let kept: Vec<(String, String)> = oriented
            .iter()
            .filter(|e| !sideways.contains(*e))
            .cloned()
            .collect();
        rank_by(members, &joined, &kept, &outside)
    };
    let mut rank = rank_without(&sideways);
    for (b, c) in &candidates {
        if paired.contains(b) || paired.contains(c) {
            continue;
        }
        sideways.insert((b.clone(), c.clone()));
        let tried = rank_without(&sideways);
        if tried[b] == tried[c] {
            paired.insert(b.clone());
            paired.insert(c.clone());
            rank = tried;
        } else {
            sideways.remove(&(b.clone(), c.clone()));
        }
    }
    // Those that later ones moved apart run as usual after all.
    loop {
        let mut changed = false;
        for (b, c) in &candidates {
            let key = (b.clone(), c.clone());
            if sideways.contains(&key) && rank[b] != rank[c] {
                sideways.remove(&key);
                changed = true;
            }
        }
        if !changed {
            break;
        }
        rank = rank_without(&sideways);
    }
    let flat: Vec<(String, String)> = candidates
        .iter()
        .filter(|e| sideways.contains(*e))
        .cloned()
        .collect();

    let mut used: Vec<i64> = Vec::new();
    for id in &joined {
        if !used.contains(&rank[id]) {
            used.push(rank[id]);
        }
    }
    used.sort_unstable();
    let mut ranks: Vec<Vec<String>> = used.iter().map(|_| Vec::new()).collect();
    for id in &joined {
        let at = used.iter().position(|r| *r == rank[id]).unwrap_or(0);
        ranks[at].push(id.clone());
    }
    let per_rank = ((members.len() as f64).sqrt().ceil() as usize).max(4);
    for id in loose {
        let roomy = ranks
            .iter_mut()
            .filter(|r| r.len() < per_rank)
            .reduce(|fewest, r| if r.len() < fewest.len() { r } else { fewest });
        match roomy {
            Some(r) => r.push(id),
            None => ranks.push(vec![id]),
        }
    }
    let edges = oriented
        .iter()
        .filter(|e| !sideways.contains(*e))
        .cloned()
        .collect();
    Ranked { ranks, edges, flat }
}

/// Each of `joined`'s rank, a rank after the furthest of `members` that points to it by
/// `edges`, then moved, between what points to it and what it points to, to where its arrows,
/// and those to what's `outside` the group, are shortest.
fn rank_by(
    members: &[String],
    joined: &[String],
    edges: &[(String, String)],
    outside: &HashMap<String, Vec<f64>>,
) -> HashMap<String, i64> {
    let mut outgoing: HashMap<&str, Vec<&str>> =
        members.iter().map(|id| (id.as_str(), Vec::new())).collect();
    let mut incoming: HashMap<&str, Vec<&str>> =
        members.iter().map(|id| (id.as_str(), Vec::new())).collect();
    for (source, target) in edges {
        if let Some(o) = outgoing.get_mut(source.as_str()) {
            o.push(target.as_str());
        }
        if let Some(i) = incoming.get_mut(target.as_str()) {
            i.push(source.as_str());
        }
    }
    let mut rank: HashMap<String, i64> = members.iter().map(|id| (id.clone(), 0)).collect();
    for id in topological_order(members, &outgoing) {
        let from = rank[id.as_str()];
        for target in &outgoing[id.as_str()] {
            let r = rank.get_mut(*target).expect("a member");
            *r = (*r).max(from + 1);
        }
    }
    for _ in 0..RANK_SWEEPS {
        let last = joined.iter().map(|id| rank[id]).max().unwrap_or(0).max(0);
        let mut moved = false;
        for id in joined {
            let above: Vec<i64> = incoming[id.as_str()].iter().map(|o| rank[*o]).collect();
            let below: Vec<i64> = outgoing[id.as_str()].iter().map(|o| rank[*o]).collect();
            let lowest = above.iter().max().map_or(0, |m| m + 1);
            let highest = below.iter().min().map_or(last, |m| m - 1);
            let mut wanted: Vec<i64> = above
                .iter()
                .map(|r| r + 1)
                .chain(below.iter().map(|r| r - 1))
                .chain(
                    outside
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(|f| js_round(f * last as f64) as i64),
                )
                .collect();
            if wanted.is_empty() {
                continue;
            }
            wanted.sort_unstable();
            // Any rank between the two middle ones is as short; the nearest is kept.
            let current = rank[id];
            let (low, high) = (wanted[(wanted.len() - 1) / 2], wanted[wanted.len() / 2]);
            let best = current.max(low).min(high).max(lowest).min(highest);
            if best != current {
                rank.insert(id.clone(), best);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    rank
}

/// `ranks` with a bend in each rank that an edge skips, and the edges as links between
/// neighbouring ranks. Bends start at the end of their rank, until the ranks are ordered.
fn with_bends(
    ranks: &[Vec<String>],
    edges: &[(String, String)],
    offset_of: &dyn Fn(&str, &str) -> f64,
) -> Layers {
    let rank_of: HashMap<&str, usize> = ranks
        .iter()
        .enumerate()
        .flat_map(|(r, rank)| rank.iter().map(move |id| (id.as_str(), r)))
        .collect();
    let mut layers = Layers {
        ranks: ranks.to_vec(),
        links: Vec::new(),
        bends: HashSet::new(),
        partner: Vec::new(),
    };
    for (index, (source, target)) in edges.iter().enumerate() {
        let (from, to) = (rank_of[source.as_str()], rank_of[target.as_str()]);
        let mut upper = source.clone();
        for r in from + 1..to {
            let bend = format!("\u{0}bend:{index}:{r}");
            layers.bends.insert(bend.clone());
            layers.ranks[r].push(bend.clone());
            let first = upper == *source;
            layers.links.push(Link {
                upper: upper.clone(),
                lower: bend.clone(),
                weight: if first { PULL_END } else { PULL_BENDS },
                upper_offset: if first {
                    offset_of(source, target)
                } else {
                    0.0
                },
                lower_offset: 0.0,
            });
            upper = bend;
        }
        let first = upper == *source;
        layers.links.push(Link {
            upper,
            lower: target.clone(),
            weight: if first { PULL_ELEMENTS } else { PULL_END },
            upper_offset: if first {
                offset_of(source, target)
            } else {
                0.0
            },
            lower_offset: offset_of(target, source),
        });
    }
    layers
}

/// Orders each rank of `layers` so links cross as little as they can, keeping the order with
/// the fewest crossings, and on a tie the earliest. Elements joined by a sideways arrow move
/// together and stay side by side.
fn order_layers(layers: &mut Layers, members: &[String], anchors: &[Anchor], breadth: Option<f64>) {
    let index: HashMap<&str, usize> = members
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let index_of = |id: &str| index.get(id).copied().unwrap_or(usize::MAX);
    let partner: HashMap<String, String> = layers.partner.iter().cloned().collect();
    let pair_index =
        |id: &str| index_of(id).min(index_of(partner.get(id).map_or(id, String::as_str)));
    let mut above: HashMap<String, Vec<String>> = HashMap::new();
    let mut below: HashMap<String, Vec<String>> = HashMap::new();
    for link in &layers.links {
        below
            .entry(link.upper.clone())
            .or_default()
            .push(link.lower.clone());
        above
            .entry(link.lower.clone())
            .or_default()
            .push(link.upper.clone());
    }
    // Where what's outside is, from 0 at the group's start to 1 at its end.
    let mut outside: HashMap<String, Vec<f64>> = HashMap::new();
    for a in anchors {
        if let (Some(across), Some(breadth)) = (a.across, breadth.filter(|b| *b != 0.0)) {
            outside
                .entry(a.member.clone())
                .or_default()
                .push(across / breadth);
        }
    }
    let ranks = &mut layers.ranks;
    let mut place: HashMap<String, usize> = HashMap::new();
    let remember = |place: &mut HashMap<String, usize>, rank: &[String]| {
        for (i, id) in rank.iter().enumerate() {
            place.insert(id.clone(), i);
        }
    };
    for rank in ranks.iter_mut() {
        rank.sort_by(|a, b| {
            pair_index(a)
                .cmp(&pair_index(b))
                .then(index_of(a).cmp(&index_of(b)))
        });
        remember(&mut place, rank);
    }

    let sort_by =
        |ranks: &mut Vec<Vec<String>>, place: &mut HashMap<String, usize>, r: usize, up: bool| {
            let neighbours = if up { &above } else { &below };
            let size = ranks[r].len() as f64;
            let other = if up {
                r.checked_sub(1).and_then(|o| ranks.get(o))
            } else {
                ranks.get(r + 1)
            }
            .map_or(1.0, |o| o.len() as f64);
            let mut key: HashMap<String, f64> = ranks[r]
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    let at: Vec<f64> = neighbours
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(|o| (place[o] as f64 + 0.5) / other)
                        .chain(outside.get(id).into_iter().flatten().copied())
                        .collect();
                    let value = if at.is_empty() {
                        (i as f64 + 0.5) / size
                    } else {
                        at.iter().sum::<f64>() / at.len() as f64
                    };
                    (id.clone(), value)
                })
                .collect();
            // Partners move as one, where the two of them would go.
            let own = key.clone();
            for (id, other) in &partner {
                if let (Some(a), Some(b)) = (own.get(id), own.get(other)) {
                    key.insert(id.clone(), f64::midpoint(*a, *b));
                }
            }
            ranks[r].sort_by(|a, b| {
                key[a]
                    .total_cmp(&key[b])
                    .then(pair_index(a).cmp(&pair_index(b)))
                    .then(index_of(a).cmp(&index_of(b)))
            });
            remember(place, &ranks[r]);
        };

    // How many pairs of links cross between `u`'s and `v`'s, with `u` before `v`.
    let crossings_of = |place: &HashMap<String, usize>, u: &str, v: &str| {
        let mut count = 0usize;
        for neighbours in [&above, &below] {
            for a in neighbours.get(u).into_iter().flatten() {
                for b in neighbours.get(v).into_iter().flatten() {
                    if place[a] > place[b] {
                        count += 1;
                    }
                }
            }
        }
        for a in outside.get(u).into_iter().flatten() {
            for b in outside.get(v).into_iter().flatten() {
                if a > b {
                    count += 1;
                }
            }
        }
        count
    };
    let transpose = |ranks: &mut Vec<Vec<String>>, place: &mut HashMap<String, usize>| {
        let mut improved = true;
        let mut pass = 0;
        while improved && pass < ranks.len() * 4 {
            improved = false;
            for rank in ranks.iter_mut() {
                for i in 0..rank.len().saturating_sub(1) {
                    // Partners swap with each other, but nothing comes between them.
                    let (u, v) = (rank[i].clone(), rank[i + 1].clone());
                    if (partner.contains_key(&u) || partner.contains_key(&v))
                        && partner.get(&u) != Some(&v)
                    {
                        continue;
                    }
                    if crossings_of(place, &v, &u) < crossings_of(place, &u, &v) {
                        rank.swap(i, i + 1);
                        remember(place, rank);
                        improved = true;
                    }
                }
            }
            pass += 1;
        }
    };
    let crossings = |ranks: &Vec<Vec<String>>, place: &HashMap<String, usize>| {
        let mut count = 0;
        for rank in ranks {
            for i in 0..rank.len() {
                for j in i + 1..rank.len() {
                    count += crossings_of(place, &rank[i], &rank[j]);
                }
            }
        }
        count
    };

    transpose(ranks, &mut place);
    let mut best = ranks.clone();
    let mut fewest = crossings(ranks, &place);
    let mut sweep = 0;
    while sweep < ORDER_SWEEPS && fewest > 0 {
        if sweep % 2 == 0 {
            for r in 1..ranks.len() {
                sort_by(ranks, &mut place, r, true);
            }
        } else {
            for r in (0..ranks.len().saturating_sub(1)).rev() {
                sort_by(ranks, &mut place, r, false);
            }
        }
        if sweep == 0 && !ranks.is_empty() {
            // The first rank, which only an upward sweep sorts, by what's outside.
            sort_by(ranks, &mut place, 0, false);
        }
        transpose(ranks, &mut place);
        let count = crossings(ranks, &place);
        if count < fewest {
            fewest = count;
            best = ranks.clone();
        }
        sweep += 1;
    }
    *ranks = best;
}

/// What pulls an element or bend across its rank.
struct Pull {
    id: Option<String>,
    at: f64,
    shift: f64,
    weight: f64,
}

/// Where the middle of each element and bend in `layers` goes across its rank, from the group's
/// start: as near the weighted average of what it's linked to as its rank's order and the gaps
/// in it allow.
fn place_across(
    layers: &Layers,
    breadth_of: &dyn Fn(&Layers, &str) -> f64,
    separation_of: &dyn Fn(&Layers, &str, &str) -> f64,
    anchors: &[Anchor],
) -> HashMap<String, f64> {
    let mut pulls: HashMap<String, Vec<Pull>> = HashMap::new();
    for l in &layers.links {
        pulls.entry(l.upper.clone()).or_default().push(Pull {
            id: Some(l.lower.clone()),
            at: 0.0,
            shift: l.lower_offset - l.upper_offset,
            weight: l.weight,
        });
        pulls.entry(l.lower.clone()).or_default().push(Pull {
            id: Some(l.upper.clone()),
            at: 0.0,
            shift: l.upper_offset - l.lower_offset,
            weight: l.weight,
        });
    }
    for a in anchors {
        if let Some(across) = a.across {
            pulls.entry(a.member.clone()).or_default().push(Pull {
                id: None,
                at: across,
                shift: -a.offset,
                weight: PULL_OUTSIDE,
            });
        }
    }
    for (id, other) in &layers.partner {
        pulls.entry(id.clone()).or_default().push(Pull {
            id: Some(other.clone()),
            at: 0.0,
            shift: 0.0,
            weight: PULL_ELEMENTS,
        });
    }
    let gap = |a: &str, b: &str| {
        let kinds = usize::from(layers.bends.contains(a)) + usize::from(layers.bends.contains(b));
        let separation = separation_of(layers, a, b);
        let space = match kinds {
            2 => GRID,
            1 => separation / 2.0,
            _ => separation,
        };
        f64::midpoint(breadth_of(layers, a), breadth_of(layers, b)) + space
    };
    let mut centre: HashMap<String, f64> = HashMap::new();
    for rank in &layers.ranks {
        let mut at = 0.0;
        for (i, id) in rank.iter().enumerate() {
            at += if i > 0 {
                gap(&rank[i - 1], id)
            } else {
                breadth_of(layers, id) / 2.0
            };
            centre.insert(id.clone(), at);
        }
    }
    let count = layers.ranks.len();
    for sweep in 0..PLACEMENT_SWEEPS {
        for step in 0..count {
            let r = if sweep % 2 == 0 {
                step
            } else {
                count - 1 - step
            };
            let rank = &layers.ranks[r];
            let wanted: Vec<(f64, f64)> = rank
                .iter()
                .map(|id| {
                    let by = pulls.get(id).map_or(&[][..], Vec::as_slice);
                    let weight: f64 = by.iter().map(|p| p.weight).sum();
                    if weight == 0.0 {
                        return (centre[id], 0.01);
                    }
                    let total: f64 = by
                        .iter()
                        .map(|p| {
                            let base = p.id.as_ref().map_or(p.at, |o| centre[o]);
                            (base + p.shift) * p.weight
                        })
                        .sum();
                    (total / weight, weight)
                })
                .collect();
            let gaps: Vec<f64> = rank.windows(2).map(|w| gap(&w[0], &w[1])).collect();
            for (id, at) in rank.iter().zip(packed(&wanted, &gaps)) {
                centre.insert(id.clone(), at);
            }
        }
    }
    centre
}

/// Positions in order, each at least its gap after the one before, as near as they can be to
/// where they're wanted, the nearest by weight: a weighted isotonic regression, by pooling
/// adjacent violators.
fn packed(wanted: &[(f64, f64)], gaps: &[f64]) -> Vec<f64> {
    let mut offsets = vec![0.0; wanted.len()];
    for i in 1..wanted.len() {
        offsets[i] = offsets[i - 1] + gaps[i - 1];
    }
    // Each block: where it's wanted, its weight, and how many it holds.
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (i, (at, weight)) in wanted.iter().enumerate() {
        blocks.push((at - offsets[i], *weight, 1));
        while blocks.len() > 1 && blocks[blocks.len() - 2].0 > blocks[blocks.len() - 1].0 {
            let last = blocks.pop().expect("two blocks");
            let before = blocks.last_mut().expect("one block");
            let weight = before.1 + last.1;
            *before = (
                (before.0 * before.1 + last.0 * last.1) / weight,
                weight,
                before.2 + last.2,
            );
        }
    }
    blocks
        .iter()
        .flat_map(|(at, _, count)| std::iter::repeat_n(*at, *count))
        .zip(offsets)
        .map(|(at, offset)| at + offset)
        .collect()
}

/// How untidy a layout is: how many arrows, drawn straight between their elements' middles,
/// cross, and twice how many elements they run through, other than those they join or that hold
/// them.
fn untidiness(
    placed: &HashMap<String, Rect>,
    by_id: &HashMap<String, &LayoutNode>,
    children_of: &[(Option<String>, Vec<String>)],
    edges: &[LayoutEdge],
) -> f64 {
    let lines: Vec<(&str, &str, Point, Point)> = edges
        .iter()
        .filter_map(|e| {
            let (a, b) = (placed.get(&e.source_id)?, placed.get(&e.target_id)?);
            (!is_within(&e.source_id, &e.target_id, by_id)
                && !is_within(&e.target_id, &e.source_id, by_id))
            .then(|| {
                (
                    e.source_id.as_str(),
                    e.target_id.as_str(),
                    a.center(),
                    b.center(),
                )
            })
        })
        .collect();
    let mut score = 0.0;
    for (i, line) in lines.iter().enumerate() {
        for other in &lines[i + 1..] {
            if segments_cross(line.2, line.3, other.2, other.3) {
                score += 1.0;
            }
        }
    }
    let mut leaves: Vec<&String> = by_id
        .keys()
        .filter(|id| children(children_of, Some(id)).is_empty())
        .collect();
    leaves.sort();
    for (source, target, from, to) in &lines {
        for id in &leaves {
            if id.as_str() != *source
                && id.as_str() != *target
                && let Some(rect) = placed.get(*id)
                && crosses_rect(*from, *to, rect)
            {
                score += 2.0;
            }
        }
    }
    score
}

/// Whether two segments cross away from their ends.
fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let denominator = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
    if denominator == 0.0 {
        return false;
    }
    let t = ((c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x)) / denominator;
    let u = ((c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)) / denominator;
    t > 0.02 && t < 0.98 && u > 0.02 && u < 0.98
}

/// Whether a segment runs through a rectangle, by the Liang–Barsky clip.
fn crosses_rect(a: Point, b: Point, rect: &Rect) -> bool {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    for (p, q) in [
        (-dx, a.x - rect.x),
        (dx, rect.right() - a.x),
        (-dy, a.y - rect.y),
        (dy, rect.bottom() - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else if p < 0.0 {
            low = low.max(q / p);
        } else {
            high = high.min(q / p);
        }
    }
    high - low > 0.001
}

/// Numbers from 0 up to 1 that seem random but are the same for the same seed: xorshift32,
/// as the prototype's.
struct Seeded(u32);

impl Seeded {
    fn new(seed: u32) -> Self {
        let state = seed.wrapping_mul(2_654_435_761);
        Self(if state == 0 { 1 } else { state })
    }

    fn next(&mut self) -> f64 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        f64::from(s) / 4_294_967_296.0
    }
}

/// `items` in an order `random` picks.
fn shuffled(items: &[String], random: &mut Seeded) -> Vec<String> {
    let mut out = items.to_vec();
    for i in (1..out.len()).rev() {
        let j = (random.next() * (i + 1) as f64).floor() as usize;
        out.swap(i, j);
    }
    out
}

/// `edges` without loops: each edge that would close one, found by a depth-first search, is
/// turned round. The search starts from members nothing points to, then goes through the rest
/// in the members' order. Edges from an element to itself are left out.
fn acyclic(members: &[String], edges: &[(String, String)]) -> Vec<(String, String)> {
    let mut outgoing: HashMap<&str, Vec<&str>> =
        members.iter().map(|id| (id.as_str(), Vec::new())).collect();
    for (source, target) in edges {
        if source != target
            && let Some(o) = outgoing.get_mut(source.as_str())
        {
            o.push(target.as_str());
        }
    }
    #[derive(PartialEq)]
    enum State {
        Visiting,
        Done,
    }
    fn visit<'a>(
        id: &'a str,
        outgoing: &HashMap<&'a str, Vec<&'a str>>,
        state: &mut HashMap<&'a str, State>,
        result: &mut Vec<(String, String)>,
    ) {
        state.insert(id, State::Visiting);
        for target in &outgoing[id] {
            if state.get(target) == Some(&State::Visiting) {
                result.push(((*target).to_owned(), id.to_owned()));
            } else {
                result.push((id.to_owned(), (*target).to_owned()));
                if !state.contains_key(target) {
                    visit(target, outgoing, state, result);
                }
            }
        }
        state.insert(id, State::Done);
    }
    let pointed_to: HashSet<&str> = edges
        .iter()
        .filter(|(s, t)| s != t)
        .map(|(_, t)| t.as_str())
        .collect();
    let mut state: HashMap<&str, State> = HashMap::new();
    let mut result = Vec::new();
    for id in members
        .iter()
        .filter(|m| !pointed_to.contains(m.as_str()))
        .chain(members)
    {
        if !state.contains_key(id.as_str()) {
            visit(id, &outgoing, &mut state, &mut result);
        }
    }
    result
}

/// `members` so each comes after every one that points to it, given there are no loops.
fn topological_order<'a>(
    members: &'a [String],
    outgoing: &HashMap<&str, Vec<&str>>,
) -> Vec<&'a String> {
    let mut incoming: HashMap<&str, usize> = members.iter().map(|id| (id.as_str(), 0)).collect();
    for targets in outgoing.values() {
        for target in targets {
            if let Some(n) = incoming.get_mut(*target) {
                *n += 1;
            }
        }
    }
    let mut ready: std::collections::VecDeque<&String> = members
        .iter()
        .filter(|id| incoming[id.as_str()] == 0)
        .collect();
    let mut order = Vec::new();
    while let Some(id) = ready.pop_front() {
        order.push(id);
        for target in &outgoing[id.as_str()] {
            let n = incoming.get_mut(*target).expect("a member");
            *n -= 1;
            if *n == 0
                && let Some(member) = members.iter().find(|m| m.as_str() == *target)
            {
                ready.push_back(member);
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, parent: Option<&str>) -> LayoutNode {
        LayoutNode {
            id: id.into(),
            width: 200.0,
            height: 100.0,
            parent_id: parent.map(str::to_owned),
            header: 0.0,
            padding: 0.0,
            footer: 0.0,
        }
    }

    fn edge(s: &str, t: &str) -> LayoutEdge {
        LayoutEdge {
            source_id: s.into(),
            target_id: t.into(),
        }
    }

    fn options(direction: LayoutDirection) -> LayoutOptions {
        LayoutOptions {
            direction,
            rank_separation: RANK_SEPARATION,
            node_separation: NODE_SEPARATION,
            origin: ORIGIN,
        }
    }

    #[test]
    fn arrows_run_from_rank_to_rank_down_or_across() {
        let nodes = [node("a", None), node("b", None), node("c", None)];
        let edges = [edge("a", "b"), edge("b", "c")];
        let down = layered_layout(&nodes, &edges, options(LayoutDirection::TopBottom));
        assert!(down["a"].bottom() <= down["b"].y && down["b"].bottom() <= down["c"].y);
        assert_eq!(down["a"].x, down["b"].x);
        assert_eq!((down["a"].x, down["a"].y), (ORIGIN.x, ORIGIN.y));
        let across = layered_layout(&nodes, &edges, options(LayoutDirection::LeftRight));
        assert!(across["a"].right() <= across["b"].x);
        let up = layered_layout(&nodes, &edges, options(LayoutDirection::BottomTop));
        assert!(up["c"].bottom() <= up["b"].y);
        // Everything is on the grid, and nothing overlaps.
        for r in down.values() {
            assert_eq!((r.x % GRID, r.y % GRID), (0.0, 0.0));
        }
        // Down, it's only untidy for being taller than wide; across, not at all.
        assert!((untidiness_of(&nodes, &edges, &down) - 1.7 * TALLNESS).abs() < 1e-9);
        assert_eq!(untidiness_of(&nodes, &edges, &across), 0.0);
    }

    #[test]
    fn a_container_holds_what_is_in_it_and_loops_are_broken() {
        let mut boundary = node("b", None);
        boundary.header = 20.0;
        boundary.padding = 20.0;
        boundary.footer = 60.0;
        let nodes = [
            node("p", None),
            boundary,
            node("x", Some("b")),
            node("y", Some("b")),
        ];
        let edges = [edge("p", "x"), edge("x", "y"), edge("y", "x")];
        let placed = layered_layout(&nodes, &edges, options(LayoutDirection::TopBottom));
        let b = placed["b"];
        for id in ["x", "y"] {
            let r = placed[id];
            assert!(r.x >= b.x && r.right() <= b.right() && r.y >= b.y && r.bottom() <= b.bottom());
        }
        assert!(placed["p"].bottom() <= b.y);
        // Laid out twice, it's the same.
        assert_eq!(
            placed,
            layered_layout(&nodes, &edges, options(LayoutDirection::TopBottom))
        );
    }

    #[test]
    fn the_tidiest_of_down_and_across_is_kept() {
        // A long chain is wider than tall laid across, so it's tidier across.
        let nodes: Vec<LayoutNode> = (0..6).map(|i| node(&i.to_string(), None)).collect();
        let edges: Vec<LayoutEdge> = (0..5)
            .map(|i| edge(&i.to_string(), &(i + 1).to_string()))
            .collect();
        let (placed, score) = tidiest_layout(
            &nodes,
            &edges,
            options(LayoutDirection::TopBottom),
            &DIRECTIONS,
        );
        assert!(placed["0"].right() <= placed["1"].x);
        assert_eq!(score, 0.0);
        assert_eq!(packed(&[(10.0, 1.0), (0.0, 1.0)], &[20.0]), [-5.0, 15.0]);
    }
}
