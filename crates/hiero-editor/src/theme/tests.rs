use super::*;

#[test]
fn the_accent_as_designed_keeps_its_shades() {
    assert_eq!(shades_at(Brightness::default()), ACCENT);
}

#[test]
fn each_end_of_the_brightness_stays_readable_in_its_theme() {
    let designed = ACCENT;
    for steps in [-BRIGHTNESS_STEPS, BRIGHTNESS_STEPS] {
        let (light, dark) = shades_at(Brightness {
            light: steps,
            dark: steps,
        });
        for (shade, was, dark_theme) in [(light, designed.0, false), (dark, designed.1, true)] {
            for ground in accent_grounds(dark_theme) {
                let needed = contrast(was, *ground).min(AA);
                // A rounding of the channels away.
                assert!(
                    contrast(shade, *ground) >= needed - 0.05,
                    "at {steps} on {ground:?}"
                );
            }
        }
    }
}

#[test]
fn lighter_steps_lighten_and_darker_ones_darken() {
    let limits = mix_limits(false);
    assert!(limits.lighter > 0.0 || limits.darker > 0.0);
    let (designed, _) = ACCENT;
    let (lighter, _) = shades_at(Brightness { light: 5, dark: 0 });
    let (darker, _) = shades_at(Brightness { light: -5, dark: 0 });
    assert!(luminance(darker) <= luminance(designed));
    assert!(luminance(lighter) >= luminance(designed));
    assert_ne!(lighter, darker);
}

#[test]
fn an_icon_button_is_as_wide_as_asked() {
    let ctx = egui::Context::default();
    let mut width = 0.0;
    ctx.run_ui(egui::RawInput::default(), |ui| {
        width = icon_button(ui, download_icon, "Download", 60.0)
            .rect
            .width();
    })
    .textures_delta
    .clear();
    assert!((width - 60.0).abs() < 0.01, "{width}");
}

#[test]
fn backgrounds_are_as_designed_in_the_middle() {
    for dark in [false, true] {
        let (light, dark_shade) = ACCENT;
        let accent = if dark { dark_shade } else { light };
        assert_eq!(grounds_at(dark, 0, accent), Grounds::designed(dark));
    }
}

#[test]
fn each_end_of_the_background_brightness_keeps_text_readable() {
    for dark in [false, true] {
        let (light, dark_shade) = ACCENT;
        let shade = if dark { dark_shade } else { light };
        let colors = if dark { DARK } else { LIGHT };
        let designed = Grounds::designed(dark);
        for steps in [-BRIGHTNESS_STEPS, BRIGHTNESS_STEPS] {
            let grounds = grounds_at(dark, steps, shade);
            for (before, after) in [
                (designed.page, grounds.page),
                (designed.surface, grounds.surface),
            ] {
                for text in [colors.text, colors.text_muted, colors.error, shade] {
                    let needed = contrast(before, text).min(AA);
                    assert!(
                        contrast(after, text) >= needed - 0.01,
                        "dark {dark} at {steps}: {after:?} under {text:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_dark_background_goes_down_to_black_and_the_light_one_lighter() {
    let (light, dark) = ACCENT;
    assert_eq!(
        grounds_at(true, -BRIGHTNESS_STEPS, dark).page,
        Color32::BLACK
    );
    let lighter = grounds_at(false, BRIGHTNESS_STEPS, light).page;
    assert!(luminance(lighter) > luminance(Grounds::designed(false).page));
    let darker = grounds_at(false, -BRIGHTNESS_STEPS, light).page;
    assert!(luminance(darker) < luminance(Grounds::designed(false).page));
}

#[test]
fn a_darker_light_background_and_a_lighter_dark_one_take_the_accent() {
    let (light, dark) = ACCENT;
    // Darker light grounds lean toward the accent's blue-grey, not plain grey.
    let darker = grounds_at(false, -BRIGHTNESS_STEPS, light).page;
    assert!(darker.b() > darker.r(), "{darker:?}");
    let lighter = grounds_at(true, BRIGHTNESS_STEPS, dark).page;
    assert!(lighter.b() > lighter.r(), "{lighter:?}");
    // Lighter light grounds and darker dark ones stay grey.
    let plain = grounds_at(false, BRIGHTNESS_STEPS, light).page;
    assert_eq!((plain.r(), plain.g()), (plain.g(), plain.b()));
    let black = grounds_at(true, -BRIGHTNESS_STEPS, dark).page;
    assert_eq!(black, Color32::BLACK);
}

#[test]
fn each_theme_keeps_its_own_brightness() {
    let b = Brightness::default().with(true, 3).with(false, -9);
    assert_eq!(
        b,
        Brightness {
            light: -BRIGHTNESS_STEPS,
            dark: 3
        }
    );
    assert_eq!(b.of(true), 3);
}

#[test]
fn text_follows_the_brightness_and_stays_readable() {
    for dark in [false, true] {
        let colors = if dark { DARK } else { LIGHT };
        let designed = Grounds::designed(dark);
        let neutral = foregrounds_at(dark, 0, &designed);
        assert_eq!(
            (neutral.text, neutral.text_muted, neutral.input_border),
            (colors.text, colors.text_muted, colors.input_border)
        );
        assert_eq!(neutral.grid(Color32::GRAY), Color32::GRAY);
        for steps in [-BRIGHTNESS_STEPS, BRIGHTNESS_STEPS] {
            let shifted = foregrounds_at(dark, steps, &designed);
            assert_ne!(shifted.text_muted, colors.text_muted, "dark {dark} {steps}");
            assert_ne!(shifted.grid(Color32::GRAY), Color32::GRAY);
            for ground in [designed.page, designed.surface] {
                for (text, least) in [
                    (shifted.text, AA),
                    (shifted.text_muted, AA),
                    (shifted.input_border, AA_LARGE),
                ] {
                    assert!(
                        contrast(text, ground) >= least - 0.01,
                        "dark {dark} at {steps}: {text:?} on {ground:?}"
                    );
                }
            }
        }
    }
    // Lighter is lighter, in the light theme's muted text too.
    let designed = Grounds::designed(false);
    assert!(
        luminance(foregrounds_at(false, BRIGHTNESS_STEPS, &designed).text_muted)
            > luminance(LIGHT.text_muted)
    );
}
