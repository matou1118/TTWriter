//! The one place the integration tests build a headless egui harness.
//!
//! A `WordApp` frame needs the craft runtime installed on the egui context before the first frame
//! (kittest's builder runs one frame while it builds): on a bare context every command resolves to
//! app scope and the canvas's publish of its view commands asserts. The crate's own tests use
//! `test_harness::builder` for the same reason; integration tests cannot reach a `cfg(test)` module,
//! so this is their copy.

use egui_kittest::HarnessBuilder;

/// A harness builder whose context has the craft runtime installed with the framework's test spec.
pub fn builder<S>() -> HarnessBuilder<S> {
    egui_kittest::Harness::builder().with_context_setup(|ctx| {
        // A frame may draw a language name or a Chinese ribbon label in CJK on its first pass;
        // a CI runner has no CJK font. The crate's own tests do this in `test_harness`.
        cjk_stand_in(ctx);
        craft::ui::shell::embed::install(ctx, craft::ui::testing::install_spec(), &wordcraft_ui_egui::ui_fonts(wordcraft_ui_egui::i18n::Lang::EN))
            .expect("the craft runtime installs on a fresh test context");
    })
}

/// Draws a one-pixel stand-in for CJK characters on `ctx`. Kittest's missing-glyph policy panics, which
/// is right for the characters the interface's own fonts must carry; but craft-fonts is optional and a
/// CI runner has no CJK system font, while the interface names some things in their own script
/// (中文版式, 日本語…). Only Han, kana, Hangul and CJK punctuation are stood in for; any other missing
/// glyph still panics.
fn cjk_stand_in(ctx: &egui::Context) {
    fn cjk(c: char) -> bool {
        matches!(
            u32::from(c),
            0x1100..=0x11FF
                | 0x2E80..=0x2FDF
                | 0x3000..=0x30FF
                | 0x3130..=0x318F
                | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF
                | 0xA960..=0xA97F
                | 0xAC00..=0xD7FF
                | 0xF900..=0xFAFF
                | 0xFF00..=0xFFEF
                | 0x20000..=0x2FA1F
        )
    }
    ctx.add_glyph_rasterizer(egui::GlyphRasterizer::new("wordcraft::tests::cjk", |req| {
        let wanted = !req.cluster.is_empty() && req.cluster.chars().all(cjk);
        wanted.then(|| egui::RasterizedGlyph {
            bitmap: egui::GlyphBitmap {
                image: egui::ColorImage::new([1, 1], vec![egui::Color32::WHITE]),
                offset_px: egui::vec2(0.0, 0.0),
                is_color: false,
            },
            advance_px: req.font_size_px.max(1.0),
        })
    }));
}

/// One frame of `h` as the app's driver runs it: the runtime is first handed the input the app
/// makes (`WordApp::frame_input`: the command catalog, each command's state and the commands the
/// last frame fired, which the app runs), then the frame runs. `Harness::step` alone leaves a
/// fired command unrun and a command-bound control unnamed.
pub fn frame(h: &mut egui_kittest::Harness<'_, wordcraft_ui_egui::WordApp>) {
    let ctx = h.ctx.clone();
    craft::ui::shell::embed::before_input(&ctx, |out| h.state_mut().frame_input(out));
    h.step();
}
