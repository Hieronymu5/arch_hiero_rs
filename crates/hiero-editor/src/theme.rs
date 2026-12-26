//! The prototype's colours for the light and dark themes, and the look of form fields, shared by
//! the app's pages and the editor's properties panel.

use egui::{Color32, Ui};

/// How far page content is indented from the window's margin, to line up with the app logo's
/// lettering, which is inset in its image.
pub const CONTENT_INSET: i8 = 9;

/// The prototype's colours for one theme.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub accent: Color32,
    pub on_accent: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub input_border: Color32,
    /// Table rules and other subtle dividers.
    pub border: Color32,
    pub error: Color32,
    pub surface: Color32,
    /// A secondary button's face, raised off the page.
    pub raised: Color32,
}

pub const DARK: Palette = Palette {
    accent: Color32::from_rgb(0x6c, 0xb2, 0xff),
    on_accent: Color32::from_rgb(0x0f, 0x12, 0x15),
    text: Color32::from_rgb(0xe6, 0xe9, 0xed),
    text_muted: Color32::from_rgb(0xa3, 0xac, 0xb6),
    input_border: Color32::from_rgb(0x8b, 0x94, 0x9e),
    border: Color32::from_rgb(0x35, 0x3c, 0x44),
    error: Color32::from_rgb(0xff, 0x8a, 0x80),
    surface: Color32::from_rgb(0x17, 0x1b, 0x20),
    raised: Color32::from_rgb(0x2b, 0x30, 0x37),
};

pub const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(0x0b, 0x5c, 0xad),
    on_accent: Color32::WHITE,
    text: Color32::from_rgb(0x1b, 0x1f, 0x24),
    text_muted: Color32::from_rgb(0x57, 0x60, 0x6a),
    input_border: Color32::from_rgb(0x6e, 0x77, 0x81),
    border: Color32::from_rgb(0xd0, 0xd7, 0xde),
    error: Color32::from_rgb(0xb3, 0x26, 0x1e),
    surface: Color32::WHITE,
    raised: Color32::WHITE,
};

/// The app's primary colour, for buttons, links, focus rings, and the editor's selection: the
/// prototype's Graphite, its light theme's shade and its dark theme's. Each passes WCAG AA,
/// 4.5:1, against the backgrounds and as a button's fill under the theme's `on_accent` text.
pub const ACCENT: (Color32, Color32) = (
    Color32::from_rgb(0x4b, 0x55, 0x63),
    Color32::from_rgb(0xc0, 0xc7, 0xd1),
);

/// How many steps the accent's brightness goes either way of the colour as designed, which is
/// in the middle. The last step either way is as far as the colour can go, and the others share
/// it.
pub const BRIGHTNESS_STEPS: i8 = 5;

/// The most white, or black, a shade takes, however readable it would stay.
const MAX_MIX: f32 = 0.35;

/// The least contrast WCAG AA asks of text.
const AA: f32 = 4.5;

/// The least contrast WCAG AA asks of large text and of controls' outlines.
const AA_LARGE: f32 = 3.0;

/// How much lighter than designed the accent is in each theme, in steps from
/// `-BRIGHTNESS_STEPS` to `BRIGHTNESS_STEPS`, or darker below 0. Each theme keeps its own, as a
/// colour that reads well on light may want to differ on dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brightness {
    pub light: i8,
    pub dark: i8,
}

impl Brightness {
    /// The steps in the theme `dark` or light.
    pub const fn of(self, dark: bool) -> i8 {
        if dark { self.dark } else { self.light }
    }

    /// With `steps` in the theme `dark` or light, kept within the slider's ends.
    #[must_use]
    pub fn with(self, dark: bool, steps: i8) -> Self {
        let steps = steps.clamp(-BRIGHTNESS_STEPS, BRIGHTNESS_STEPS);
        if dark {
            Self {
                dark: steps,
                ..self
            }
        } else {
            Self {
                light: steps,
                ..self
            }
        }
    }
}

/// How much white a shade can take, to make it lighter, and how much black, to make it darker,
/// and stay readable, each from 0 to `MAX_MIX`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixLimits {
    pub lighter: f32,
    pub darker: f32,
}

/// What the accent is drawn against in each theme: the page, the text on a button filled with
/// it, and the panels and raised buttons it's text on.
fn accent_grounds(dark: bool) -> &'static [Color32] {
    const LIGHT_GROUNDS: [Color32; 2] = [Color32::from_gray(248), Color32::WHITE];
    const DARK_GROUNDS: [Color32; 4] = [
        Color32::from_gray(27),
        Color32::from_rgb(0x0f, 0x12, 0x15),
        Color32::from_rgb(0x17, 0x1b, 0x20),
        Color32::from_rgb(0x2b, 0x30, 0x37),
    ];
    if dark { &DARK_GROUNDS } else { &LIGHT_GROUNDS }
}

/// `color` mixed with white by `amount`, from 0 to 1, or with black when it's below 0.
pub fn mixed_shade(color: Color32, amount: f32) -> Color32 {
    shifted_ground(color, amount, None)
}

/// How much of the accent is in the white, or black, a background is shifted toward, when it
/// takes a tint: a light background made darker, or a dark one lighter.
const BACKGROUND_ACCENT_TINT: f32 = 0.6;

/// `color` mixed with white by `amount`, from 0 to 1, or with black when it's below 0; with
/// `tint`, toward that white or black with [`BACKGROUND_ACCENT_TINT`] of `tint` in it.
fn shifted_ground(color: Color32, amount: f32, tint: Option<Color32>) -> Color32 {
    let base = if amount > 0.0 { 255.0 } else { 0.0 };
    let toward = |channel: fn(&Color32) -> u8| {
        tint.map_or(base, |t| {
            base + (f32::from(channel(&t)) - base) * BACKGROUND_ACCENT_TINT
        })
    };
    let share = amount.abs().min(1.0);
    let mix = |c: u8, toward: f32| {
        let c = f32::from(c);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "rounded within 0 to 255"
        )]
        let mixed = (c + (toward - c) * share).round().clamp(0.0, 255.0) as u8;
        mixed
    };
    Color32::from_rgb(
        mix(color.r(), toward(Color32::r)),
        mix(color.g(), toward(Color32::g)),
        mix(color.b(), toward(Color32::b)),
    )
}

/// The accent `accent` when it tints the theme `dark`'s, or light's, backgrounds shifted by
/// `amount`: a light theme's made darker, or a dark theme's made lighter.
fn tint_for(dark: bool, amount: f32, accent: Color32) -> Option<Color32> {
    ((dark && amount > 0.0) || (!dark && amount < 0.0)).then_some(accent)
}

/// A colour's relative luminance, as WCAG defines it.
fn luminance(color: Color32) -> f32 {
    let channel = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// The contrast ratio between two colours, from 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// How much white and black `shade` can take and stay readable against each of `grounds`: at
/// least 4.5:1, or as readable as it is as designed, if that's less.
pub fn mix_limits_of(shade: Color32, grounds: &[Color32]) -> MixLimits {
    mix_limits_within(shade, grounds, AA)
}

/// How much white and black `shade` can take and keep a contrast of at least `least` against
/// each of `grounds`, or as much as it has as designed, if that's less.
fn mix_limits_within(shade: Color32, grounds: &[Color32], least: f32) -> MixLimits {
    let needed: Vec<f32> = grounds
        .iter()
        .map(|g| contrast(shade, *g).min(least))
        .collect();
    let readable = |amount: f32| {
        let mixed = mixed_shade(shade, amount);
        grounds
            .iter()
            .zip(&needed)
            .all(|(g, need)| contrast(mixed, *g) >= need - 1e-6)
    };
    MixLimits {
        lighter: furthest(&readable, 1.0, MAX_MIX),
        darker: furthest(&readable, -1.0, MAX_MIX),
    }
}

/// The most of white, `direction` 1, or black, -1, up to `max`, that's still `readable`.
/// Readability only falls the further it goes, so it's found by halving.
fn furthest(readable: &dyn Fn(f32) -> bool, direction: f32, max: f32) -> f32 {
    if readable(direction * max) {
        return max;
    }
    let (mut low, mut high) = (0.0, max);
    for _ in 0..20 {
        let middle = f32::midpoint(low, high);
        if readable(direction * middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// A theme's background shades: the page, the panels and fields on it, raised buttons, the
/// dividers, and the canvas round a diagram's paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grounds {
    pub page: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub border: Color32,
    pub canvas: Color32,
}

impl Grounds {
    /// The theme `dark`'s, or light's, as designed.
    pub const fn designed(dark: bool) -> Self {
        if dark {
            Self {
                page: Color32::from_gray(27),
                surface: DARK.surface,
                raised: DARK.raised,
                border: DARK.border,
                canvas: Color32::from_gray(10),
            }
        } else {
            Self {
                page: Color32::from_gray(248),
                surface: LIGHT.surface,
                raised: LIGHT.raised,
                border: LIGHT.border,
                canvas: Color32::WHITE,
            }
        }
    }
}

/// The most the light theme's background is darkened, as far as its text stays readable.
const MAX_LIGHT_BG_DARKEN: f32 = 0.2;
/// The most black the dark theme's background takes: down to black.
const MAX_DARK_BG_DARKEN: f32 = 1.0;
/// How far the dividers move with the background, so they still show.
const BORDER_SHIFT: f32 = 0.5;
/// How far the dark theme's raised buttons move with the background, so they keep their
/// contrast.
const RAISED_SHIFT: f32 = 0.51;

/// How much white and black the theme `dark`'s, or light's, backgrounds can take while what's
/// drawn on them, its text, muted text, errors, and the accent's `accent` shade, stays as
/// readable as WCAG AA asks, or as it is as designed, if that's less. A light background made
/// darker, or a dark one lighter, is tinted with the accent.
pub fn background_limits(dark: bool, accent: Color32) -> MixLimits {
    let designed = Grounds::designed(dark);
    let colors = if dark { DARK } else { LIGHT };
    let grounds = [
        (designed.page, 1.0),
        (designed.surface, 1.0),
        (designed.raised, if dark { RAISED_SHIFT } else { 1.0 }),
    ];
    let foregrounds = [colors.text, colors.text_muted, colors.error, accent];
    let needed: Vec<Vec<f32>> = grounds
        .iter()
        .map(|(g, _)| {
            foregrounds
                .iter()
                .map(|f| contrast(*g, *f).min(AA))
                .collect()
        })
        .collect();
    let readable = |amount: f32| {
        grounds.iter().zip(&needed).all(|((g, scale), needed)| {
            let shifted = shifted_ground(*g, amount * scale, tint_for(dark, amount, accent));
            foregrounds
                .iter()
                .zip(needed)
                .all(|(f, need)| contrast(shifted, *f) >= need - 1e-6)
        })
    };
    let (lighter, darker) = if dark {
        (MAX_MIX, MAX_DARK_BG_DARKEN)
    } else {
        (1.0, MAX_LIGHT_BG_DARKEN)
    };
    MixLimits {
        lighter: furthest(&readable, 1.0, lighter),
        darker: furthest(&readable, -1.0, darker),
    }
}

/// The theme `dark`'s, or light's, backgrounds `steps` lighter, or darker below 0: that share of
/// the way to as light, or as dark, as they can go with the accent's `accent` shade on them. A
/// light theme's made darker, or a dark theme's made lighter, take a little of the accent.
pub fn grounds_at(dark: bool, steps: i8, accent: Color32) -> Grounds {
    let designed = Grounds::designed(dark);
    if steps == 0 {
        return designed;
    }
    let amount = amount_at(steps, background_limits(dark, accent));
    let tint = tint_for(dark, amount, accent);
    let border = amount.abs().min(MAX_MIX) * BORDER_SHIFT * amount.signum();
    let raised = if dark { amount * RAISED_SHIFT } else { amount };
    Grounds {
        page: shifted_ground(designed.page, amount, tint),
        surface: shifted_ground(designed.surface, amount, tint),
        raised: shifted_ground(designed.raised, raised, tint),
        border: shifted_ground(designed.border, border, tint),
        canvas: shifted_ground(designed.canvas, amount, tint),
    }
}

/// The white, or black below 0, that `steps` mixes in, within `limits`.
pub fn amount_at(steps: i8, limits: MixLimits) -> f32 {
    let share = (f32::from(steps) / f32::from(BRIGHTNESS_STEPS)).clamp(-1.0, 1.0);
    if share > 0.0 {
        share * limits.lighter
    } else {
        share * limits.darker
    }
}

/// How much white and black the accent's shade can take in the theme `dark` or light.
pub fn mix_limits(dark: bool) -> MixLimits {
    let (light_shade, dark_shade) = ACCENT;
    let shade = if dark { dark_shade } else { light_shade };
    mix_limits_of(shade, accent_grounds(dark))
}

/// The accent's light and dark shades at `brightness`: in each theme, that share of the way to
/// as light, or as dark, as it can go there.
pub fn shades_at(brightness: Brightness) -> (Color32, Color32) {
    let (light, dark) = ACCENT;
    let at = |shade: Color32, steps: i8, dark: bool| {
        if steps == 0 {
            return shade;
        }
        mixed_shade(shade, amount_at(steps, mix_limits(dark)))
    };
    (
        at(light, brightness.light, false),
        at(dark, brightness.dark, true),
    )
}

/// A theme's text, muted text, and form fields' borders, and how far its grids move, at the
/// accent's brightness, the prototype's foreground brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foregrounds {
    pub text: Color32,
    pub text_muted: Color32,
    pub input_border: Color32,
    /// How far the brightness goes, from -1, as dark as it goes, to 1, as light, for the grids.
    pub share: f32,
}

impl Foregrounds {
    /// The canvas grid's `dot` made lighter or darker with the brightness, by up to `MAX_MIX`
    /// white or black: it isn't text, so it needn't stay as readable.
    pub fn grid(&self, dot: Color32) -> Color32 {
        mixed_shade(dot, self.share * MAX_MIX)
    }
}

/// The theme `dark`'s, or light's, text, muted text, and form fields' borders `steps` lighter,
/// or darker below 0: that share of the way to as far as they can go and stay readable on
/// `ground`'s page and surface (and, in the dark theme, its raised buttons). Text keeps WCAG AA,
/// 4.5:1, and borders 3:1.
pub fn foregrounds_at(dark: bool, steps: i8, ground: &Grounds) -> Foregrounds {
    let designed = if dark { DARK } else { LIGHT };
    let grounds: &[Color32] = if dark {
        &[ground.page, ground.surface, ground.raised]
    } else {
        &[ground.page, ground.surface]
    };
    let at = |shade: Color32, least: f32| {
        if steps == 0 {
            return shade;
        }
        mixed_shade(
            shade,
            amount_at(steps, mix_limits_within(shade, grounds, least)),
        )
    };
    Foregrounds {
        text: at(designed.text, AA),
        text_muted: at(designed.text_muted, AA),
        input_border: at(designed.input_border, AA_LARGE),
        share: (f32::from(steps) / f32::from(BRIGHTNESS_STEPS)).clamp(-1.0, 1.0),
    }
}

/// The accent's brightness and its shades at it, with the backgrounds' brightness and their
/// shades at it, worked out once.
#[derive(Clone, Copy, Debug, Default)]
struct AccentInUse {
    brightness: Brightness,
    shades: Option<(Color32, Color32)>,
    background: Brightness,
    /// The light theme's backgrounds and the dark theme's.
    grounds: Option<(Grounds, Grounds)>,
    /// The light theme's foregrounds and the dark theme's.
    foregrounds: Option<(Foregrounds, Foregrounds)>,
}

fn accent_id() -> egui::Id {
    egui::Id::unique("hiero-editor.accent")
}

fn accent_in_use(ctx: &egui::Context) -> AccentInUse {
    ctx.data(|d| d.get_temp(accent_id())).unwrap_or_default()
}

/// How much lighter or darker than designed the accent is, in each theme.
pub fn accent_brightness(ctx: &egui::Context) -> Brightness {
    accent_in_use(ctx).brightness
}

/// The accent's light theme shade and its dark theme shade, at its brightness.
pub fn accent_shades(ctx: &egui::Context) -> (Color32, Color32) {
    accent_in_use(ctx).shades.unwrap_or(ACCENT)
}

/// How much lighter or darker than designed the backgrounds are, in each theme.
pub fn background_brightness(ctx: &egui::Context) -> Brightness {
    accent_in_use(ctx).background
}

/// The light theme's backgrounds and the dark theme's, at their brightness.
pub fn grounds(ctx: &egui::Context) -> (Grounds, Grounds) {
    accent_in_use(ctx)
        .grounds
        .unwrap_or((Grounds::designed(false), Grounds::designed(true)))
}

/// The light theme's text colours and the dark theme's, at the accent's brightness.
pub fn foregrounds(ctx: &egui::Context) -> (Foregrounds, Foregrounds) {
    accent_in_use(ctx).foregrounds.unwrap_or_else(|| {
        (
            foregrounds_at(false, 0, &Grounds::designed(false)),
            foregrounds_at(true, 0, &Grounds::designed(true)),
        )
    })
}

/// Makes the accent `brightness` lighter or darker than designed from now on.
pub fn set_accent_brightness(ctx: &egui::Context, brightness: Brightness) {
    let in_use = accent_in_use(ctx);
    set_accent_with(ctx, brightness, in_use.background);
}

/// Makes the backgrounds `brightness` lighter or darker than designed from now on.
pub fn set_background_brightness(ctx: &egui::Context, brightness: Brightness) {
    let in_use = accent_in_use(ctx);
    set_accent_with(ctx, in_use.brightness, brightness);
}

fn set_accent_with(ctx: &egui::Context, brightness: Brightness, background: Brightness) {
    let shades = shades_at(brightness);
    let (light, dark) = shades;
    let grounds = (
        grounds_at(false, background.light, light),
        grounds_at(true, background.dark, dark),
    );
    let foregrounds = (
        foregrounds_at(false, brightness.light, &grounds.0),
        foregrounds_at(true, brightness.dark, &grounds.1),
    );
    ctx.data_mut(|d| {
        d.insert_temp(
            accent_id(),
            AccentInUse {
                brightness,
                shades: Some(shades),
                background,
                grounds: Some(grounds),
                foregrounds: Some(foregrounds),
            },
        );
    });
    for (theme, color, ground) in [
        (egui::Theme::Light, light, grounds.0),
        (egui::Theme::Dark, dark, grounds.1),
    ] {
        ctx.style_mut_of(theme, |style| {
            let visuals = &mut style.visuals;
            visuals.hyperlink_color = color;
            visuals.panel_fill = ground.page;
            visuals.window_fill = ground.page;
            visuals.extreme_bg_color = ground.canvas;
            visuals.widgets.noninteractive.bg_fill = ground.page;
            visuals.widgets.noninteractive.weak_bg_fill = ground.page;
        });
    }
    install_text_colors(ctx);
}

/// The colour of the editor's selection, in the accent's light shade, as the paper is always
/// white.
pub fn selection_color(ctx: &egui::Context) -> Color32 {
    accent_shades(ctx).0
}

/// The palette of the theme `ui` is drawn in, with the accent in use.
pub fn palette(ui: &Ui) -> Palette {
    let (light, dark) = accent_shades(ui.ctx());
    let (light_grounds, dark_grounds) = grounds(ui.ctx());
    let (light_text, dark_text) = foregrounds(ui.ctx());
    let (accent, ground, text, colors) = if ui.visuals().dark_mode {
        (dark, dark_grounds, dark_text, DARK)
    } else {
        (light, light_grounds, light_text, LIGHT)
    };
    Palette {
        accent,
        text: text.text,
        text_muted: text.text_muted,
        input_border: text.input_border,
        surface: ground.surface,
        raised: ground.raised,
        border: ground.border,
        ..colors
    }
}

/// Gives labels, headings, and buttons the prototype's text colours in each theme, in place of
/// egui's greys, which are too faint in the dark theme. Weak text, such as descriptions, gets the
/// prototype's muted colour. Both are at the accent's brightness.
///
/// Light text is drawn as heavily as dark, its glyphs' edges filled more than their coverage, as
/// browsers on macOS thicken text: egui's own light setting fills them only as much as they're
/// covered, which looks thin beside the prototype.
pub fn install_text_colors(ctx: &egui::Context) {
    let (light, dark) = foregrounds(ctx);
    for (theme, colors) in [(egui::Theme::Dark, dark), (egui::Theme::Light, light)] {
        ctx.style_mut_of(theme, |style| {
            let visuals = &mut style.visuals;
            visuals.weak_text_color = Some(colors.text_muted);
            visuals.widgets.noninteractive.fg_stroke.color = colors.text;
            visuals.widgets.inactive.fg_stroke.color = colors.text;
            visuals.text_options.color_transfer_function =
                egui::epaint::FontColorTransferFunction::DARK_MODE_DEFAULT;
        });
    }
}

mod buttons;
mod widgets;
pub use buttons::{
    ButtonIcon, PAGE_BUTTON_FONT_SIZE, accent_button, danger_button, icon_button, page_button,
    page_button_height, row_button,
};
pub use widgets::{
    DOWNLOAD_ICON, bar_tab, choice_button, choice_tab, copy_button, copy_icon, download_icon,
    element_button, field_label, form_style, palette_button, palette_button_with_room,
    palette_group_button, tag_icon,
};

#[cfg(test)]
mod tests;
