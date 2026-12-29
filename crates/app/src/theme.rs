//! Colours and type.
//!
//! Packs get ripped on a workshop cutting mat, and the accent is the yellow of a knife.

use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Painter,
    Pos2, Rect, Shape, Stroke, TextStyle, Theme, Vec2, Visuals, epaint::Mesh, lerp, pos2,
    remap_clamp, vec2,
};
use mishrip_core::Rarity;

pub const MAT_LIT: Color32 = Color32::from_rgb(0x1b, 0x47, 0x3e);
pub const MAT: Color32 = Color32::from_rgb(0x0b, 0x21, 0x1d);
pub const MAT_LINE: Color32 = Color32::from_rgb(0x7f, 0xc4, 0xad);
/// Windows and sheets on top of the mat.
pub const RAISED: Color32 = Color32::from_rgb(0x17, 0x38, 0x31);
/// The top of a button, and its edge, which can be seen from the front.
pub const KEY: Color32 = Color32::from_rgb(0x2b, 0x5a, 0x4f);
pub const KEY_EDGE: Color32 = Color32::from_rgb(0x12, 0x35, 0x2d);
pub const INK: Color32 = Color32::from_rgb(0xec, 0xf1, 0xe7);
pub const INK_DIM: Color32 = Color32::from_rgb(0xa3, 0xbd, 0xb1);
pub const BLADE: Color32 = Color32::from_rgb(0xff, 0xb7, 0x33);
pub const BLADE_EDGE: Color32 = Color32::from_rgb(0xb8, 0x76, 0x18);
/// Where the best card of a pack may be waiting.
pub const HEADLINER: Color32 = Color32::from_rgb(0xff, 0x6f, 0x59);
/// The sign for oracle mode, which has to stand out from everything else, and its words on the mat.
pub const ORACLE: Color32 = Color32::from_rgb(0x7b, 0x4d, 0xf5);
pub const ORACLE_INK: Color32 = Color32::from_rgb(0xbd, 0xaa, 0xff);

pub fn rarity(rarity: Rarity) -> Color32 {
    match rarity {
        Rarity::Extra => Color32::from_rgb(0xc3, 0xb1, 0xe1),
        Rarity::Land => Color32::from_rgb(0xb4, 0xc4, 0x96),
        Rarity::Common => Color32::from_rgb(0xd3, 0xdb, 0xd5),
        Rarity::Uncommon => Color32::from_rgb(0x9f, 0xc8, 0xdc),
        Rarity::Rare => Color32::from_rgb(0xec, 0xca, 0x63),
        Rarity::Mythic => Color32::from_rgb(0xff, 0x84, 0x4a),
        Rarity::Special => Color32::from_rgb(0xc7, 0x86, 0xf2),
    }
}

const SERIF: &str = "serif";
const BOLD: &str = "bold";
/// Holds the signs for good places in a pack, the loudspeaker, and the star in the name of the
/// artist I☆LA.
const SIGNS: &str = "signs";

pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SERIF.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Dark);
    ctx.global_style_mut(|style| {
        for (text_style, font) in &mut style.text_styles {
            *font = match text_style {
                TextStyle::Button => bold(15.0),
                TextStyle::Heading => serif(22.0),
                TextStyle::Small => body(12.0),
                _ => body(15.0),
            };
        }
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.15;
        style.spacing.menu_margin = Margin::same(12);
        style.spacing.button_padding = vec2(14.0, 8.0);
        style.spacing.item_spacing = vec2(10.0, 6.0);
        style.spacing.scroll.fade.strength = 1.0;
        style.spacing.scroll.fade.size = 24.0;
        style.visuals = visuals();
    });
}

fn fonts() -> FontDefinitions {
    let files: [(&str, &'static [u8]); 4] = [
        (
            "body",
            include_bytes!("../assets/fonts/Cantarell-Regular.subset.otf"),
        ),
        (
            BOLD,
            include_bytes!("../assets/fonts/Cantarell-Bold.subset.otf"),
        ),
        (
            SERIF,
            include_bytes!("../assets/fonts/NotoSerif-SemiBold.subset.ttf"),
        ),
        (
            SIGNS,
            include_bytes!("../assets/fonts/NotoSansSymbols2-Regular.subset.ttf"),
        ),
    ];
    let mut fonts = FontDefinitions {
        font_data: Default::default(),
        families: Default::default(),
    };
    for (name, bytes) in files {
        let data = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.to_owned(), data);
    }
    let mut family = |family, names: &[&str]| {
        let names = names.iter().map(|&name| name.to_owned()).collect();
        fonts.families.insert(family, names);
    };
    // Cantarell has the arrows that Noto Serif lacks, which in turn has more accents.
    family(FontFamily::Proportional, &["body", SERIF, SIGNS]);
    family(FontFamily::Monospace, &["body", SERIF, SIGNS]);
    family(FontFamily::Name(BOLD.into()), &[BOLD, SERIF, SIGNS]);
    family(FontFamily::Name(SERIF.into()), &[SERIF, BOLD, SIGNS]);
    fonts
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = None;
    visuals.panel_fill = MAT;
    visuals.window_fill = RAISED;
    visuals.window_stroke = Stroke::new(1.0, MAT_LINE.gamma_multiply(0.25));
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.hyperlink_color = BLADE;
    visuals.selection.stroke = Stroke::new(2.0, BLADE);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK);
    for (state, fill, line) in [
        (&mut widgets.inactive, 0.10, 0.22),
        (&mut widgets.hovered, 0.20, 0.55),
        (&mut widgets.active, 0.28, 0.75),
        (&mut widgets.open, 0.20, 0.55),
    ] {
        state.weak_bg_fill = MAT_LINE.gamma_multiply(fill);
        state.bg_fill = state.weak_bg_fill;
        state.bg_stroke = Stroke::new(1.0, MAT_LINE.gamma_multiply(line));
        state.fg_stroke = Stroke::new(1.0, INK);
        state.corner_radius = CornerRadius::same(6);
        state.expansion = 0.0;
    }
    visuals
}

/// The cutting mat: lit from above the middle, ruled in squares.
pub fn paint_mat(painter: &Painter, rect: Rect) {
    const STEPS: u32 = 24;
    let light = pos2(rect.center().x, lerp(rect.y_range(), 0.42));
    let reach = rect.size().length() * 0.56;
    let mut mesh = Mesh::default();
    for row in 0..=STEPS {
        for column in 0..=STEPS {
            let at = |i: u32| i as f32 / STEPS as f32;
            let pos = pos2(
                lerp(rect.x_range(), at(column)),
                lerp(rect.y_range(), at(row)),
            );
            let distance = (pos - light).length() / reach;
            mesh.colored_vertex(pos, MAT_LIT.lerp_to_gamma(MAT, smooth(distance)));
            if row > 0 && column > 0 {
                let here = row * (STEPS + 1) + column;
                let above = here - STEPS - 1;
                mesh.add_triangle(above - 1, above, here - 1);
                mesh.add_triangle(above, here, here - 1);
            }
        }
    }
    painter.add(Shape::mesh(mesh));

    const SQUARE: f32 = 34.0;
    let middle = rect.center();
    let rule = |offset: i32, from: Pos2, to: Pos2| {
        let strength = if offset % 5 == 0 { 0.13 } else { 0.05 };
        painter.line_segment(
            [from, to],
            Stroke::new(1.0, MAT_LINE.gamma_multiply(strength)),
        );
    };
    let count = (rect.size() / 2.0 / SQUARE).ceil();
    for i in -(count.x as i32)..=count.x as i32 {
        let x = painter.round_to_pixel_center(middle.x + i as f32 * SQUARE);
        rule(i, pos2(x, rect.top()), pos2(x, rect.bottom()));
    }
    for i in -(count.y as i32)..=count.y as i32 {
        let y = painter.round_to_pixel_center(middle.y + i as f32 * SQUARE);
        rule(i, pos2(rect.left(), y), pos2(rect.right(), y));
    }
}

/// Eases in and out between 0 and 1.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far `time` is through a stretch that begins at `start`, from 0 to 1.
pub fn progress(time: f64, start: f64, seconds: f64) -> f32 {
    remap_clamp((time - start) as f32, 0.0..=seconds as f32, 0.0..=1.0)
}

/// A repeatable stand-in for randomness, from -1 to 1. Same input, same output.
pub fn jitter(seed: usize) -> f32 {
    let mut bits = (seed as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x85eb_ca6b);
    bits ^= bits >> 13;
    (bits % 2001) as f32 / 1000.0 - 1.0
}

/// A repeatable random direction and length, for scattering things.
pub fn scatter(seed: usize) -> Vec2 {
    vec2(jitter(seed * 2 + 1), jitter(seed * 2 + 2))
}
