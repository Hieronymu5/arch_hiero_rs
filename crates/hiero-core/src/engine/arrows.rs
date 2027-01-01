//! Arrows: connecting, reconnecting, naming, and changing them.

use super::{
    ArrowEnd, ArrowRoute, Conn, Connection, ConnectionId, DiagramType, ElementId, Engine, HashSet,
    Laid, Point, without_arrows_on,
};

impl<T: DiagramType> Engine<T> {
    pub fn can_connect_from(element: &Laid<T>) -> bool {
        !element.info.connects_to.is_empty()
    }

    pub fn can_connect(&self, source: &ElementId, target: &ElementId) -> bool {
        self.can_join(source, target, None)
    }

    /// Whether an arrow can go from `source` to `target`, beside every other one but `moving`.
    fn can_join(
        &self,
        source: &ElementId,
        target: &ElementId,
        moving: Option<&ConnectionId>,
    ) -> bool {
        match (self.laid(source), self.laid(target)) {
            (Some(s), Some(t)) => self.can_join_laid(s, t, moving),
            _ => self.can_connect_to_arrow(source, target),
        }
    }

    /// As [`Self::can_join`], between two elements.
    fn can_join_laid(
        &self,
        source: &Laid<T>,
        target: &Laid<T>,
        moving: Option<&ConnectionId>,
    ) -> bool {
        T::can_connect(self, source, target) && self.arrow_problem(source, target, moving).is_none()
    }

    /// Why an arrow can't go from `source` to `target` beside the others, `moving` left out,
    /// though their kinds can be joined (see [`DiagramType::arrow_problem`]).
    pub fn arrow_problem(
        &self,
        source: &Laid<T>,
        target: &Laid<T>,
        moving: Option<&ConnectionId>,
    ) -> Option<&'static str> {
        let mut others = self
            .connections
            .iter()
            .filter(|c| Some(&c.id) != moving)
            .map(|c| (c.source_id.as_str(), c.target_id.as_str()));
        T::arrow_problem(
            (source.id().as_str(), source.el.kind),
            (target.id().as_str(), target.el.kind),
            &mut others,
        )
    }

    /// Adds an arrow, after the others, unless it's to the same element or one like it is
    /// already there, where the type doesn't allow that.
    pub fn add_connection(
        &mut self,
        source: &ElementId,
        target: &ElementId,
    ) -> Option<ConnectionId> {
        let duplicate = !T::repeated_arrows(self.settings.subtype.as_deref())
            && self
                .connections
                .iter()
                .any(|c| c.source_id == *source && c.target_id == *target);
        let ends_exist = (self.element(source).is_some() && self.element(target).is_some())
            || self.can_connect_to_arrow(source, target);
        if duplicate || (source == target && !T::SELF_ARROWS) || !ends_exist {
            return None;
        }
        let props = T::new_arrow(self, source, target);
        let connection = Connection {
            id: ConnectionId(self.new_id()),
            source_id: source.clone(),
            target_id: target.clone(),
            tags: Vec::new(),
            props,
        };
        let id = connection.id.clone();
        self.announcement = T::arrow_added(self, &connection);
        let mut connections = self.connections.clone();
        connections.push(connection);
        self.set_connections(connections);
        Some(id)
    }

    pub fn remove_connection(&mut self, id: &ConnectionId) {
        let Some(connection) = self.connection(id).cloned() else {
            return;
        };
        let remaining = without_arrows_on(&self.connections, |c| c.id == *id);
        self.set_connections(remaining);
        if self.selected_connection.as_ref() == Some(id) {
            self.selected_connection = None;
        }
        self.announcement = format!("{} removed.", T::connection_name(self, &connection));
    }

    /// Moves an arrow to `index` in the order of arrows, such as a sequence diagram's message
    /// to an earlier or later place in time. An index past the end moves it to the end.
    pub fn move_connection(&mut self, id: &ConnectionId, index: usize) {
        let Some(from) = self.connections.iter().position(|c| c.id == *id) else {
            return;
        };
        let to = index.min(self.connections.len() - 1);
        if from == to {
            return;
        }
        let mut connections = self.connections.clone();
        let moved = connections.remove(from);
        let name = T::connection_name(self, &moved);
        connections.insert(to, moved);
        let count = connections.len();
        self.set_connections(connections);
        self.announcement = format!("{name} moved to {} of {count}.", to + 1);
    }

    /// Changes an arrow's properties.
    pub fn set_connection_props(&mut self, id: &ConnectionId, props: T::Arrow) {
        let props = T::normalized_arrow(props);
        if self.connection(id).is_none_or(|c| c.props == props) {
            return;
        }
        let connections = self
            .connections
            .iter()
            .cloned()
            .map(|mut c| {
                if c.id == *id {
                    c.props = props.clone();
                }
                c
            })
            .collect();
        self.set_connections(connections);
    }

    /// Sets the tags an arrow is in, where tags hold arrows, as a sequence diagram's messages.
    pub fn set_connection_tags(&mut self, id: &ConnectionId, tags: Vec<String>) {
        if self.connection(id).is_none_or(|c| c.tags == tags) {
            return;
        }
        let connections = self
            .connections
            .iter()
            .cloned()
            .map(|mut c| {
                if c.id == *id {
                    c.tags.clone_from(&tags);
                }
                c
            })
            .collect();
        self.set_connections(connections);
    }

    pub fn select_connection(&mut self, id: &ConnectionId) {
        self.selection.clear();
        self.selected_connection = Some(id.clone());
    }

    /// What the arrow is called, as the type names it.
    pub fn connection_name(&self, connection: &Conn<T>) -> String {
        T::connection_name(self, connection)
    }

    pub fn arrow_name(&self, source: &ElementId, target: &ElementId) -> String {
        format!(
            "{} from {} to {}",
            T::ID.arrow_noun().one_capitalized(),
            self.end_label(source),
            self.end_label(target)
        )
    }

    /// Elements the selected element doesn't point to yet and could, sorted by label.
    pub fn arrow_target_options(&self) -> Vec<(ElementId, String)> {
        let Some(selected) = self.selected() else {
            return Vec::new();
        };
        if !Self::can_connect_from(selected) {
            return Vec::new();
        }
        let existing: HashSet<&ElementId> = self
            .connections
            .iter()
            .filter(|c| {
                !T::repeated_arrows(self.settings.subtype.as_deref())
                    && c.source_id == *selected.id()
            })
            .map(|c| &c.target_id)
            .collect();
        let mut options: Vec<(ElementId, String)> = self
            .layout
            .iter()
            .filter(|e| self.can_join_laid(selected, e, None) && !existing.contains(e.id()))
            .map(|e| (e.id().clone(), T::arrow_target_label(selected, e)))
            .collect();
        options.sort_by_key(|o| o.1.to_lowercase());
        // Then the arrows it could end on, after the elements.
        if T::ARROWS_ON_ARROWS {
            let id = selected.id();
            options.extend(
                self.connections
                    .iter()
                    .map(|c| ElementId(c.id.0.clone()))
                    .filter(|end| !existing.contains(end) && self.can_connect_to_arrow(id, end))
                    .map(|end| {
                        let label = self.end_label(&end);
                        (end, label)
                    }),
            );
        }
        options
    }

    /// The topmost element at `point` that `source` can point to.
    pub fn connect_target_at(&self, source: &ElementId, point: Point) -> Option<ElementId> {
        let laid = self.laid(source)?;
        let element = self
            .layout
            .iter()
            .rev()
            .find(|e| {
                (T::SELF_ARROWS_BY_DRAG || e.id() != source)
                    && self.can_join_laid(laid, e, None)
                    && T::connect_area(self, e).contains_point(point)
            })
            .map(|e| e.id().clone());
        // Off any element, an arrow's line it can end on.
        element.or_else(|| {
            let line = ElementId(T::arrow_at(self, point)?.0);
            self.can_connect_to_arrow(source, &line).then_some(line)
        })
    }

    /// Whether the arrow `id`'s `end` can be moved onto `element`: the type allows an arrow
    /// between its new ends, and, unless it allows several, there isn't another one between
    /// them already. Its own element counts, as leaving it where it is.
    pub fn can_reconnect(&self, id: &ConnectionId, end: ArrowEnd, element: &ElementId) -> bool {
        let Some(connection) = self.connection(id) else {
            return false;
        };
        if !T::reconnectable(self, connection) {
            return false;
        }
        let (source, target) = end.moved(connection, element);
        if (source, target) == (&connection.source_id, &connection.target_id) {
            return true;
        }
        let repeated = T::repeated_arrows(self.settings.subtype.as_deref());
        self.can_join(source, target, Some(id))
            && (source != target || T::SELF_ARROWS)
            && (repeated
                || !self
                    .connections
                    .iter()
                    .any(|c| c.id != *id && c.source_id == *source && c.target_id == *target))
    }

    /// The topmost element at `point` that the arrow `id`'s `end` can be moved onto.
    pub fn reconnect_target_at(
        &self,
        id: &ConnectionId,
        end: ArrowEnd,
        point: Point,
    ) -> Option<ElementId> {
        let connection = self.connection(id)?;
        self.layout
            .iter()
            .rev()
            .find(|e| {
                let (source, target) = end.moved(connection, e.id());
                (T::SELF_ARROWS_BY_DRAG || source != target)
                    && self.can_reconnect(id, end, e.id())
                    && T::connect_area(self, e).contains_point(point)
            })
            .map(|e| e.id().clone())
    }

    /// The element `step` places on from the one the arrow `id`'s `end` is on, among those it
    /// can be moved onto, in reading order: top to bottom, then left to right, round from the
    /// last to the first. None when there's nowhere else for it.
    pub fn next_reconnect_target(
        &self,
        id: &ConnectionId,
        end: ArrowEnd,
        step: isize,
    ) -> Option<ElementId> {
        let connection = self.connection(id)?;
        let current = end.of(connection).clone();
        let mut candidates: Vec<&Laid<T>> = self
            .layout
            .iter()
            .filter(|e| self.can_reconnect(id, end, e.id()))
            .collect();
        if candidates.len() <= 1 {
            return None;
        }
        candidates.sort_by(|a, b| {
            a.rect
                .y
                .total_cmp(&b.rect.y)
                .then(a.rect.x.total_cmp(&b.rect.x))
                .then_with(|| a.id().0.cmp(&b.id().0))
        });
        let count = candidates.len().cast_signed();
        let at = candidates
            .iter()
            .position(|e| *e.id() == current)
            .map_or(if step > 0 { -1 } else { 0 }, usize::cast_signed);
        let next = candidates[(at + step).rem_euclid(count).cast_unsigned()].id();
        (*next != current).then(|| next.clone())
    }

    /// Moves the arrow `id`'s `end` onto `element`, keeping what it is, but not its corners,
    /// drawn for its old ends. Returns whether it moved.
    pub fn reconnect(&mut self, id: &ConnectionId, end: ArrowEnd, element: &ElementId) -> bool {
        let Some(connection) = self.connection(id).cloned() else {
            return false;
        };
        let (source, target) = end.moved(&connection, element);
        if (source, target) == (&connection.source_id, &connection.target_id)
            || !self.can_reconnect(id, end, element)
        {
            return false;
        }
        let mut props = T::reconnected_arrow(self, &connection.props, source, target);
        // The end left where it was keeps where it was moved to on its element's border, and
        // the one moved goes where the arrow is routed.
        if let (Some(before), Some(after)) =
            (T::arrow_route(&connection.props), T::arrow_route(&props))
        {
            let kept = |e: ArrowEnd| before.anchor(e.line_end()).filter(|_| e != end);
            let route = ArrowRoute {
                source_anchor: kept(ArrowEnd::Source),
                target_anchor: kept(ArrowEnd::Target),
                ..after.clone()
            };
            if route != after {
                props = T::with_arrow_route(&props, route);
            }
        }
        let moved = Connection {
            source_id: source.clone(),
            target_id: target.clone(),
            props: T::normalized_arrow(props),
            ..connection
        };
        self.announcement = format!("{} reconnected.", T::connection_name(self, &moved));
        let connections = self
            .connections
            .iter()
            .map(|c| {
                if c.id == *id {
                    moved.clone()
                } else {
                    c.clone()
                }
            })
            .collect();
        self.set_connections(connections);
        self.selected_connection = Some(id.clone());
        true
    }

    /// Each selected element's arrows: id, whether it leaves the element, and the other end.
    pub fn arrows_of(&self, id: &ElementId) -> Vec<(&Conn<T>, bool, String)> {
        self.connections
            .iter()
            .filter(|c| c.source_id == *id || c.target_id == *id)
            .map(|c| {
                let outgoing = c.source_id == *id;
                let other = self.end_label(if outgoing { &c.target_id } else { &c.source_id });
                (c, outgoing, other)
            })
            .collect()
    }
}
