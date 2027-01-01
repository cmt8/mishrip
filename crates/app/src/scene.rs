//! Draws what is lit, with shaders of our own, in between the flat shapes of egui.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{Color32, PaintCallback, Painter, Pos2, Rect, Rgba, TextureId, vec2};
use eframe::egui_glow::{CallbackFn, ShaderVersion};
use eframe::glow::{self, HasContext as _};
use mishrip_core::{Card, Finish};

use crate::space::{EYE, MAIN_LAMP, MAIN_LAMP_SIZE, Turn, Vec3, View, around, corners};
use crate::{card, theme, wrapper};

/// Everything the graphics card needs to draw the table and what is on it.
pub struct Scene {
    gl: Arc<glow::Context>,
    version: ShaderVersion,
    /// Drawing needs one, even though the shaders work out all corners by themselves.
    vertices: glow::VertexArray,
    settings: glow::Buffer,
    sharpness: Option<f32>,
    /// The shaders for the table, for each finish and for packs, as soon as they are needed.
    /// Without a value if one does not work here.
    mat: OnceCell<Option<glow::Program>>,
    cards: RefCell<HashMap<Film, Option<glow::Program>>>,
    packs: OnceCell<Option<glow::Program>>,
}

/// The table and the light on it, the same for everything in a frame.
#[derive(Clone, Copy)]
pub struct Room<'a> {
    /// Nothing if the graphics driver is too old for it.
    pub scene: Option<&'a Scene>,
    pub window: Rect,
    /// Size of a dot on the screen, in points.
    pub dot: f32,
    pub time: f32,
    /// The lamp in the player's hand.
    pub hand: Pos2,
    pub hand_light: f32,
}

/// A card, or a pile of them.
#[derive(Clone, Copy, Debug)]
pub struct Slab {
    pub center: Vec3,
    pub height: f32,
    pub turn: Turn,
    /// From front to back, as a share of its height.
    pub thick: f32,
    /// How light the edges of cards further down in a pile are, from 0 to 1.
    pub border: f32,
    /// Radius of its corners, as a share of its height.
    pub corner: f32,
    /// What is on the side that faces the player. Plain black without it.
    pub picture: Option<TextureId>,
    pub film: Film,
    /// How well its clear coat reflects, from 0 for dull cards to 1.
    pub gloss: f32,
    /// From here down reflections are faint, in heights of the card above its middle.
    pub artist: f32,
    /// The plate with the number of a serialized card, in heights of the card from its middle.
    pub plate: Option<Rect>,
    /// From 0 when it lies there untouched to 1 in the hand.
    pub lit: f32,
    /// How dark its shadow is, from 0 to 1.
    pub shadow: f32,
    pub glow: Option<Glow>,
    /// Makes its film a little different from that of others.
    pub seed: f32,
}

/// Light that comes out from under something.
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub colour: Color32,
    pub strength: f32,
    /// How far it reaches, as a share of the height of what is on top.
    pub reach: f32,
    /// How much of it comes in beams, from 0 to 1.
    pub beams: f32,
}

/// A booster pack, or what is left of it.
#[derive(Clone, Copy, Debug)]
pub struct Pouch<'a> {
    /// Its middle, half way between its front and its back.
    pub center: Vec3,
    pub height: f32,
    pub turn: Turn,
    pub picture: TextureId,
    /// How many times the picture is halved in size at least, which takes it out of focus.
    pub blur: f32,
    /// Where the picture begins and ends from row to row, as shares of the height to either
    /// side of its middle.
    pub sides: &'a [Side; SIDES],
    /// How far in from its ends the film has no ink on it, as a share of the height.
    pub bare: f32,
    /// How far it is torn along the top, from 0 to 1.
    pub tear: f32,
    /// Torn starting from the right instead of the left.
    pub from_right: bool,
    /// How far the cards have come out of it, as a share of its height.
    pub pulled: f32,
    /// How far the strip has flown away after it came off, from 0 to 1.
    pub flown: f32,
    /// From 0 when it lies there untouched to 1 in the hand.
    pub lit: f32,
    /// Gives it folds of its own.
    pub seed: f32,
}

/// Left and right end of a row.
pub type Side = [f32; 2];
/// How many rows of the picture are measured, evenly from top to bottom.
pub const SIDES: usize = 32;

/// What a pack is painted from. The shader knows them by their number, see pack.glsl.
#[derive(Clone, Copy, Debug)]
pub enum Piece {
    /// Its shadow on the mat.
    Shadow,
    /// The silver inside of its back, to be seen where it is torn.
    Inside,
    /// All of it that faces the player and is still in one piece.
    Front,
    /// The part of the strip along the top that has come loose.
    Strip,
}

impl Room<'_> {
    /// Paints the table. Returns whether that was possible.
    pub fn paint_mat(&self, painter: &Painter) -> bool {
        self.scene.is_some_and(|scene| scene.mat(painter, self))
    }

    /// Paints a card and its shadow. Returns whether that was possible.
    pub fn paint_card(&self, painter: &Painter, slab: &Slab) -> bool {
        self.scene
            .is_some_and(|scene| scene.card(painter, self, slab))
    }

    /// Paints pieces of a pack, one on top of the other. Returns whether that was possible.
    pub fn paint_pack(&self, painter: &Painter, pouch: &Pouch<'_>, pieces: &[Piece]) -> bool {
        self.scene
            .is_some_and(|scene| scene.pack(painter, self, pouch, pieces))
    }

    /// Whether the player looks at the back of it.
    pub fn shows_back(&self, slab: &Slab) -> bool {
        let to_eye = self.view().eye().mix(1.0, slab.center, -1.0);
        slab.turn.z.dot(to_eye) < 0.0
    }

    pub fn view(&self) -> View {
        View {
            window: self.window,
        }
    }

    /// Where the lamp in the player's hand is, in heights of the window, and how bright.
    fn hand_lamp(&self) -> [f32; 4] {
        let at = (self.hand - self.window.center()) / self.window.height();
        [at.x, -at.y, HAND_LAMP_HEIGHT, self.hand_light]
    }
}

impl Scene {
    /// Nothing if the graphics driver is too old.
    pub fn new(gl: Arc<glow::Context>) -> Option<Self> {
        let version = ShaderVersion::get(&gl);
        if !version.is_new_shader_interface() {
            log::warn!("cards stay flat, as {version:?} shaders cannot do more");
            return None;
        }
        let finest = gl
            .supported_extensions()
            .iter()
            .any(|name| name.ends_with("texture_filter_anisotropic"));
        // SAFETY: creating things and asking for a limit needs nothing but a working context.
        let (vertices, settings, sharpness) = unsafe {
            (
                gl.create_vertex_array(),
                gl.create_buffer(),
                finest.then(|| gl.get_parameter_f32(glow::MAX_TEXTURE_MAX_ANISOTROPY)),
            )
        };
        Some(Self {
            vertices: vertices.ok()?,
            settings: settings.ok()?,
            sharpness: sharpness.map(|most| most.clamp(1.0, 8.0)),
            version,
            gl,
            mat: OnceCell::new(),
            cards: RefCell::default(),
            packs: OnceCell::new(),
        })
    }

    /// Gets the shader for a finish ready, which takes a moment. Done early, nobody notices.
    pub fn prepare(&self, film: Film) {
        self.card_program(film);
    }

    fn card_program(&self, film: Film) -> Option<glow::Program> {
        *self.cards.borrow_mut().entry(film).or_insert_with(|| {
            let slab = include_str!("shaders/card.glsl");
            let vertex = [slab, include_str!("shaders/area.vert")];
            let fragment = [slab, include_str!("shaders/card.frag"), film.source()];
            self.build(film.label(), &vertex, &fragment, "Slab")
        })
    }

    fn build(
        &self,
        kind: &str,
        vertex: &[&str],
        fragment: &[&str],
        settings: &str,
    ) -> Option<glow::Program> {
        let head = format!(
            "{}\
            #ifdef GL_ES\n\
            precision highp float;\n\
            precision highp int;\n\
            #endif\n\
            const float EYE = {EYE:?};\n\
            const float ASPECT = {:?};\n\
            const float CARD = {:?};\n\
            const vec3 MAIN_LAMP = vec3({:?}, {:?}, {:?});\n\
            const float MAIN_LAMP_SIZE = {MAIN_LAMP_SIZE:?};\n",
            self.version.version_declaration(),
            card::ASPECT,
            card::THICK,
            MAIN_LAMP.x,
            MAIN_LAMP.y,
            MAIN_LAMP.z,
        );
        let light = include_str!("shaders/light.glsl");
        let source = |parts: &[&str]| head.clone() + light + &parts.concat();
        match link(&self.gl, &source(vertex), &source(fragment)) {
            Ok(program) => {
                // SAFETY: the program was linked just now, in this context.
                unsafe {
                    let block = self.gl.get_uniform_block_index(program, settings);
                    if let Some(block) = block {
                        self.gl.uniform_block_binding(program, block, 0);
                    }
                }
                Some(program)
            }
            Err(error) => {
                log::error!("the shader for {kind} does not work: {error}");
                None
            }
        }
    }

    fn mat(&self, painter: &Painter, room: &Room<'_>) -> bool {
        let program = self.mat.get_or_init(|| {
            let table = include_str!("shaders/mat.glsl");
            let vertex = [table, include_str!("shaders/area.vert")];
            let fragment = [table, include_str!("shaders/mat.frag")];
            self.build("the mat", &vertex, &fragment, "Table")
        });
        let Some(program) = *program else {
            return false;
        };
        let colour = |colour: Color32| colour.to_normalized_gamma_f32();
        let settings = [
            [0.0, 0.0, room.window.width(), room.window.height()],
            [
                room.window.width(),
                room.window.height(),
                room.dot,
                room.time,
            ],
            room.hand_lamp(),
            colour(theme::MAT_LIT),
            colour(theme::MAT),
            colour(theme::MAT_LINE),
        ];
        self.draw(painter, room, program, &settings, None, 4);
        true
    }

    fn card(&self, painter: &Painter, room: &Room<'_>, slab: &Slab) -> bool {
        let program = self.card_program(slab.film);
        let Some(program) = program.or_else(|| self.card_program(Film::PLAIN)) else {
            return false;
        };
        let view = room.view();
        let Slab {
            center,
            height,
            turn,
            ..
        } = *slab;
        let flat = corners(vec2(height * card::ASPECT, height));
        let ends: [Vec3; 8] = std::array::from_fn(|i| {
            let side = if i < 4 { 0.5 } else { -0.5 };
            let z = side * slab.thick * height;
            turn.apply(Vec3 { z, ..flat[i % 4] }).mix(1.0, center, 1.0)
        });
        // Shadows get softer the higher something is.
        let highest = ends.iter().map(|end| end.z).fold(0.0, f32::max);
        let near = around(ends.map(|end| view.project(end))).expand(0.03 * height + 2.0);
        let glow = slab.glow.map_or(0.0, |glow| 1.6 * glow.reach * height);
        let below = ends.map(|end| view.project(Vec3 { z: 0.0, ..end }));
        let below = around(below).expand(0.5 * highest + glow + 3.0);
        let thrown = around(ends.map(|end| view.shadow(end))).expand(0.35 * highest + 3.0);
        let area = (near | below | thrown).intersect(room.window);
        if !area.is_positive() {
            return true;
        }

        let window = room.window;
        let beams = slab.glow.map_or(0.0, |glow| glow.beams);
        let glow = slab.glow.map_or([0.0; 4], |glow| {
            let [r, g, b, _] = Rgba::from(glow.colour).to_array();
            let [r, g, b] = [r, g, b].map(|part| part * glow.strength);
            [r, g, b, glow.reach]
        });
        let area = area.translate(-window.min.to_vec2());
        let settings = [
            [area.left(), area.top(), area.right(), area.bottom()],
            [window.width(), window.height(), room.dot, room.time],
            [turn.x.x, turn.x.y, turn.x.z, 0.0],
            [turn.y.x, turn.y.y, turn.y.z, 0.0],
            [turn.z.x, turn.z.y, turn.z.z, 0.0],
            [center.x, center.y, center.z, height],
            [slab.corner, painter.opacity(), slab.lit, slab.seed],
            room.hand_lamp(),
            glow,
            [beams, slab.shadow, slab.gloss, slab.thick],
            [slab.border, slab.artist, 0.0, 0.0],
            slab.plate.map_or([0.0; 4], |plate| {
                let (middle, half) = (plate.center(), 0.5 * plate.size());
                [middle.x, -middle.y, half.x, half.y]
            }),
        ];
        let picture = slab.picture.map(|picture| (picture, 0.0));
        self.draw(painter, room, program, &settings, picture, 4);
        true
    }

    fn pack(
        &self,
        painter: &Painter,
        room: &Room<'_>,
        pouch: &Pouch<'_>,
        pieces: &[Piece],
    ) -> bool {
        let program = self.packs.get_or_init(|| {
            let shape = format!(
                "const float WIDTH = {:?};\n\
                const float THICK = {:?};\n\
                const float TEAR = {:?};\n\
                const float CARDS_END = {:?};\n\
                const int SIDES = {SIDES};\n",
                wrapper::ASPECT,
                wrapper::THICK,
                wrapper::TEAR,
                -wrapper::CARDS_DOWN - 0.5 * wrapper::CARDS,
            );
            let pack = include_str!("shaders/pack.glsl");
            let vertex = [&shape, pack, include_str!("shaders/pack.vert")];
            let fragment = [&shape, pack, include_str!("shaders/pack.frag")];
            self.build("packs", &vertex, &fragment, "Pack")
        });
        let Some(program) = *program else {
            return false;
        };
        let view = room.view();
        let Pouch {
            center,
            height,
            turn,
            ..
        } = *pouch;
        let size = vec2(height * wrapper::ASPECT, height);
        let ends = corners(size).map(|corner| turn.apply(corner).mix(1.0, center, 1.0));
        // Shadows get softer the higher something is. That of the strip reaches further.
        let highest = ends.iter().map(|end| end.z).fold(0.0, f32::max);
        let strip = if pouch.tear > 0.0 { 0.3 * height } else { 0.0 };
        let below = around(ends.map(|end| view.project(Vec3 { z: 0.0, ..end })));
        let thrown = around(ends.map(|end| view.shadow(end)));
        let area = below.expand(0.5 * highest + 3.0) | thrown.expand(0.35 * highest + strip + 3.0);
        let window = room.window;
        let area = area.translate(-window.min.to_vec2());
        let mut settings = vec![
            [area.left(), area.top(), area.right(), area.bottom()],
            [window.width(), window.height(), room.dot, room.time],
            [turn.x.x, turn.x.y, turn.x.z, 0.0],
            [turn.y.x, turn.y.y, turn.y.z, 0.0],
            [turn.z.x, turn.z.y, turn.z.z, 0.0],
            [center.x, center.y, center.z, height],
            room.hand_lamp(),
            [painter.opacity(), pouch.lit, pouch.seed, pouch.tear],
            [0.0; 4],
            [pouch.pulled, pouch.flown, pouch.bare, 0.0],
        ];
        let (two_rows, _) = pouch.sides.as_chunks::<2>();
        settings.extend(two_rows.iter().map(|[[a, b], [c, d]]| [*a, *b, *c, *d]));
        for &piece in pieces {
            // Enough corners for everything that is round to look it.
            let (columns, rows) = match piece {
                Piece::Shadow => (1, 1),
                Piece::Inside => (32, 4),
                Piece::Front => (40, 60),
                Piece::Strip => (10, 110),
            };
            let toward = if pouch.from_right { -1.0 } else { 1.0 };
            settings[8] = [columns as f32, rows as f32, piece as u8 as f32, toward];
            let corners = rows * (2 * columns + 4);
            let picture = Some((pouch.picture, pouch.blur));
            self.draw(painter, room, program, &settings, picture, corners);
        }
        true
    }

    fn draw(
        &self,
        painter: &Painter,
        room: &Room<'_>,
        program: glow::Program,
        settings: &[[f32; 4]],
        picture: Option<(TextureId, f32)>,
        corners: i32,
    ) {
        let bytes: Vec<u8> = settings
            .iter()
            .flatten()
            .flat_map(|n| n.to_ne_bytes())
            .collect();
        let (vertices, buffer, sharpness) = (self.vertices, self.settings, self.sharpness);
        let draw = CallbackFn::new(move |_, painter| {
            let gl = painter.gl();
            let blur = picture.map_or(0.0, |(_, blur)| blur);
            let picture = picture.and_then(|(picture, _)| painter.texture(picture));
            // SAFETY: all of these belong to the context that egui draws with. What this
            // changes, egui sets again for itself afterwards.
            unsafe {
                gl.use_program(Some(program));
                gl.bind_vertex_array(Some(vertices));
                gl.bind_buffer_base(glow::UNIFORM_BUFFER, 0, Some(buffer));
                gl.buffer_data_u8_slice(glow::UNIFORM_BUFFER, &bytes, glow::STREAM_DRAW);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, picture);
                if picture.is_some() {
                    gl.tex_parameter_f32(glow::TEXTURE_2D, glow::TEXTURE_MIN_LOD, blur);
                    if let Some(most) = sharpness {
                        let what = glow::TEXTURE_MAX_ANISOTROPY;
                        gl.tex_parameter_f32(glow::TEXTURE_2D, what, most);
                    }
                }
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, corners);
                gl.bind_vertex_array(None);
            }
        });
        painter.add(PaintCallback {
            rect: room.window,
            callback: Arc::new(draw),
        });
    }
}

/// The finish describes the physical card. A few printings have their own embossing
/// pattern, so the shader cache and warm-up queue must distinguish them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Film {
    Standard(Finish),
    CostumeChange,
    Headliner,
    Vault,
    BreakingNews,
}

impl Film {
    pub const PLAIN: Self = Self::Standard(Finish::Nonfoil);

    pub fn for_card(card: &Card, finish: Finish) -> Self {
        if !matches!(finish, Finish::Raised | Finish::Textured) {
            return Self::Standard(finish);
        }
        match (finish, card.set.as_str(), card.number.parse::<u16>().ok()) {
            (Finish::Textured, "SPM", Some(235..=241)) => Self::CostumeChange,
            (Finish::Raised, "TLA", Some(363)) => Self::Headliner,
            (Finish::Raised, "BIG", Some(61..=65)) => Self::Vault,
            (Finish::Textured, "OTP", Some(66..=80)) => Self::BreakingNews,
            _ => Self::Standard(finish),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Standard(finish) => finish.label(),
            Self::CostumeChange => "Costume change",
            Self::Headliner => "Raised headliner",
            Self::Vault => "Raised vault frame",
            Self::BreakingNews => "Textured Breaking News",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::CostumeChange => include_str!("shaders/films/costume_change.glsl"),
            Self::Headliner => include_str!("shaders/films/headliner.glsl"),
            Self::BreakingNews => concat!(
                "#define BREAKING_NEWS\n",
                include_str!("shaders/films/textured.glsl")
            ),
            Self::Vault => concat!(
                "#define VAULT_FRAME\n",
                include_str!("shaders/films/raised.glsl")
            ),
            Self::Standard(finish) => match finish {
                Finish::Nonfoil => include_str!("shaders/films/nonfoil.glsl"),
                Finish::Foil => include_str!("shaders/films/foil.glsl"),
                Finish::Etched => include_str!("shaders/films/etched.glsl"),
                Finish::Silver => include_str!("shaders/films/silver.glsl"),
                Finish::SilverScroll => include_str!("shaders/films/silver_scroll.glsl"),
                Finish::DoubleRainbow => include_str!("shaders/films/double_rainbow.glsl"),
                Finish::Fracture => include_str!("shaders/films/fracture.glsl"),
                Finish::Facet => include_str!("shaders/films/facet.glsl"),
                Finish::Galaxy => include_str!("shaders/films/galaxy.glsl"),
                Finish::Singularity => include_str!("shaders/films/singularity.glsl"),
                Finish::Halo => include_str!("shaders/films/halo.glsl"),
                Finish::Dragonscale => include_str!("shaders/films/dragonscale.glsl"),
                Finish::Surge => include_str!("shaders/films/surge.glsl"),
                Finish::Textured => include_str!("shaders/films/textured.glsl"),
                Finish::Cosmic => include_str!("shaders/films/cosmic.glsl"),
                Finish::NeonInk => include_str!("shaders/films/neon_ink.glsl"),
                Finish::Raised => include_str!("shaders/films/raised.glsl"),
                Finish::OilSlick => include_str!("shaders/films/oil_slick.glsl"),
                Finish::Gold => include_str!("shaders/films/gold.glsl"),
                Finish::GleamingGold => include_str!("shaders/films/gleaming_gold.glsl"),
                Finish::Signed => include_str!("shaders/films/signed.glsl"),
                Finish::StampedFoil => include_str!("shaders/films/stamped_foil.glsl"),
                Finish::GoldStamped => include_str!("shaders/films/gold_stamped.glsl"),
                Finish::InvisibleInk => include_str!("shaders/films/invisible_ink.glsl"),
                Finish::Mana => include_str!("shaders/films/mana.glsl"),
                Finish::Confetti => include_str!("shaders/films/confetti.glsl"),
                Finish::StepAndCompleat => include_str!("shaders/films/step_and_compleat.glsl"),
                Finish::Embossed => include_str!("shaders/films/embossed.glsl"),
            },
        }
    }
}

/// How far above the mat the player holds the lamp, in heights of the window.
const HAND_LAMP_HEIGHT: f32 = 0.55;

fn link(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    // SAFETY: only uses what it has created itself, in the order the standard asks for.
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, source) in [
            (glow::VERTEX_SHADER, vertex),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        let works = gl.get_program_link_status(program);
        let mut report = gl.get_program_info_log(program);
        for shader in shaders {
            report += &gl.get_shader_info_log(shader);
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        if works {
            return Ok(program);
        }
        gl.delete_program(program);
        Err(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embossing_patterns_belong_to_their_printings() {
        let catalog = mishrip_core::catalog();
        for (id, sheet, count, finish, film) in [
            (
                "otj-collector",
                "textured breaking news",
                15,
                Finish::Textured,
                Film::BreakingNews,
            ),
            (
                "otj-collector",
                "raised vault frame",
                5,
                Finish::Raised,
                Film::Vault,
            ),
            (
                "spm-collector",
                "costume change",
                7,
                Finish::Textured,
                Film::CostumeChange,
            ),
            (
                "tla-collector",
                "raised foil headliner",
                1,
                Finish::Raised,
                Film::Headliner,
            ),
            (
                "blb-collector",
                "anime",
                21,
                Finish::Raised,
                Film::Standard(Finish::Raised),
            ),
        ] {
            let product = catalog.iter().find(|p| p.id == id).unwrap();
            let positions = &product
                .sheets
                .iter()
                .find(|s| s.name == sheet)
                .unwrap()
                .positions;
            assert_eq!(positions.len(), count);
            for &i in positions {
                let card = &product.cards[i];
                assert_eq!(Film::for_card(card, finish), film, "{}", card.name);
                assert_eq!(Film::for_card(card, Finish::Nonfoil), Film::PLAIN);
                assert_eq!(
                    Film::for_card(card, Finish::Foil),
                    Film::Standard(Finish::Foil)
                );
            }
        }
        for product in &catalog {
            for card in &product.cards {
                let textured = Film::for_card(card, Finish::Textured).source();
                assert_eq!(
                    textured.contains("to_outline"),
                    card.set == "SPM" && card.treatment == "Costume change"
                );
                let raised = Film::for_card(card, Finish::Raised).source();
                assert_eq!(
                    raised.contains("LIMBS"),
                    card.set == "TLA" && card.number == "363"
                );
            }
        }
    }
}
