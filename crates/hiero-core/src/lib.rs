//! UI-free core of Arch Hiero: the diagram model, layout and routing rules, the drawing scene,
//! the SVG and draw.io exports, the diagram file format, and version history.

pub mod archimate;
pub mod arrow_jumps;
pub mod arrow_path;
pub mod arrow_style;
pub mod auto_layout;
pub mod base64;
pub mod c4;
pub mod clipboard;
pub mod color;
pub mod color_schemes;
pub mod count;
pub mod dark;
pub mod engine;
pub mod entity_attributes;
pub mod export;
pub mod figures;
pub mod file;
pub mod file_check;
pub mod flowchart;
pub mod geometry;
pub mod highlight;
pub mod history;
pub mod layout;
pub mod legend;
pub mod look;
pub mod model;
pub mod name_size;
pub mod palette;
pub mod perspectives;
pub mod props_doc;
pub mod routing;
pub mod scene;
pub mod stored;
pub mod tags;
pub mod text;
