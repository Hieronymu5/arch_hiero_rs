//! Describing the diagram for screen readers, and laying it out again.

use super::{
    ContainerLook, ContainerRect, DiagramType, El, Element, ElementId, Engine, GRID, HashMap,
    KindInfo, Laid, Point, Rect, Resizable, Size, fit_container, fmt_num,
};

impl<T: DiagramType> Engine<T> {
    pub fn position_text(p: Point) -> String {
        format!(
            "column {}, row {}",
            fmt_num(p.x / GRID + 1.0),
            fmt_num(p.y / GRID + 1.0)
        )
    }

    pub fn base_describe(&self, element: &El<T>) -> String {
        let parent = element.parent_id.as_ref().and_then(|p| self.element(p));
        let mut parts = vec![element.label.clone()];
        if let Some(parent) = parent {
            parts.push(format!("in {}", parent.label));
        }
        parts.push(Self::position_text(Point::new(element.x, element.y)));
        parts.join(", ")
    }

    pub fn base_hidden_details(&self, element: &Laid<T>) -> String {
        let contents = format!(
            "contains {} {}",
            element.child_count,
            if element.child_count == 1 {
                "element"
            } else {
                "elements"
            }
        );
        let mut parts = vec![T::kind_description(self, element)];
        if let Some(parent) = &element.parent_label {
            parts.push(format!("in {parent}"));
        }
        if element.is_region || element.child_count > 0 {
            parts.push(contents);
        }
        parts.extend(T::extra_details(self, element));
        parts.push(Self::position_text(element.rect.position()));
        format!(", {}", parts.join(", "))
    }

    /// The element's full accessible description: its name, then its details.
    pub fn accessible_label(&self, element: &Laid<T>) -> String {
        format!("{}{}", element.el.label, T::hidden_details(self, element))
    }

    // Layout

    /// Adds each element's size and kind, grows containers around what they hold, and orders
    /// the elements so each container comes right before what it holds.
    pub fn lay_out(&self, elements: &[El<T>]) -> Vec<Laid<T>> {
        struct Sized<'a, K: 'static, P> {
            el: &'a Element<K, P>,
            info: &'static KindInfo<K>,
            rect: Rect,
            is_container: bool,
            is_region: bool,
            padding: f64,
            /// How tall it counts as in its container, when less than its area.
            fit_height: Option<f64>,
        }
        let sized: Vec<Sized<'_, T::Kind, T::Props>> = elements
            .iter()
            .map(|el| {
                let info = T::info(el.kind);
                let size = T::natural_size(el, info, self.measure);
                let is_container = T::holds_elements(el, info);
                // A resized element keeps its stored size, growing while the type asks.
                let least = T::minimum_size(&self.settings, el, info, self.measure);
                let rect = Rect::new(
                    el.x,
                    el.y,
                    el.width
                        .unwrap_or(size.width)
                        .max(least.map_or(0.0, |s| s.width)),
                    el.height
                        .unwrap_or(size.height)
                        .max(least.map_or(0.0, |s| s.height)),
                );
                Sized {
                    el,
                    info,
                    rect,
                    fit_height: T::fit_height(el, rect, self.measure),
                    is_container,
                    is_region: is_container && info.container_look == ContainerLook::Region,
                    padding: info.padding(),
                }
            })
            .collect();
        let index: HashMap<&ElementId, usize> = sized
            .iter()
            .enumerate()
            .map(|(i, s)| (&s.el.id, i))
            .collect();
        // Only containers hold elements: anything else's children are drawn on their own.
        let holder_of = |i: usize| -> Option<usize> {
            let parent = sized[i].el.parent_id.as_ref()?;
            let p = *index.get(parent)?;
            sized[p].is_container.then_some(p)
        };
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); sized.len()];
        for i in 0..sized.len() {
            if let Some(p) = holder_of(i) {
                children[p].push(i);
            }
        }

        /// Each element's header and footer.
        type Bands = [(f64, f64)];

        fn fit<K, P>(
            i: usize,
            seen: &mut Vec<usize>,
            sized: &[Sized<'_, K, P>],
            bands: &Bands,
            children: &[Vec<usize>],
            fitted: &mut HashMap<usize, Size>,
        ) -> Size {
            if let Some(size) = fitted.get(&i) {
                return *size;
            }
            seen.push(i);
            let kids: Vec<Rect> = children[i]
                .iter()
                .filter(|c| !seen.contains(c))
                .copied()
                .collect::<Vec<_>>()
                .into_iter()
                .map(|c| {
                    let size = fit(c, seen, sized, bands, children, fitted);
                    let height = sized[c]
                        .fit_height
                        .map_or(size.height, |h| size.height.min(h));
                    Rect::from_parts(sized[c].rect.position(), Size::new(size.width, height))
                })
                .collect();
            seen.pop();
            let s = &sized[i];
            let size = fit_container(
                &ContainerRect {
                    rect: s.rect,
                    header: bands[i].0,
                    padding: s.padding,
                    footer: bands[i].1,
                },
                &kids,
            );
            fitted.insert(i, size);
            size
        }

        // A container's width doesn't depend on its header or footer, but they can depend on
        // its width, such as a description wrapped across it. So the widths come first, then
        // the headers and footers for them, and then the heights.
        let bands_at = |widths: &dyn Fn(usize) -> f64| -> Vec<(f64, f64)> {
            sized
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let width = widths(i);
                    (
                        T::header_height(s.el, s.info, width, self.measure),
                        T::footer_height(s.el, s.info, width, self.measure),
                    )
                })
                .collect()
        };
        let mut fitted: HashMap<usize, Size> = HashMap::new();
        let first = bands_at(&|i| sized[i].rect.width);
        for i in 0..sized.len() {
            fit(i, &mut Vec::new(), &sized, &first, &children, &mut fitted);
        }
        let widths: Vec<f64> = (0..sized.len()).map(|i| fitted[&i].width).collect();
        let bands = bands_at(&|i| widths[i]);
        let mut fitted: HashMap<usize, Size> = HashMap::new();
        let mut laid: Vec<Option<Laid<T>>> = (0..sized.len())
            .map(|i| {
                let size = fit(i, &mut Vec::new(), &sized, &bands, &children, &mut fitted);
                let s = &sized[i];
                let child_count = children[i].len();
                Some(Laid {
                    el: s.el.clone(),
                    rect: Rect::from_parts(s.rect.position(), size),
                    info: s.info,
                    is_container: s.is_container,
                    is_region: s.is_region,
                    header: bands[i].0,
                    padding: s.padding,
                    footer: bands[i].1,
                    text_at_top: s.is_container && !s.is_region && child_count > 0,
                    is_resizable: s.is_container || s.info.resizable != Resizable::No,
                    child_count,
                    parent_label: s
                        .el
                        .parent_id
                        .as_ref()
                        .and_then(|p| index.get(p))
                        .map(|&p| sized[p].el.label.clone()),
                })
            })
            .collect();

        fn ordered<T: DiagramType>(
            i: usize,
            seen: &mut Vec<usize>,
            children: &[Vec<usize>],
            laid: &mut Vec<Option<Laid<T>>>,
            out: &mut Vec<Laid<T>>,
        ) {
            if let Some(item) = laid[i].take() {
                out.push(item);
            }
            seen.push(i);
            for &c in &children[i] {
                if !seen.contains(&c) {
                    ordered(c, seen, children, laid, out);
                }
            }
            seen.pop();
        }

        let mut roots: Vec<usize> = (0..sized.len())
            .filter(|&i| holder_of(i).is_none())
            .collect();
        roots.sort_by_key(|&i| sized[i].info.layer);
        let mut out = Vec::with_capacity(sized.len());
        for root in roots {
            ordered(root, &mut Vec::new(), &children, &mut laid, &mut out);
        }
        out
    }
}
