//! The diagram list page: the diagrams, their sub diagrams, and the database menu.

use super::{
    Align, App, Color32, Column, DetailsForm, ExportFormat, GridLook, LIST_BUTTON_RAISE,
    LIST_FRAME_GAP, LIST_FRAME_MIN_HEIGHT, LIST_HEADING_GAP, LIST_INSET, LIST_ROW_GAP,
    LIST_TEXT_GROWTH, Layout, ListSort, Page, PathBuf, RichText, TABLE_SCROLL_GAP, TREE_INDENT,
    TypeTone, Ui, database_name, date, display_folder, expand_toggle, fonts, leaf_marker,
    list_button, list_pill, page_button, palette, ruled_grid_with, sort_header, status_tone,
    tree_rows,
};

impl App {
    pub fn list_page(&mut self, ui: &mut Ui) {
        // The top bar shows the title, Diagrams.
        ui.horizontal(|ui| {
            if page_button(ui, "Add Diagram", true).clicked() {
                self.form = DetailsForm {
                    diagram_type: Some(self.new_type),
                    focus_name: true,
                    ..DetailsForm::default()
                };
                self.go(Page::New);
            }
            if page_button(ui, "Import Diagram", false).clicked() {
                self.import();
            }
            // Only while there are none, so the samples aren't added twice.
            if self.list.is_empty() && page_button(ui, "Load Samples", false).clicked() {
                self.load_samples();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.database_menu(ui);
            });
        });
        ui.add_space(8.0);
        if self.list.is_empty() {
            ui.label("No diagrams have been added yet.");
            return;
        }
        let mut rows = self.list.clone();
        if let Some(sort) = self.list_sort {
            sort.sort(&mut rows);
        }
        // Framed as a diagram's canvas is, filling the window down to just above the version,
        // its headings staying put while its rows scroll under them.
        let height = (ui.available_height() - LIST_FRAME_GAP).max(LIST_FRAME_MIN_HEIGHT);
        let columns_id = ui.scope_id().with("diagram-columns");
        let columns: Option<[f32; 5]> = ui.data(|d| d.get_temp(columns_id));
        let mut placed = [0.0_f32; 5];
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, palette(ui).border))
            .corner_radius(6.0)
            .fill(ui.visuals().panel_fill)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(height - 2.0);
                // The list's text a little larger than the body's, so it reads at a glance.
                for style in [egui::TextStyle::Body, egui::TextStyle::Small] {
                    if let Some(font) = ui.style_mut().text_styles.get_mut(&style) {
                        font.size += LIST_TEXT_GROWTH;
                    }
                }
                let size = egui::TextStyle::Body.resolve(ui.style()).size;
                // Each column at least as wide as its heading, with room for the sort arrow.
                let headings: [f32; 4] = Column::ALL.map(|(_, header)| {
                    ui.painter()
                        .layout_no_wrap(format!("{header} ↓"), fonts::bold(size), Color32::WHITE)
                        .size()
                        .x
                });
                // The headings, where the columns under them were last drawn.
                let inner = ui.max_rect();
                let left = inner.left() + LIST_INSET;
                let heading_height = size + LIST_HEADING_GAP;
                let (bar, _) = ui.allocate_exact_size(
                    egui::vec2(inner.width(), heading_height),
                    egui::Sense::hover(),
                );
                let at = columns.unwrap_or([0.0, 320.0, 560.0, 740.0, 900.0]);
                for (i, (column, header)) in Column::ALL.into_iter().enumerate() {
                    let cell = egui::Rect::from_min_max(
                        egui::pos2(left + at[i], bar.top()),
                        egui::pos2(bar.right(), bar.bottom()),
                    );
                    let sorted = self.list_sort.filter(|s| s.column == column);
                    let clicked = ui
                        .scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(cell)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| sort_header(ui, header, sorted).clicked(),
                        )
                        .inner;
                    if clicked {
                        self.list_sort = Some(ListSort::clicked(self.list_sort, column));
                    }
                }
                ui.painter().hline(
                    bar.x_range(),
                    bar.bottom(),
                    egui::Stroke::new(1.0, palette(ui).border),
                );
                ui.add_space(-ui.spacing().item_spacing.y);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // The rows' shading reaches the frame's sides; their text is inset,
                        // clear of the scroll bar on the right.
                        let across = ui.max_rect().x_range();
                        ui.add_space(LIST_ROW_GAP / 2.0);
                        egui::Frame::new()
                            .inner_margin(egui::Margin {
                                left: LIST_INSET as i8,
                                right: TABLE_SCROLL_GAP as i8,
                                ..egui::Margin::ZERO
                            })
                            .show(ui, |ui| {
                                let origin = ui.cursor().min.x;
                                let look = GridLook {
                                    shaded: true,
                                    headless: true,
                                    across: Some(across),
                                    row_gap: Some(LIST_ROW_GAP),
                                };
                                ruled_grid_with(ui, "diagrams", 5, look, |ui, end_row| {
                                    self.list_rows(
                                        ui,
                                        &rows,
                                        size,
                                        headings,
                                        origin,
                                        &mut placed,
                                        end_row,
                                    );
                                });
                            });
                        ui.add_space(LIST_ROW_GAP / 2.0);
                    });
            });
        if columns != Some(placed) {
            ui.data_mut(|d| d.insert_temp(columns_id, placed));
            ui.ctx().request_repaint();
        }
    }

    /// The diagram list's rows, each cell at least as wide as its column's heading in
    /// `headings`. Where the columns start, from `origin`, goes in `placed`, for the headings.
    pub(super) fn list_rows(
        &mut self,
        ui: &mut Ui,
        rows: &[hiero_store::Summary],
        size: f32,
        headings: [f32; 4],
        origin: f32,
        placed: &mut [f32; 5],
        end_row: &mut dyn FnMut(&mut Ui),
    ) {
        let tree = tree_rows(rows, &self.expanded);
        // Without sub diagrams anywhere, the list is flat: no boxes.
        let nested = tree.iter().any(|r| r.has_children);
        for (n, tree_row) in tree.into_iter().enumerate() {
            let row = &rows[tree_row.index];
            let id = row.meta.id.clone();
            let mut column = 0;
            let mut start = |ui: &Ui| {
                if n == 0 {
                    placed[column] = ui.cursor().min.x - origin;
                }
                column += 1;
            };
            // In regular type, as the prototype's 400 weight.
            let name = RichText::new(&row.meta.name)
                .font(fonts::font_id(size, hiero_core::text::Weight::Regular))
                .color(palette(ui).accent);
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[0]);
                // Sub diagrams are indented under the diagram they belong to.
                ui.add_space(tree_row.depth as f32 * TREE_INDENT);
                if tree_row.has_children {
                    if expand_toggle(ui, tree_row.expanded, &row.meta.name).clicked()
                        && !self.expanded.remove(&id)
                    {
                        self.expanded.insert(id.clone());
                    }
                } else if nested {
                    leaf_marker(ui);
                }
                if ui.link(name).on_hover_text("View").clicked() {
                    self.open_diagram(&id, true);
                }
            });
            let dark = ui.visuals().dark_mode;
            let brightness = self.accent_brightness.of(dark);
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[1]);
                list_pill(
                    ui,
                    &row.type_label(),
                    TypeTone::of(row.meta.diagram_type).on_page(dark, brightness),
                    hiero_core::text::Weight::SemiBold,
                );
            });
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[2]);
                ui.label(date(&row.meta.updated_at));
            });
            // Drawn as the type is, so the two match.
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[3]);
                list_pill(
                    ui,
                    &row.status.label(),
                    status_tone(row.status).on_page(dark, brightness),
                    hiero_core::text::Weight::SemiBold,
                );
            });
            // Raised a little: centred on the row, they look low beside its text, whose letters
            // sit high in their line. At the right, as the last column takes the rest of the
            // width, so the list fills it.
            start(ui);
            ui.vertical(|ui| {
                ui.add_space(-LIST_BUTTON_RAISE);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if list_button(ui, "Delete").clicked() {
                        self.ask_delete(&id);
                    }
                    if list_button(ui, "Export").clicked() {
                        self.export(&id, None, ExportFormat::Zip);
                    }
                    if list_button(ui, "History").clicked() {
                        self.go(Page::History(id.clone()));
                    }
                    if list_button(ui, "Edit").clicked() {
                        self.open_diagram(&id, false);
                    }
                });
            });
            end_row(ui);
        }
    }

    /// The database in use, with a menu to switch to a recent one, open or create another, or
    /// go back to the default.
    pub(super) fn database_menu(&mut self, ui: &mut Ui) {
        enum Choice {
            Use(PathBuf),
            Open,
            New,
            Forget(Vec<PathBuf>),
        }
        let default = hiero_store::default_path();
        let current = self.databases.path.clone();
        let mut choice = None;
        let button = ui.menu_button(format!("Database: {}", database_name(&current)), |ui| {
            ui.label(RichText::new("Recent databases").weak());
            let mut missing = Vec::new();
            for path in &self.databases.locations.recent {
                let found = path.exists();
                if !found {
                    missing.push(path.clone());
                }
                let mut name = database_name(path);
                if Some(path) == default.as_ref() {
                    name.push_str(" (default)");
                }
                let folder = path.parent().map(display_folder).unwrap_or_default();
                let button = egui::Button::new(name)
                    .right_text(RichText::new(folder).weak())
                    .selected(*path == current);
                let item = ui
                    .add_enabled(found && *path != current, button)
                    .on_hover_text(path.display().to_string())
                    .on_disabled_hover_text(if found {
                        format!("In use: {}", path.display())
                    } else {
                        format!("Not found: {}", path.display())
                    });
                if item.clicked() {
                    choice = Some(Choice::Use(path.clone()));
                }
            }
            ui.separator();
            if ui.button("Open Database…").clicked() {
                choice = Some(Choice::Open);
            }
            if ui.button("New Database…").clicked() {
                choice = Some(Choice::New);
            }
            if let Some(default) = default.as_ref().filter(|d| **d != current)
                && ui.button("Use Default Database").clicked()
            {
                choice = Some(Choice::Use(default.clone()));
            }
            if !missing.is_empty() && ui.button("Forget Missing Databases").clicked() {
                choice = Some(Choice::Forget(missing));
            }
        });
        button
            .response
            .on_hover_text(format!("Diagrams are kept in {}", current.display()));
        let ctx = ui.ctx().clone();
        match choice {
            Some(Choice::Use(path)) => self.use_database(&path, &ctx),
            Some(Choice::Open) => self.open_database(&ctx),
            Some(Choice::New) => self.new_database(&ctx),
            Some(Choice::Forget(paths)) => self.forget_databases(&paths),
            None => {}
        }
    }
}
