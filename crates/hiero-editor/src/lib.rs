//! The generic egui diagram editor: painting scenes, the zoomable canvas, the palette,
//! selection, moving, resizing, connecting, and the properties panel frame. Each diagram type
//! plugs in through [`DiagramView`].

pub mod attributes_field;
pub mod canvas_names;
pub mod editor;
pub mod fonts;
pub mod formatting;
pub mod paint;
pub mod palette_groups;
#[cfg(feature = "testing")]
pub mod testing;
pub mod theme;
pub mod view;
pub mod widgets;

pub use editor::{
    ArrowLine, Bend, Change, DiagramEditor, DiagramRequest, DiagramView, Editor, PackGroup,
    PackItem, PaletteExtra, PalettePack, PropsCx, Slide, texts_of,
};
