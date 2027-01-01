//! Pick a pack, tear it open, look through the cards.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    Align, Color32, Context, CursorIcon, FontId, Frame, Galley, Key, Layout, Margin, Painter,
    Panel, Pos2, Rangef, Rect, Response, RichText, Sense, Shape, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, accesskit::Role, lerp, pos2, style::ScrollAnimation, vec2,
};
use eframe::glow;
use mishrip_core::{Finish, Omen, Places, Product, Pull, catalog};
use rand::{SeedableRng as _, rngs::StdRng};

use crate::about::{self, Switch, Switches};
use crate::buttons::{self, Action, FINGER, ICON, Icon, focus_ring};
use crate::card::{Body, Pose, centered, leaning};
use crate::collection::{Collection, Entry, Page, Saved};
use crate::glide::{self, Shown};
use crate::images::{self, Images};
use crate::layout::{self, Screen, side_margin};
use crate::odds::{self, Question};
use crate::oracle::{self, Oracle};
use crate::prices::{self, Prices};
use crate::scene::{Film, Room, Scene};
use crate::sheet::Sheet;
use crate::sound::{Noise, Sound};
use crate::spread::{Spread, Table, Wish, dragged, presses, wants_back};
use crate::theme;
use crate::tilt::{Sensor, Tilt};
use crate::wrapper::{self, Skins, Wrapper};

/// How long it takes to pull the cards out of a torn pack and to throw it away.
const UNWRAP_SECONDS: f64 = 1.15;
/// When they start to slide out, after they have only peeked out.
const SLIDE_OUT_SECONDS: f64 = 0.38;
/// When the front of the first card can be seen for the most part.
const CARDS_OUT_SECONDS: f64 = 0.84;
/// Tearing further than this and letting go finishes the job.
const COMMITTED: f32 = 0.45;
/// How bright the lamp in the player's hand is, next to the one above the table.
const HAND_LIGHT: f32 = 0.7;

/// What the game gets from outside. Tests have stand-ins for all of it.
pub(crate) struct Outside {
    pub(crate) pictures: images::Loader,
    pub(crate) prices: prices::Source,
    pub(crate) sound: Sound,
    pub(crate) sensor: Option<Box<dyn Sensor>>,
}

pub struct Mishrip {
    catalog: Vec<Product>,
    skins: Skins,
    images: Images,
    prices: Prices,
    /// Where the good cards lie in the packs that this was needed for so far.
    places: HashMap<usize, Places>,
    sound: Sound,
    /// How the phone is turned.
    tilt: Tilt,
    /// Nothing if the graphics driver is too old for 3D.
    scene: Option<Scene>,
    /// Finishes whose shaders will be needed soon.
    films: Vec<Film>,
    /// Where the lamp in the player's hand is, and how bright.
    hand: Pos2,
    hand_light: f32,
    collection: Collection,
    rng: StdRng,
    oracle: Oracle,
    /// How much room the sign for that takes in the header.
    badge: f32,
    /// Which of the decades the shelf shows, and the pack whose decade it shall scroll to.
    decade: usize,
    jump: Option<usize>,
    /// Where the player swipes from one side to the other.
    swiped: Option<Rect>,
    stage: Stage,
    sheet: Option<Sheet<Topic>>,
}

/// What a sheet on top of the game is about.
#[derive(Clone, Copy)]
enum Topic {
    /// The odds of a product, and perhaps of one card that was in it.
    Odds(usize, Option<Pull>),
    /// The game itself.
    About,
}

enum Stage {
    Shelf,
    /// All cards that the player has saved.
    Collection(Vec<Saved>),
    Sealed(Sealed),
    Opened(Box<Opened>),
}

/// A pack in hand. What is inside is already decided, so its pictures can start loading.
struct Sealed {
    product: usize,
    pulls: Vec<Pull>,
    /// What is known about it, if it came from the oracle.
    omen: Option<Omen>,
    body: Body,
    since: f64,
    /// How far the top is torn, from 0 to 1, and how fast that goes, per second.
    tear: f32,
    speed: f32,
    /// Tearing the rest of the way on its own.
    ripping: bool,
    from_right: bool,
}

/// An open pack, or a single card from the collection.
struct Opened {
    product: usize,
    /// What it was opened with, if it came from the oracle.
    seed: Option<u64>,
    spread: Spread,
    /// The pack, swinging back to where the player holds it after the last bit has torn.
    pack: Body,
    rest: Pose,
    from_right: bool,
    since: f64,
    /// The cards have been heard sliding out.
    slid_out: bool,
}

/// What has become of a closed pack.
enum Fate {
    /// The player still has it in hand.
    Held,
    /// It is open, and goes on from here.
    Torn(Pose),
    /// It is back on the shelf.
    PutBack,
}

/// How the texts below the packs on the shelf are written.
struct CaptionStyle {
    /// How wide a name may be, and all that is below it.
    name: f32,
    facts: f32,
    name_size: f32,
    short_months: bool,
}

/// What the shelf says about a pack.
struct Caption {
    name: Arc<Galley>,
    /// What kind of pack it is, when it came out and what it cost then.
    facts: Arc<Galley>,
    size: Vec2,
}

impl Caption {
    const GAP: f32 = 2.0;
    /// How much of the width the small "i" next to the facts takes.
    const SIGN: f32 = ICON + 6.0;

    fn paint(&self, painter: &Painter, at: Pos2) {
        painter.galley(at, self.name.clone(), theme::INK);
        let facts = at + vec2(0.0, self.size.y - self.facts.size().y);
        painter.galley(facts, self.facts.clone(), theme::INK_DIM);
    }

    /// Where the small "i" goes, and the room for a finger around it. That stays out of the next
    /// column.
    fn sign(&self, at: Pos2, across: Rangef) -> (Pos2, Rect) {
        let middle = at + self.size - vec2(0.5 * ICON, 0.5 * self.facts.size().y);
        let room = Rect::from_center_size(middle, vec2(FINGER, FINGER));
        let beyond = (room.right() - across.max).max(0.0);
        (middle, room.translate(vec2(-beyond, 0.0)))
    }
}

impl CaptionStyle {
    /// The texts are alike, so the longest ones decide what all of them look like.
    fn new(ui: &Ui, catalog: &[Product], name: f32, facts: f32) -> Self {
        const FULL: f32 = 19.0;
        let widest = |font: FontId, text: fn(&Product) -> String| {
            let texts = catalog.iter().map(text);
            let widths = texts.map(|text| buttons::width_of(ui, &text, font.clone()));
            widths.fold(1.0, f32::max)
        };
        // The longest names go on two lines, instead of making all others small.
        let longest = widest(theme::serif(FULL), |product| {
            let parts = product.set.split_inclusive(": ");
            parts.max_by_key(|part| part.len()).unwrap_or("").to_owned()
        });
        let sold = widest(FACTS, |product| sold(product, false));
        Self {
            name,
            facts,
            // Anything smaller is hard to read, so then a name may take two lines.
            name_size: (FULL * (name - 1.0) / longest).clamp(15.0, FULL),
            short_months: sold > facts - Caption::SIGN,
        }
    }

    /// The name of a set. One that is too long for a line has its subtitle on the next.
    fn name_of(&self, ui: &Ui, product: &Product) -> String {
        let font = theme::serif(self.name_size);
        let fits = |line: &str| buttons::width_of(ui, line, font.clone()) <= self.name;
        let on_two_lines = product.set.replace(": ", ":\n");
        // If those are too long as well, it is shorter without that.
        match !fits(&product.set) && on_two_lines.lines().all(fits) {
            true => on_two_lines,
            false => product.set.clone(),
        }
    }

    fn caption(&self, ui: &Ui, product: &Product) -> Caption {
        let painter = ui.painter();
        let (name, font) = (self.name_of(ui, product), theme::serif(self.name_size));
        // Neither the date nor the price is broken up.
        let sold = sold(product, self.short_months).replace(' ', "\u{a0}");
        let facts = format!("{}\n{}", product.kind, sold.replace(",\u{a0}", ", "));
        let name = painter.layout(name, font, theme::INK, self.name);
        let room = self.facts - Caption::SIGN;
        let facts = painter.layout(facts, FACTS, theme::INK_DIM, room);
        let height = name.size().y + Caption::GAP + facts.size().y;
        Caption {
            name,
            facts,
            size: vec2(self.facts, height),
        }
    }
}

/// How the small print on the shelf is written.
const FACTS: FontId = FontId::proportional(14.0);

/// How the packs stand on the shelf.
struct ShelfPlaces {
    columns: usize,
    /// Where the first column begins, and how wide each of them is.
    left: f32,
    cell: f32,
    /// Between the packs and the sides of their columns.
    margin: f32,
    pack: Vec2,
    /// The height of a heading, and the size of its letters.
    heading: f32,
    letters: f32,
    captions: CaptionStyle,
}

impl ShelfPlaces {
    fn new(ui: &Ui, whole: Rect, screen: Screen, catalog: &[Product]) -> Self {
        /// With more packs in a row, they would be hard to tell apart.
        const MOST: usize = 8;
        /// Enough for all that is said about a pack, and the small "i".
        const FACTS: f32 = 150.0;
        // The outermost packs line up with the header.
        let margin = side_margin(whole).min(14.0);
        let area = whole.shrink2(vec2(side_margin(whole) - margin, 0.0));
        // How wide a column has to be, the height of a heading and of the text below a pack, and
        // the size of the letters. A phone on its side has no height to spare.
        let (narrowest, heading, text, letters) = match screen {
            Screen::Low => (180.0, 42.0, 84.0, 21.0),
            _ => (176.0, 52.0, 110.0, 25.0),
        };
        let columns = ((area.width() / narrowest) as usize).clamp(2, MOST);
        let cell = (area.width() / columns as f32).min(400.0);
        // A whole row should fit on the screen, with its heading and the text below.
        let height = (area.height() - heading - text)
            .min((cell - 2.0 * margin) / wrapper::ASPECT)
            .clamp(180.0, 660.0);
        let pack = vec2(height * wrapper::ASPECT, height);
        let room = cell - 1.5 * margin;
        Self {
            columns,
            left: area.center().x - cell * columns as f32 / 2.0,
            cell,
            margin,
            pack,
            heading,
            letters,
            captions: CaptionStyle::new(ui, catalog, room, pack.x.max(FACTS).min(room)),
        }
    }

    fn width(&self) -> f32 {
        self.cell * self.columns as f32
    }

    /// Where a pack goes in a row that begins at `top`, and how far its column goes across.
    fn place(&self, column: usize, top: f32) -> (Rect, Rangef) {
        let left = self.left + column as f32 * self.cell;
        let pack = Rect::from_min_size(pos2(left + self.margin, top), self.pack);
        (pack, Rangef::new(left, left + self.cell))
    }
}

/// "Limited Edition Alpha Booster Pack, August 1993, $2.45"
fn summary(product: &Product) -> String {
    let Product { set, kind, .. } = product;
    format!("{set} {kind}, {}", sold(product, false))
}

/// When a pack came out, and what it cost then.
fn sold(product: &Product, short_month: bool) -> String {
    let Product {
        released, price, ..
    } = product;
    match released.split_once(' ') {
        Some((month, year)) if short_month => format!("{} {year}, {price}", &month[..3]),
        _ => format!("{released}, {price}"),
    }
}

impl Mishrip {
    /// Packs are random unless `seed` is given, which makes every pack repeatable.
    pub fn new(cc: &eframe::CreationContext<'_>, seed: Option<u64>) -> Self {
        let outside = Outside {
            pictures: images::from_scryfall,
            prices: prices::SCRYFALL,
            sound: Sound::new(),
            #[cfg(target_arch = "wasm32")]
            sensor: crate::tilt::sensor(),
            #[cfg(not(target_arch = "wasm32"))]
            sensor: None,
        };
        Self::with(outside, &cc.egui_ctx, cc.gl.clone(), seed)
    }

    /// Lets cards shine when the phone is tilted that this sensor is in.
    pub fn feel_with(&mut self, sensor: Box<dyn Sensor>) {
        self.tilt.feel_with(sensor);
    }

    pub(crate) fn with(
        outside: Outside,
        ctx: &Context,
        gl: Option<Arc<glow::Context>>,
        seed: Option<u64>,
    ) -> Self {
        theme::install(ctx);
        ctx.options_mut(|options| {
            // Fingers roll and rest more than egui expects. This is as much as on Android, where a
            // thumb may stay on a button for as long as it likes.
            options.input_options.max_click_dist = 8.0;
            options.input_options.max_click_duration = f64::INFINITY;
        });
        Self {
            catalog: catalog(),
            skins: Skins::new(ctx.clone()),
            images: Images::new(ctx.clone(), outside.pictures),
            prices: Prices::new(ctx.clone(), outside.prices),
            places: HashMap::new(),
            sound: outside.sound,
            tilt: Tilt::new(outside.sensor),
            scene: gl.and_then(Scene::new),
            films: Vec::new(),
            hand: Pos2::ZERO,
            hand_light: 0.0,
            collection: Collection::load(),
            rng: seed.map_or_else(rand::make_rng, StdRng::seed_from_u64),
            oracle: Oracle::new(),
            badge: 0.0,
            decade: 0,
            jump: None,
            swiped: None,
            stage: Stage::Shelf,
            sheet: None,
        }
    }

    /// Whether there is nothing to go back from, so that going back leaves the app.
    pub fn is_on_shelf(&self) -> bool {
        matches!(self.stage, Stage::Shelf) && !self.has_sheet()
    }

    /// Where the player swipes from one side to the other, to tear a pack or to look through its
    /// cards. Near the edge of a phone, that also looks like the gesture for going back.
    pub fn swiped(&self) -> Option<Rect> {
        self.swiped.filter(|_| !self.has_sheet())
    }

    /// Whether something lies on top of the game, and stays there.
    fn has_sheet(&self) -> bool {
        let sheet = self.sheet.as_ref();
        sheet.is_some_and(|sheet| !sheet.is_leaving())
    }

    /// Keeps quiet and saves the battery for as long as the game is not in front, as is right on a
    /// phone.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pause(&mut self, paused: bool) {
        self.sound.pause(paused);
        self.tilt.pause(paused);
    }

    /// One step back: from the odds to the pack, from a card to all of them, and from a pack or the
    /// collection to the shelf.
    fn go_back(&mut self, time: f64) {
        if self.has_sheet()
            && let Some(sheet) = &mut self.sheet
        {
            return sheet.leave(time);
        }
        if let Stage::Opened(opened) = &mut self.stage {
            if opened.spread.is_alone() {
                return self.open_collection();
            }
            let coming_out = time < opened.since + CARDS_OUT_SECONDS;
            if coming_out || opened.spread.go_back(time) {
                return;
            }
        }
        self.stage = Stage::Shelf;
    }

    /// Takes a new pack in hand, from where it is lying.
    fn pick(&mut self, product: usize, from: Pose, time: f64) {
        self.images.clear();
        self.skins.request(&self.catalog[product].wrapper.picture);
        let (omen, pulls) = match self.oracle.next(product, &self.catalog[product]) {
            Some((omen, pulls)) => (Some(omen), pulls),
            None => (None, self.catalog[product].open(&mut self.rng)),
        };
        let cards = &self.catalog[product].cards;
        for pull in &pulls {
            self.images.request(&cards[pull.card].image, pull);
        }
        for pull in &pulls {
            self.images.request(&cards[pull.card].back(), pull);
        }
        let names = pulls.iter().map(|pull| &*cards[pull.card].image.id);
        self.prices.request(names);
        known(&mut self.places, &self.catalog, product);
        self.films = films(
            pulls
                .iter()
                .map(|pull| Film::for_card(&cards[pull.card], pull.finish)),
        );
        self.sound.play(Noise::Pick);
        self.stage = Stage::Sealed(Sealed {
            product,
            pulls,
            omen,
            body: Body::at(from),
            since: time,
            tear: 0.0,
            speed: 0.0,
            ripping: false,
            from_right: false,
        });
    }

    /// Turns to the page with all cards that the player has saved.
    fn open_collection(&mut self) {
        let cards = self.collection.cards(&self.catalog);
        let card = |saved: &Saved| &self.catalog[saved.product].cards[saved.pull.card];
        self.prices
            .request(cards.iter().map(|saved| &*card(saved).image.id));
        self.images.retry_failed();
        self.films = films(
            cards
                .iter()
                .map(|saved| Film::for_card(card(saved), saved.pull.finish)),
        );
        self.stage = Stage::Collection(cards);
    }

    /// Takes one of the saved cards in hand, from where it is lying.
    fn pick_saved(&mut self, saved: Saved, from: Pose) {
        let Saved {
            product,
            pull,
            seed,
        } = saved;
        let back = self.catalog[product].cards[pull.card].back();
        self.images.request(&back, &pull);
        let places = known(&mut self.places, &self.catalog, product);
        let spread = Spread::alone(&self.catalog[product], places, pull, from);
        self.sound.play(Noise::Flip);
        self.stage = Stage::Opened(Box::new(Opened {
            product,
            seed,
            spread,
            // It is long gone.
            pack: Body::at(from),
            rest: from,
            from_right: false,
            since: f64::NEG_INFINITY,
            slid_out: true,
        }));
    }

    fn current_product(&self) -> Option<usize> {
        match &self.stage {
            Stage::Shelf | Stage::Collection(_) => None,
            Stage::Sealed(sealed) => Some(sealed.product),
            Stage::Opened(opened) => Some(opened.product),
        }
    }

    /// Works through what makes the first look at a card slow, a bit in each frame.
    fn prepare(&mut self, ctx: &Context) {
        if let Some(scene) = &self.scene
            && let Some(film) = self.films.pop()
        {
            scene.prepare(film);
            ctx.request_repaint();
        }
    }

    /// The player holds a lamp wherever the mouse is. Fingers have one while they touch.
    fn move_lamp(&mut self, ui: &Ui, seconds: f32) {
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let (place, light) = mouse.map_or((self.hand, 0.0), |mouse| (mouse, HAND_LIGHT));
        if self.hand_light < 0.01 {
            self.hand = place;
        }
        let step = 1.0 - (-9.0 * seconds).exp();
        self.hand += (place - self.hand) * step;
        self.hand_light += (light - self.hand_light) * step;
        if light == 0.0 && self.hand_light < 0.002 {
            // Really off, which saves the shaders work.
            self.hand_light = 0.0;
        }
        let near = if light == 0.0 { 0.0 } else { 0.01 };
        if self.hand.distance(place) > 1.0 || (light - self.hand_light).abs() > near {
            ui.ctx().request_repaint();
        }
    }

    fn room(&self, ctx: &Context, time: f64) -> Room<'_> {
        Room {
            scene: self.scene.as_ref(),
            window: ctx.viewport_rect(),
            dot: 1.0 / ctx.pixels_per_point(),
            time: (time % 3600.0) as f32,
            hand: self.hand,
            hand_light: self.hand_light,
        }
    }

    /// The logo, and icons in the corner. It is at the top of a `place`.
    fn header(&mut self, ui: &Ui, place: Rect, screen: Screen, time: f64) {
        /// What a phone on its side keeps free for the name of a pack or a card.
        const NAME: f32 = 140.0;
        let place = layout::inside(place);
        let line = place.with_max_y(place.top() + screen.header());
        let corner = |i: usize| {
            // It is the icon that lines up with the edge, and not the room around it.
            let right = line.right() + 0.5 * (FINGER - ICON);
            let middle = right - (i as f32 + 0.5) * FINGER;
            Rect::from_center_size(pos2(middle, line.center().y), vec2(FINGER, FINGER))
        };
        let muted = self.sound.is_muted();
        let (icon, label) = match muted {
            true => (Icon::Silence, "Turn the sound on"),
            false => (Icon::Sound, "Turn the sound off"),
        };
        if buttons::icon(ui, icon, label, corner(0)).1 || presses(ui, Key::M) > 0 {
            self.sound.mute(!muted);
        }
        if let Some(product) = self.current_product() {
            let sign = buttons::icon(ui, Icon::Info, "Odds", corner(1));
            self.odds_sign(product, sign, time);
        } else if buttons::icon(ui, Icon::Info, "About mishrip", corner(1)).1 {
            self.sheet = Some(Sheet::new(Topic::About, time));
        }
        let mut free = line.with_max_x(corner(1).left());
        let is_collection = matches!(self.stage, Stage::Collection(_));
        if self.current_product().is_none() {
            free.max.x = corner(2).left();
            let (icon, label) = match is_collection {
                true => (Icon::Saved, "Back to the packs"),
                false => (Icon::Save, "Your collection"),
            };
            if buttons::icon(ui, icon, label, corner(2)).1 {
                match is_collection {
                    true => self.stage = Stage::Shelf,
                    false => self.open_collection(),
                }
            }
        }
        if screen == Screen::Low && self.current_product().is_some() {
            // The pack takes up all of the height, so there is no logo.
            let (_, column) = layout::beside_hand(place);
            self.badge = self.oracle_sign(ui, free.with_min_x(column.left() + NAME), time);
            return;
        }
        let logo = logo(ui, line);
        if logo.1 {
            self.stage = Stage::Shelf;
            self.jump = Some(0);
        }
        self.badge = self.oracle_sign(ui, free.with_min_x(logo.0.right() + 10.0), time);
        if matches!(self.stage, Stage::Shelf) && screen != Screen::Upright {
            let start = pos2(logo.0.right() + 24.0, line.center().y);
            let end = free.right() - self.badge - 8.0;
            let size = vec2((end - start.x).min(340.0), 44.0);
            let place = Rect::from_min_size(start - vec2(0.0, 0.5 * size.y), size);
            self.decades(ui, place);
        }
    }

    /// Says that all packs come from the oracle, for as long as they do, at the end of a `place`.
    /// Returns how much room that takes.
    fn oracle_sign(&mut self, ui: &Ui, place: Rect, time: f64) -> f32 {
        const GAP: f32 = 6.0;
        if !self.oracle.is_on() {
            return 0.0;
        }
        let seed = match &self.stage {
            Stage::Shelf | Stage::Collection(_) => None,
            Stage::Sealed(sealed) => sealed.omen.map(|omen| omen.seed),
            Stage::Opened(opened) => opened.seed,
        };
        let long = match seed {
            Some(seed) => format!("Oracle, seed {seed}"),
            None => "Oracle mode".to_owned(),
        };
        let place = place.with_max_x(place.right() - GAP);
        let sign = (Icon::Eye, "Oracle mode is on", theme::ORACLE);
        let (width, is_pressed) = buttons::badge(ui, place, sign, &[&long, "Oracle"]);
        if is_pressed {
            self.sheet = Some(Sheet::new(Topic::About, time));
        }
        width + GAP
    }

    /// The small "i" that tells the odds of a pack, and whether it was pressed.
    fn odds_sign(&mut self, product: usize, (sign, is_pressed): (Response, bool), time: f64) {
        odds::hint(&sign, || Question {
            product: &self.catalog[product],
            places: known(&mut self.places, &self.catalog, product),
            pull: None,
        });
        if is_pressed {
            self.sheet = Some(Sheet::new(Topic::Odds(product, None), time));
        }
    }

    /// Says which decade the shelf shows, and leads to the others.
    fn decades(&mut self, ui: &Ui, place: Rect) {
        let groups = self.groups();
        let name = |(decade, _): &(u32, _)| format!("{decade}s");
        let names: Vec<String> = groups.iter().map(name).collect();
        if let Some(i) = buttons::choice(ui, place, &names, self.decade) {
            self.jump = Some(groups[i].1.start);
        }
    }

    fn shelf(&mut self, ui: &mut Ui, screen: Screen, time: f64) {
        let area = ui.max_rect();
        let places = ShelfPlaces::new(ui, area, screen, &self.catalog);
        let groups = self.groups();

        // The wheel also turns the shelf while the mouse is over the header, as after a click on a
        // decade. And before the mouse has moved once, when egui does not know where it is.
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let elsewhere = !mouse.is_some_and(|mouse| area.contains(mouse));
        let pass_wheel_on = elsewhere && self.sheet.is_none();
        let jump = self.jump.take();
        let mut packs = Vec::new();
        let mut decade = 0;
        let shelf = |ui: &mut Ui| {
            if pass_wheel_on {
                let delta = ui.input(|input| input.smooth_scroll_delta());
                ui.scroll_with_delta_animation(delta, ScrollAnimation::none());
            }
            let mut picked = None;
            for (i, (years, group)) in groups.into_iter().enumerate() {
                let start = pos2(places.left + places.margin, ui.cursor().top());
                let heading = Rect::from_min_size(start, vec2(places.width(), places.heading));
                ui.allocate_rect(heading, Sense::hover());
                if jump == Some(group.start) {
                    ui.scroll_to_rect(heading, Some(Align::TOP));
                }
                if heading.top() < lerp(area.y_range(), 0.4) {
                    decade = i;
                }
                let name = RichText::new(format!("The {years}s"));
                let layout = Layout::left_to_right(Align::Center);
                ui.new_child(UiBuilder::new().max_rect(heading).layout(layout))
                    .label(name.font(theme::serif(places.letters)));

                for first in group.clone().step_by(places.columns) {
                    let row = first..(first + places.columns).min(group.end);
                    let top = ui.cursor().top();
                    let mut bottom = top;
                    for i in row {
                        let (pack, across) = places.place(i - first, top);
                        packs.push(pack);
                        let (end, pose) = self.on_shelf(ui, i, pack, across, &places, time);
                        picked = picked.or(pose.map(|pose| (i, pose)));
                        bottom = bottom.max(end);
                    }
                    let start = pos2(places.left, top);
                    let size = vec2(places.width(), bottom + 1.4 * places.margin - top);
                    ui.allocate_rect(Rect::from_min_size(start, size), Sense::hover());
                }
            }
            if screen.is_small() {
                // Elsewhere, this is always there.
                let edge = Margin::symmetric(places.margin as i8, 18);
                Frame::NONE.inner_margin(edge).show(ui, about::notice);
            }
            picked
        };
        let Shown { inner, ahead, .. } = glide::show_on_mat(ui, shelf);
        if std::mem::replace(&mut self.decade, decade) != decade {
            // The header has already been painted.
            ui.ctx().request_repaint();
        }
        self.load_skins(area, &packs, ahead);
        if let Some((product, pose)) = inner {
            self.pick(product, pose, time);
        }
    }

    /// The page with all saved cards. Returns what comes next.
    fn all_saved(&mut self, ui: &mut Ui, screen: Screen, cards: Vec<Saved>, time: f64) -> Stage {
        let (above, bar) = layout::above_bar(ui.max_rect(), screen);
        let leave = (buttons::Key::main("Open packs"), Action::OtherPacks, 1.0);
        if buttons::row(ui, layout::inside(bar), screen, &[], leave).is_some() {
            return Stage::Shelf;
        }
        let page = Page {
            catalog: &self.catalog,
            cards: &cards,
            images: &self.images,
            prices: &self.prices,
            room: self.room(ui.ctx(), time),
            screen,
        };
        let above = UiBuilder::new().id_salt("collection").max_rect(above);
        let shown = ui.scope_builder(above, |ui| page.show(ui)).inner;
        let near = shown.near.iter().map(|&i| &cards[i]);
        self.images.keep(near.map(|Saved { product, pull, .. }| {
            let card = &self.catalog[*product].cards[pull.card];
            (&card.image, pull)
        }));
        if cards
            .iter()
            .any(|saved| saved.pull.finish != Finish::Nonfoil)
        {
            // A slow shimmer does not need every frame.
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        if let Some((i, place)) = shown.picked {
            self.pick_saved(cards[i], Pose::on(place));
            return std::mem::replace(&mut self.stage, Stage::Shelf);
        }
        Stage::Collection(cards)
    }

    /// Gets the pictures of all packs that are in view or soon could be, and drops those of
    /// packs that are far away. The shelf is still going to move on by itself, as far as `ahead`.
    fn load_skins(&mut self, view: Rect, places: &[Rect], ahead: f32) {
        // What rushes by does not have to be sharp, but what is there in the end does.
        let end = view.translate(vec2(0.0, ahead));
        let within = |view: Rect, screens: f32| {
            let reach = view.expand2(vec2(f32::INFINITY, screens * view.height()));
            let packs = self.catalog.iter().zip(places);
            packs.filter_map(move |(product, place)| {
                let near = reach.intersects(*place);
                let off = (place.center().y - view.center().y).abs();
                near.then_some((off, &*product.wrapper.picture))
            })
        };
        for (_, file) in within(view, 1.0) {
            self.skins.request_small(file);
        }
        let near = within(view, 2.0).chain(within(end, 2.0));
        self.skins.keep(&near.map(|(_, file)| file).collect());
        let mut soon: Vec<_> = within(end, 1.0).collect();
        soon.sort_by(|(one, _), (other, _)| one.total_cmp(other));
        self.skins.request_some(soon.iter().map(|(_, file)| *file));
    }

    /// The packs of each decade stand together.
    fn groups(&self) -> Vec<(u32, Range<usize>)> {
        let decade = |product: &Product| product.year() / 10 * 10;
        let mut end = 0;
        let groups = self.catalog.chunk_by(|a, b| decade(a) == decade(b));
        let range = |group: &[Product]| {
            let start = end;
            end += group.len();
            (decade(&group[0]), start..end)
        };
        groups.map(range).collect()
    }

    /// A pack on the shelf, with the text below. All of that is one large button that goes `across`
    /// its cell, apart from the small "i". Returns where it ends, and where the pack was when it was
    /// picked.
    fn on_shelf(
        &mut self,
        ui: &Ui,
        product: usize,
        pack: Rect,
        across: Rangef,
        places: &ShelfPlaces,
        time: f64,
    ) -> (f32, Option<Pose>) {
        let caption = places.captions.caption(ui, &self.catalog[product]);
        let text = pack.left_bottom() + vec2(0.0, 12.0);
        let down = pack.top()..=text.y + caption.size.y;
        let whole = Rect::from_x_y_ranges(across, down);
        let id = ui.scope_id().with(product);
        let button = scroll_to_focus(ui.interact(whole, id, Sense::click()));
        button.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, summary(&self.catalog[product]))
        });
        let pose = self.shelf_pack(ui, product, pack, &button, time);
        if ui.is_rect_visible(whole) {
            caption.paint(ui.painter(), text);
        }
        let (middle, room) = caption.sign(text, across);
        let sign = buttons::icon_in_list(ui, product, Icon::Info, "Odds", middle, room);
        self.odds_sign(product, (scroll_to_focus(sign.0), sign.1), time);
        let button = button.on_hover_cursor(CursorIcon::PointingHand);
        (whole.bottom(), button.clicked().then_some(pose))
    }

    /// A pack that comes up a little when the player reaches for it. Returns where it is.
    fn shelf_pack(
        &self,
        ui: &Ui,
        product: usize,
        rect: Rect,
        response: &Response,
        time: f64,
    ) -> Pose {
        let animate = |what: &str, on: bool, seconds: f32| {
            ui.ctx()
                .animate_bool_with_time(response.id.with(what), on, seconds)
        };
        // A finger that rests on it does the same as the mouse over it.
        let reached = response.hovered() || buttons::is_held(ui, response);
        let leans = animate("lean", reached, 0.15);
        let raised = animate("raise", reached || response.has_focus(), 0.12);
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let pose = Pose {
            center: rect.center() - vec2(0.0, 7.0 * raised),
            height: rect.height() * (1.0 + 0.018 * raised),
            tilt: leans * mouse.map_or(Vec2::ZERO, |mouse| leaning(rect, mouse)),
            lift: 0.05 * raised,
            ..Pose::on(rect)
        };
        if ui.is_rect_visible(rect.expand(40.0))
            && let Some(wrapper) = self.wrapper(product, pose, false)
        {
            let wrapper = Wrapper {
                lit: raised,
                ..wrapper
            };
            wrapper.paint(ui.painter(), &self.room(ui.ctx(), time), 0.0);
        }
        let moved = pose.center - rect.center();
        focus_ring(ui.painter(), response, rect.translate(moved));
        pose
    }

    /// A pack in hand, or nothing for a moment while its picture is not ready.
    fn wrapper(&self, product: usize, pose: Pose, from_right: bool) -> Option<Wrapper<'_>> {
        Some(Wrapper {
            skin: self.skins.get(&self.catalog[product].wrapper.picture)?,
            pose,
            from_right,
            pulled: 0.0,
            lit: 1.0,
        })
    }

    /// The pack in hand.
    fn sealed(
        &self,
        ui: &mut Ui,
        screen: Screen,
        sealed: &mut Sealed,
        time: f64,
        seconds: f32,
    ) -> Fate {
        let places = SealedPlaces::new(ui.max_rect(), screen);
        let rest = places.pack;
        let arrival = theme::progress(time, sealed.since, 0.4);
        let ready = if sealed.ripping { 0.0 } else { arrival };
        let tear_open = (buttons::Key::main("Tear it open"), Action::TearOpen, ready);
        let quiet = [buttons::OTHER_PACKS];
        let action = buttons::row(ui, places.bar, screen, &quiet, tear_open);
        if action == Some(Action::OtherPacks) {
            return Fate::PutBack;
        }
        let has_touch_screen = ui.input(|input| input.has_touch_screen());
        let reach = if has_touch_screen { places.reach } else { rest };
        let response = ui.interact(reach, ui.scope_id().with("sealed"), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Tear the pack open"));
        let response = response.on_hover_and_drag_cursor(CursorIcon::Grab);
        if let Some((from, to)) = dragged(ui, &response).filter(|_| !sealed.ripping) {
            let way = across(rest.x_range(), from.x, to.x);
            sealed.from_right = way < 0.0;
            let tear = (way.abs() / (rest.width() * 0.85)).min(1.0);
            let speed = (tear - sealed.tear) / seconds.max(1e-3);
            sealed.speed += 0.4 * (speed - sealed.speed);
            sealed.tear = tear;
        }
        let key = presses(ui, Key::Space) + presses(ui, Key::Enter) > 0;
        let key = key || action == Some(Action::TearOpen);
        let finger = response.interact_pointer_pos();
        let is_beside = finger.is_some_and(|finger| !rest.contains(finger));
        let is_tapped = response.clicked() && !is_beside;
        if is_tapped || key || (response.drag_stopped() && sealed.tear > COMMITTED) {
            sealed.ripping = true;
        }
        if sealed.ripping {
            // Foil resists at first, and then gives way all at once.
            sealed.speed = sealed.speed.clamp(0.6, 4.0) + 11.0 * seconds;
            sealed.tear += sealed.speed * seconds;
        } else if !response.dragged() && sealed.tear > 0.0 {
            // Not far enough: the foil settles back.
            sealed.speed = 0.0;
            sealed.tear = (sealed.tear - seconds * 3.0).max(0.0);
        }
        let tear = sealed.tear.min(1.0);

        let held = response.hovered() || response.dragged();
        let mouse = ui.input(|input| input.pointer.latest_pos().filter(|_| held));
        let mut tilt = mouse.map_or(Vec2::ZERO, |mouse| leaning(rest, mouse));
        // It gives way to the pull, and swings back when that ends.
        let pull = theme::smooth(2.5 * tear) * if sealed.from_right { -1.0 } else { 1.0 };
        tilt.x += 0.12 * pull;
        let at_rest = Pose {
            lift: 0.1,
            ..Pose::on(rest)
        };
        let target = Pose {
            center: rest.center() + vec2(0.012 * rest.height() * pull, 0.0),
            angle: 0.02 * pull,
            tilt,
            ..at_rest
        };
        let moving = sealed.body.glide(target, seconds);
        if moving || sealed.ripping || arrival < 1.0 || tear > 0.0 {
            ui.ctx().request_repaint();
        }

        let mut painter = free_painter(ui);
        let pose = sealed.body.pose;
        if let Some(wrapper) = self.wrapper(sealed.product, pose, sealed.from_right) {
            let room = self.room(ui.ctx(), time);
            wrapper.paint(&painter, &room, tear);
            if tear == 0.0 {
                wrapper.paint_guide(&painter, &room, arrival);
            }
        }
        focus_ring(&painter, &response, rest);
        painter.set_opacity(arrival * (1.0 - tear));
        let product = &self.catalog[sealed.product];
        let fallback = match (self.oracle.is_on(), has_touch_screen) {
            (true, _) => "No verified forecast for this pack",
            (_, true) => "Or drag a finger across the top of the pack.",
            (_, false) => "Or drag across the top of the pack, or press Space.",
        };
        let foretold = sealed
            .omen
            .and_then(|omen| oracle::foretell(product, omen, &sealed.pulls));
        // All that is in the corner of the screen on a phone on its side.
        let corner = 2.0 * FINGER + self.badge;
        let words = (places.words, corner);
        paint_words(ui, &painter, product, words, screen, foretold, fallback);
        if tear >= 1.0 {
            return Fate::Torn(at_rest);
        }
        Fate::Held
    }

    fn opened(
        &mut self,
        ui: &mut Ui,
        screen: Screen,
        mut opened: Box<Opened>,
        mat: Option<&Response>,
        time: f64,
        seconds: f32,
    ) -> Stage {
        let area = ui.max_rect();
        let painter = free_painter(ui);
        let product = opened.product;
        let table = Table {
            product: &self.catalog[product],
            places: &self.places[&product],
            images: &self.images,
            prices: &self.prices,
            collection: &self.collection,
            seed: opened.seed,
            room: self.room(ui.ctx(), time),
            screen,
            area,
            time,
            seconds,
            turned: self.tilt.turned(),
            badge: self.badge,
        };
        let ready = theme::progress(time, opened.since + CARDS_OUT_SECONDS, 0.25);
        let action = opened.spread.keys_ui(ui, table, ready);

        let mut noises = Vec::new();
        if !opened.slid_out && time - opened.since > SLIDE_OUT_SECONDS {
            opened.slid_out = true;
            noises.push(Noise::Unwrap);
        }
        let mut wrappers = None;
        let moving = if time - opened.since < UNWRAP_SECONDS {
            let age = (time - opened.since) as f32;
            opened.pack.glide(opened.rest, seconds);
            let pack = opened.pack.pose;
            let cards = on_the_way(age, pack, opened.spread.in_hand(area, screen));
            opened.spread.carry(cards, seconds);
            wrappers = self.wrapper(product, pack, opened.from_right).map(|torn| {
                let mut leaving = torn;
                leaving.pulled = pulled_out(age);
                leaving.pose = around(cards, leaving.pulled, opened.from_right);
                (leaving, torn)
            });
            true
        } else {
            opened.spread.glide(area, screen, seconds, table.turned)
        };
        // The cards come out between the back of the pack and its front. After that all of it is
        // in front, on a phone also of the text below the cards.
        let holding = wrappers.filter(|(leaving, _)| leaving.pulled < wrapper::CARDS_OUT);
        if let Some((leaving, _)) = holding {
            leaving.paint_mouth(&painter, &table.room);
        }
        opened.spread.paint(&painter, table);

        let mut retry = false;
        let mut wish = (action == Some(Action::OtherPacks)).then_some(Wish::OtherPacks);
        if ready > 0.0 && wish.is_none() {
            ui.set_opacity(ready);
            wish = opened.spread.controls(ui, table, mat, action, &mut retry);
        }
        noises.extend(opened.spread.noises(table));
        if let Some((leaving, torn)) = wrappers {
            if holding.is_none() {
                leaving.paint_mouth(&painter, &table.room);
            }
            leaving.paint_open(&painter, &table.room);
            let flown = theme::progress(time, opened.since, 1.05);
            torn.paint_loose_strip(&painter, &table.room, flown);
        }
        if moving || opened.spread.is_fading(time) {
            ui.ctx().request_repaint();
        } else if opened.spread.has_foils() {
            // A slow shimmer does not need every frame.
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }

        for noise in noises {
            self.sound.play(noise);
        }
        if retry {
            self.images.retry_failed();
            self.prices.retry();
        }
        match wish {
            Some(Wish::AnotherPack) => {
                let below = area.center() + vec2(0.0, area.height());
                self.pick(product, Pose::new(below, opened.rest.height), time);
                std::mem::replace(&mut self.stage, Stage::Shelf)
            }
            Some(Wish::OtherPacks) => Stage::Shelf,
            Some(Wish::Collection) => {
                self.open_collection();
                std::mem::replace(&mut self.stage, Stage::Shelf)
            }
            Some(Wish::Save(pull)) => {
                let entry = Entry::new(&self.catalog[product], &pull, opened.seed);
                self.collection.toggle(entry);
                self.sound.play(Noise::Slide);
                Stage::Opened(opened)
            }
            Some(Wish::Odds(pull)) => {
                self.sheet = Some(Sheet::new(Topic::Odds(product, Some(pull)), time));
                Stage::Opened(opened)
            }
            None => Stage::Opened(opened),
        }
    }
}

impl eframe::App for Mishrip {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl Mishrip {
    fn show(&mut self, ui: &mut Ui) {
        let (time, seconds) = ui.input(|input| (input.time, input.stable_dt.min(0.05)));
        self.images.update();
        self.skins.update(seconds);
        self.prepare(ui.ctx());
        self.prices.update(time);
        self.move_lamp(ui, seconds);
        if wants_back(ui) {
            self.go_back(time);
        }
        if !self.room(ui.ctx(), time).paint_mat(ui.painter()) {
            theme::paint_mat(ui.painter(), ui.max_rect());
        }

        let screen = Screen::of(ui.max_rect().size());
        if !screen.is_small() {
            let edge = Margin::symmetric(side_margin(ui.max_rect()) as i8, 10);
            Panel::bottom("footer")
                .frame(Frame::NONE.inner_margin(edge))
                .show_separator_line(false)
                .show(ui, about::notice);
        }
        let whole = ui.available_rect_before_wrap();
        let below = whole.with_min_y(whole.top() + screen.header());
        // Register the mat first. The card, row, buttons and sheets keep their own
        // gestures, and a tap on the mat never asks for the next card.
        let mat = match &self.stage {
            Stage::Opened(opened) if !self.has_sheet() => opened.spread.turn_area(ui, whole),
            _ => None,
        };
        self.header(ui, whole, screen, time);
        let area = match (screen, &self.stage) {
            (Screen::Upright, Stage::Shelf) => {
                let (area, bar) = layout::above_bar(below, screen);
                let bar = layout::inside(bar);
                self.decades(
                    ui,
                    Rect::from_center_size(bar.center(), vec2(bar.width(), 50.0)),
                );
                area
            }
            (Screen::Low, Stage::Sealed(_) | Stage::Opened(_)) => whole,
            _ => below,
        };
        let area = UiBuilder::new().id_salt("stage").max_rect(area);
        ui.scope_builder(area, |ui| {
            self.stage(ui, screen, mat.as_ref(), time, seconds)
        });
        let is_held = match &self.stage {
            Stage::Opened(opened) => opened.spread.is_held(),
            _ => false,
        };
        let (with_finger, lifts) =
            ui.input(|input| (input.any_touches(), input.pointer.any_released()));
        if lifts {
            self.tilt.ask();
        }
        self.tilt.update(is_held && with_finger, seconds);
        self.show_sheet(ui.ctx(), screen, time);
    }

    /// The shelf, or the pack that the player has picked.
    fn stage(
        &mut self,
        ui: &mut Ui,
        screen: Screen,
        mat: Option<&Response>,
        time: f64,
        seconds: f32,
    ) {
        self.swiped = None;
        match std::mem::replace(&mut self.stage, Stage::Shelf) {
            Stage::Shelf => self.shelf(ui, screen, time),
            Stage::Collection(cards) => {
                self.stage = self.all_saved(ui, screen, cards, time);
            }
            Stage::Sealed(mut sealed) => {
                self.swiped = Some(SealedPlaces::new(ui.max_rect(), screen).reach);
                let fate = self.sealed(ui, screen, &mut sealed, time, seconds);
                self.sound
                    .tear(sealed.tear.min(1.0), sealed.speed, sealed.from_right);
                self.stage = match fate {
                    Fate::Held => Stage::Sealed(sealed),
                    Fate::PutBack => Stage::Shelf,
                    Fate::Torn(rest) => {
                        self.sound.play(Noise::TornOff);
                        Stage::Opened(Box::new(Opened {
                            product: sealed.product,
                            seed: sealed.omen.map(|omen| omen.seed),
                            spread: Spread::new(
                                &self.catalog[sealed.product],
                                &self.places[&sealed.product],
                                sealed.pulls,
                                sealed.omen.map(|omen| omen.place),
                                in_pack(sealed.body.pose),
                                time + CARDS_OUT_SECONDS,
                            ),
                            pack: sealed.body,
                            rest,
                            from_right: sealed.from_right,
                            since: time,
                            slid_out: false,
                        }))
                    }
                };
            }
            Stage::Opened(opened) => {
                self.swiped = opened.spread.swiped(ui.max_rect(), screen);
                self.stage = self.opened(ui, screen, opened, mat, time, seconds);
            }
        }
    }

    /// Turns oracle mode on or off.
    fn ask_oracle(&mut self, on: bool, time: f64) {
        self.oracle.turn(on);
        if let Stage::Sealed(sealed) = &self.stage {
            // What is in this pack was decided in the other way.
            let (product, pose) = (sealed.product, sealed.body.pose);
            self.pick(product, pose, time);
        }
    }

    /// What lies on top of everything else, if anything does.
    fn show_sheet(&mut self, ctx: &Context, screen: Screen, time: f64) {
        let Some(mut sheet) = self.sheet.take() else {
            return;
        };
        let is_there = match sheet.topic {
            Topic::Odds(product, pull) => {
                let question = Question {
                    product: &self.catalog[product],
                    places: known(&mut self.places, &self.catalog, product),
                    pull,
                };
                let odds = |ui: &mut Ui| odds::contents(ui, &question);
                sheet.show(ctx, screen, "Odds", time, odds)
            }
            Topic::About => {
                let with_fingers = ctx.input(|input| input.has_touch_screen());
                let switches = Switches {
                    oracle: self.oracle.is_on(),
                    tilt: self.tilt.choice(),
                    tilt_is_missing: self.tilt.is_missing(),
                };
                let mut pressed = None;
                let about = |ui: &mut Ui| pressed = about::contents(ui, with_fingers, switches);
                let is_there = sheet.show(ctx, screen, "About mishrip", time, about);
                match pressed {
                    Some(Switch::Oracle) => self.ask_oracle(!switches.oracle, time),
                    Some(Switch::Tilt) => self.tilt.choose(switches.tilt == Some(false)),
                    None => {}
                }
                is_there
            }
        };
        if is_there {
            self.sheet = Some(sheet);
        }
    }
}

/// Where a closed pack goes, and all that belongs to it.
struct SealedPlaces {
    pack: Rect,
    /// Where a finger can tear it. It often comes from next to the pack.
    reach: Rect,
    /// Below the pack, or next to it on a phone on its side.
    words: Rect,
    bar: Rect,
}

impl SealedPlaces {
    fn new(whole: Rect, screen: Screen) -> Self {
        let area = layout::inside(whole);
        let (hand, column) = layout::beside_hand(area);
        let (above, bar) = match screen {
            Screen::Low => layout::above_bar(column, screen),
            _ => layout::above_bar(area, screen),
        };
        // On a phone both the forecast and the wrapper credit can take two lines.
        // Reserve them even while the words are fading, so the pack stays still.
        let (words, least) = match screen {
            // A split-screen window can be very short. Leave at least a finger's width to tap.
            Screen::Upright => (90.0, FINGER / wrapper::ASPECT),
            _ => (58.0, 160.0),
        };
        let room = match screen {
            Screen::Low => hand,
            _ => above.with_max_y(above.bottom() - words),
        };
        let height = (0.86 * room.width() / wrapper::ASPECT)
            .min(room.height())
            .clamp(least, 900.0);
        let pack = Rect::from_center_size(room.center(), height * vec2(wrapper::ASPECT, 1.0));
        let words = match screen {
            Screen::Low => above,
            _ => above.with_min_y(pack.bottom() + 14.0),
        };
        let beside = match screen {
            Screen::Upright => whole.x_range(),
            Screen::Low => Rangef::new(whole.left(), 0.5 * (hand.right() + column.left())),
            Screen::Wide => pack.x_range().expand(FINGER),
        };
        Self {
            pack,
            reach: Rect::from_x_y_ranges(beside, pack.y_range()),
            words,
            bar,
        }
    }
}

/// How far a finger has gone across a `pack`, to the right or, below 0, to the left. When it comes
/// from next to the pack, it first has to get there.
fn across(pack: Rangef, from: f32, to: f32) -> f32 {
    let way = to - pack.clamp(from);
    if from < pack.min {
        way.max(0.0)
    } else if from > pack.max {
        way.min(0.0)
    } else {
        way
    }
}

/// Break a long forecast where the finish begins. Names can have commas of their own.
fn hint_below_pack(
    ui: &Ui,
    mut hint: String,
    colour: Color32,
    width: f32,
    split_forecast: bool,
) -> Arc<Galley> {
    let mut font = buttons::fitting(ui, &hint, theme::body(14.0), width);
    if split_forecast
        && font.size < 14.0
        && let Some((name, finish)) = hint.rsplit_once(", ")
    {
        hint = format!("{name}\n{finish}");
        font = buttons::fitting(ui, &hint, theme::body(14.0), width);
    }
    ui.painter()
        .layout_job(centered(&hint, font, colour, width))
}

/// What there is to say about a closed pack.
fn paint_words(
    ui: &Ui,
    painter: &Painter,
    product: &Product,
    (place, corner): (Rect, f32),
    screen: Screen,
    forecast: Option<String>,
    fallback: &str,
) {
    let split_forecast = screen == Screen::Upright && forecast.is_some();
    let (hint, colour) = match forecast {
        Some(hint) => (hint, theme::ORACLE_INK),
        None => (fallback.to_owned(), theme::INK_DIM),
    };
    let label = ui.interact(place, ui.scope_id().with("pack hint"), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &hint));
    let credit = &*product.wrapper.credit;
    let dim = theme::INK_DIM;
    if screen != Screen::Low {
        let hint = hint_below_pack(ui, hint, colour, place.width(), split_forecast);
        let credit = painter.layout_job(centered(credit, theme::body(12.0), dim, place.width()));
        let top = place.center_top();
        let below = top + vec2(0.0, hint.size().y + 5.0);
        painter.galley(top, hint, colour);
        painter.galley(below, credit, dim);
        return;
    }
    // Next to the pack: what it is at the top, and what to do with it above the keys.
    let beside_corner = place.width() - corner;
    let name = buttons::fitting(ui, &product.set, theme::serif(24.0), beside_corner);
    let name = painter.layout_no_wrap(product.set.clone(), name, theme::INK);
    let facts = format!("{}, {}", product.kind, sold(product, false));
    let facts = painter.layout(facts, theme::body(15.0), dim, beside_corner);
    let below = place.left_top() + vec2(0.0, name.size().y + 2.0);
    painter.galley(place.left_top(), name, theme::INK);
    painter.galley(below, facts, dim);
    let credit = painter.layout(credit.to_owned(), theme::body(12.0), dim, place.width());
    let hint = painter.layout(hint, theme::body(14.0), colour, place.width());
    let credit_at = place.left_bottom() - vec2(0.0, credit.size().y + 6.0);
    painter.galley(credit_at - vec2(0.0, hint.size().y + 4.0), hint, colour);
    painter.galley(credit_at, credit, dim);
}

/// The finishes that some cards have, and that the shaders are needed for.
fn films(requested: impl Iterator<Item = Film>) -> Vec<Film> {
    let mut films: Vec<_> = requested.chain([Film::PLAIN]).collect();
    films.sort();
    films.dedup();
    films
}

/// Where the good cards of a pack lie, which has to be worked out only once.
fn known<'a>(
    places: &'a mut HashMap<usize, Places>,
    catalog: &[Product],
    product: usize,
) -> &'a Places {
    let places = places.entry(product);
    places.or_insert_with(|| catalog[product].places())
}

/// egui does not scroll to what the Tab key reaches.
fn scroll_to_focus(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// How the cards sit inside a pack.
fn in_pack(pack: Pose) -> Pose {
    let down = Vec2::angled(pack.angle + FRAC_PI_2);
    Pose {
        center: pack.center + wrapper::CARDS_DOWN * pack.height * down,
        height: wrapper::CARDS * pack.height,
        ..pack
    }
}

/// The pack around cards that have been `pulled` out of it that far, in heights of the pack.
/// Once they have left it, it tumbles away.
fn around(cards: Pose, pulled: f32, from_right: bool) -> Pose {
    let height = cards.height / wrapper::CARDS;
    let down = Vec2::angled(cards.angle + FRAC_PI_2);
    let loose = (pulled - wrapper::CARDS_OUT).max(0.0) * if from_right { -1.0 } else { 1.0 };
    Pose {
        center: cards.center
            + height * ((pulled - wrapper::CARDS_DOWN) * down + vec2(0.3 * loose, 0.0)),
        height,
        angle: cards.angle - 0.6 * loose,
        ..cards
    }
}

/// How far the cards are out of a pack that was torn `age` seconds ago, in heights of the pack:
/// first they peek out, then the pack is pulled off them.
fn pulled_out(age: f32) -> f32 {
    let pull = ((age - 0.44) / 0.70).clamp(0.0, 1.0);
    peek(age) + 1.15 * pull * pull
}

fn peek(age: f32) -> f32 {
    0.19 * theme::smooth((age - 0.08) / 0.38)
}

/// Where the cards are meanwhile, on their way from the `pack` to the player's `hand`.
fn on_the_way(age: f32, pack: Pose, hand: Pose) -> Pose {
    let start = in_pack(pack);
    let up = vec2(0.0, 0.6 * peek(age) * pack.height);
    let way = theme::smooth((age - 0.42) / 0.66);
    Pose {
        center: (start.center - up).lerp(hand.center, way),
        height: lerp(start.height..=hand.height, way),
        angle: lerp(start.angle..=hand.angle, way),
        tilt: lerp(start.tilt..=hand.tilt, way),
        lift: lerp(start.lift..=hand.lift, way),
    }
}

/// Paints over the header and footer too, and up to the edges of the screen, for things that fly
/// around.
fn free_painter(ui: &Ui) -> Painter {
    let mut painter = ui.painter().clone();
    painter.set_clip_rect(ui.ctx().viewport_rect());
    painter
}

/// The name of the game over a torn line, which leads home. Returns where it is, and whether it was
/// pressed.
fn logo(ui: &Ui, line: Rect) -> (Rect, bool) {
    let painter = ui.painter();
    let name = painter.layout_no_wrap("mishrip".to_owned(), theme::serif(25.0), theme::INK);
    let corner = pos2(line.left(), line.center().y - 0.5 * name.size().y - 2.0);
    let mark = Rect::from_min_size(corner, name.size());
    painter.galley(corner, name, theme::INK);
    // A finger may also press next to it.
    let place = Rect::from_center_size(mark.center(), vec2(mark.width() + 16.0, FINGER));
    let id = ui.scope_id().with("logo");
    let button = ui.interact(place, id, Sense::click_and_drag());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, "mishrip, all packs"));
    // It tears a bit further under the mouse.
    let is_active = button.hovered() || button.has_focus();
    let torn = ui.ctx().animate_bool_with_time(id, is_active, 0.15);
    let points = (0..=14)
        .map(|i| {
            let along = i as f32 / 14.0;
            let ragged = theme::jitter(i + 3) * (1.8 + 1.2 * torn);
            let y = mark.bottom() + 1.0 + ragged + 3.0 * torn * along * along;
            pos2(mark.left() + mark.width() * along, y)
        })
        .collect();
    let line = Stroke::new(1.5 + 0.7 * torn, theme::BLADE);
    painter.add(Shape::line(points, line));
    let is_pressed = buttons::is_pressed(ui, &button);
    button.on_hover_cursor(CursorIcon::PointingHand);
    (mark, is_pressed)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use eframe::egui::{
        Color32, ColorImage, Event, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand,
        PointerButton, SafeAreaInsets, Shape, TouchDeviceId, TouchId, TouchPhase, Vec2,
        accesskit::Role,
    };
    use eframe::epaint::MarginF32;
    use egui_kittest::{
        Harness,
        kittest::{By, NodeT as _, Queryable as _},
    };

    use super::*;
    use crate::images::{Done, Scan};
    use crate::keep;
    use crate::spread::number_on_card;
    use crate::tilt::{Attitude, Permission};

    type Game = Harness<'static, Option<Mishrip>>;

    const SEED: u64 = 4;

    fn grey(_: Scan, done: Done) {
        done(Box::new(|| Ok(ColorImage::filled([2, 3], Color32::GRAY))));
    }

    /// A shop in which every card has the same price.
    const SHOP: prices::Source = prices::Source {
        ask: |cards, done| done(Ok(prices::price_list(&cards).into_bytes())),
        read: || None,
        write: |_| {},
    };

    fn game(size: Vec2, pictures: images::Loader) -> Game {
        let mut game = Harness::builder()
            .with_size(size)
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                move |ui, app: &mut Option<Mishrip>| match app {
                    Some(app) => app.show(ui),
                    // Its fonts can be used from the next frame on.
                    None => {
                        let outside = Outside {
                            pictures,
                            prices: SHOP,
                            sound: Sound::silent(),
                            sensor: None,
                        };
                        *app = Some(Mishrip::with(outside, ui.ctx(), None, Some(SEED)));
                    }
                },
                None,
            );
        wait(&mut game, 0.1);
        game
    }

    fn wait(game: &mut Game, seconds: f32) {
        game.run_steps((seconds * 60.0).ceil() as usize);
    }

    fn press(game: &mut Game, key: Key) {
        game.key_press(key);
        wait(game, 0.6);
    }

    fn click(game: &mut Game, label: &str) {
        // Small windows scroll.
        game.get_all_by_label(label).next().unwrap().scroll_to_me();
        wait(game, 0.4);
        game.get_all_by_label(label).next().unwrap().click();
        wait(game, 0.6);
    }

    /// Drags across the top of the closed pack and lets go.
    fn tear(game: &mut Game, share: f32) {
        let pack = game.get_by_label("Tear the pack open").rect();
        let start = pack.left_top() + vec2(4.0, pack.height() * 0.1);
        game.drag_at(start);
        for step in 1..=10 {
            game.hover_at(start + vec2(pack.width() * share * step as f32 / 10.0, 0.0));
            game.step();
        }
        game.drop_at(start + vec2(pack.width() * share, 0.0));
        wait(game, 1.5);
    }

    fn is_sealed(game: &Game) -> bool {
        let app = game.state().as_ref().unwrap();
        matches!(&app.stage, Stage::Sealed(pack) if pack.tear == 0.0)
    }

    /// How many cards have been revealed and which one is held up, once a pack is open.
    fn progress(game: &Game) -> Option<(usize, Option<usize>)> {
        match &game.state().as_ref()?.stage {
            Stage::Opened(opened) => Some(opened.spread.progress()),
            _ => None,
        }
    }

    /// Picks the first pack.
    fn pick_first(game: &mut Game) {
        click(game, &labels().next().unwrap());
    }

    /// Whether the shelf is there, and where its first pack is.
    fn shelf(game: &Game) -> Option<f32> {
        let first = labels().next().unwrap();
        Some(game.query_by_label(&first)?.rect().top())
    }

    #[test]
    fn the_logo_leads_home() {
        for size in SIZES {
            let mut game = game(size, grey);
            let start = shelf(&game).unwrap();
            let last = labels().next_back().unwrap();
            game.get_by_label(&last).scroll_to_me();
            wait(&mut game, 1.0);
            click(&mut game, &last);
            assert!(is_sealed(&game), "at {size}");
            if size == SIZES[1] {
                // The pack takes up all of the height there.
                click(&mut game, "Other packs");
            }
            click(&mut game, "mishrip, all packs");
            wait(&mut game, 1.0);
            assert_eq!(shelf(&game), Some(start), "at {size}");
        }
    }

    #[test]
    fn the_way_back_leads_to_where_the_shelf_was() {
        for size in SIZES {
            let mut game = game(size, grey);
            for (click_at, open) in [("Open another", true), ("Tear the pack open", false)] {
                let label = labels().nth(20).unwrap();
                game.get_by_label(&label).scroll_to_me();
                wait(&mut game, 1.0);
                let before = shelf(&game);
                game.get_by_label(&label).click();
                wait(&mut game, 0.6);
                if open {
                    tear(&mut game, 1.0);
                    press(&mut game, Key::Escape);
                    wait(&mut game, 1.5);
                }
                assert!(game.query_by_label(click_at).is_some(), "at {size}");
                click(&mut game, "Other packs");
                wait(&mut game, 0.5);
                assert_eq!(shelf(&game), before, "at {size}");
            }
        }
    }

    #[test]
    fn going_back_goes_one_step_at_a_time() {
        let is_on_shelf = |game: &Game| game.state().as_ref().unwrap().is_on_shelf();
        for key in [Key::Escape, Key::BrowserBack] {
            keep::set("collection", "");
            let mut game = game(SIZES[0], grey);
            assert!(is_on_shelf(&game));
            click(&mut game, "Odds");
            assert!(!is_on_shelf(&game), "the odds are open");
            press(&mut game, key);
            assert!(is_on_shelf(&game));

            pick_first(&mut game);
            press(&mut game, key);
            assert!(is_on_shelf(&game), "a closed pack has been put back");

            pick_first(&mut game);
            tear(&mut game, 1.0);
            click(&mut game, "Odds of this card");
            press(&mut game, key);
            assert_eq!(progress(&game), Some((1, Some(0))), "only the odds close");
            press(&mut game, key);
            assert_eq!(progress(&game), Some((15, None)), "all cards are out");
            press(&mut game, key);
            assert!(is_on_shelf(&game));

            pick_first(&mut game);
            tear(&mut game, 1.0);
            click(&mut game, SAVE);
            click(&mut game, "mishrip, all packs");
            click(&mut game, "Your collection");
            game.get_by_label_contains("non-foil, $").click();
            wait(&mut game, 0.6);
            assert_eq!(
                progress(&game),
                Some((1, Some(0))),
                "a saved card is held up"
            );
            press(&mut game, key);
            assert_eq!(saved(&game).map(|cards| cards.len()), Some(1));
            assert!(!is_on_shelf(&game));
            press(&mut game, key);
            assert!(is_on_shelf(&game));
        }
    }

    const SAVE: &str = "Save the card to the collection";
    const TAKE_OUT: &str = "Take the card out of the collection";

    /// The names of the cards on the page with the collection, if that is what is shown.
    fn saved(game: &Game) -> Option<Vec<&str>> {
        let app = game.state().as_ref()?;
        let name = |saved: &Saved| &*app.catalog[saved.product].cards[saved.pull.card].name;
        match &app.stage {
            Stage::Collection(cards) => Some(cards.iter().map(name).collect()),
            _ => None,
        }
    }

    #[test]
    fn only_what_the_player_saves_is_in_the_collection() {
        for size in SIZES {
            keep::set("collection", "");
            let mut game = game(size, grey);
            click(&mut game, "Your collection");
            assert_eq!(saved(&game), Some(vec![]), "at {size}");
            click(&mut game, "Open packs");
            pick_first(&mut game);
            let (cards, pack) = (&catalog()[0].cards, pulls(&game).to_vec());
            let name = |i: usize| &*cards[pack[i].card].name;
            tear(&mut game, 1.0);
            click(&mut game, SAVE);
            nothing_is_covered(&game, size);
            press(&mut game, Key::ArrowRight);
            press(&mut game, Key::ArrowRight);
            assert!(
                game.query_by_label(TAKE_OUT).is_none(),
                "it is another card"
            );
            click(&mut game, SAVE);
            press(&mut game, Key::ArrowLeft);
            click(&mut game, SAVE);
            click(&mut game, TAKE_OUT);
            assert_eq!(progress(&game), Some((3, Some(1))), "at {size}");
            press(&mut game, Key::Escape);
            wait(&mut game, 1.0);
            click(&mut game, "Other packs");

            // The latest one comes first.
            click(&mut game, "Your collection");
            assert_eq!(saved(&game), Some(vec![name(2), name(0)]), "at {size}");
            nothing_is_covered(&game, size);
            let label = |i: usize| format!("{}, ", name(i));
            let card = |game: &Game, i: usize| game.get_by_label_contains(&label(i)).rect();
            game.get_by_label_contains(&label(0)).click();
            wait(&mut game, 1.0);
            assert_eq!(progress(&game), Some((1, Some(0))), "at {size}");
            nothing_is_covered(&game, size);
            for absent in ["Next card", "All cards", "Open another", "Card 1 of 1"] {
                assert!(game.query_by_label(absent).is_none(), "{absent} at {size}");
            }
            assert!(card(&game, 0).height() > 0.45 * size.y, "it is held up");
            click(&mut game, TAKE_OUT);
            click(&mut game, "Back to collection");
            assert_eq!(saved(&game), Some(vec![name(2)]), "at {size}");
            click(&mut game, "Back to the packs");
            assert!(game.state().as_ref().unwrap().is_on_shelf());
        }
    }

    /// What is in the pack that is still closed.
    fn pulls(game: &Game) -> &[Pull] {
        match &game.state().as_ref().unwrap().stage {
            Stage::Sealed(sealed) => &sealed.pulls,
            _ => panic!("there is no closed pack"),
        }
    }

    #[test]
    fn a_seed_always_opens_the_same_pack() {
        let mut game = game(SIZES[0], grey);
        pick_first(&mut game);
        assert_eq!(pulls(&game), catalog()[0].open_with(SEED));
    }

    #[test]
    fn oracle_mode_can_be_seen_for_as_long_as_it_is_on() {
        const SIGN: &str = "Oracle mode is on";
        let product = &catalog()[0];
        let foretold = |i: usize| product.open_with(product.omens[i].seed);
        for size in SIZES {
            let mut game = game(size, grey);
            assert!(game.query_by_label(SIGN).is_none());
            click(&mut game, "About mishrip");
            click(&mut game, "Oracle mode");
            press(&mut game, Key::Escape);
            assert!(game.query_by_label(SIGN).is_some(), "at {size}");

            pick_first(&mut game);
            assert_eq!(pulls(&game), foretold(0), "at {size}");
            tear(&mut game, 1.0);
            let sign = game.get_by_label(SIGN).rect();
            for other in game.get_all_by_role(Role::Button) {
                let is_other = other.accesskit_node().label().as_deref() != Some(SIGN);
                let clear = other.rect().intersect(sign).area() < 1.0;
                assert!(clear || !is_other, "at {size}: {other:?}");
            }
            click(&mut game, "All cards");
            click(&mut game, "Open another");
            assert_eq!(pulls(&game), foretold(1), "at {size}");

            // The sign leads to where it is turned off. Nobody knows what is in the pack then.
            click(&mut game, SIGN);
            click(&mut game, "Oracle mode");
            press(&mut game, Key::Escape);
            assert!(game.query_by_label(SIGN).is_none(), "at {size}");
            assert_ne!(pulls(&game), foretold(1), "at {size}");
            assert_ne!(pulls(&game), foretold(2), "at {size}");
        }
    }

    #[test]
    fn a_long_forecast_and_credit_fit_together_on_a_phone() {
        let ctx = Context::default();
        theme::install(&ctx);
        let product = catalog().into_iter().find(|p| p.id == "mmq").unwrap();
        let area = Rect::from_min_size(Pos2::ZERO, vec2(320.0, 320.0 - Screen::Upright.header()));
        let places = SealedPlaces::new(area, Screen::Upright);
        let forecast = "Foretold #4 · Squee, Goblin Nabob, traditional foil";
        let mut output = ctx.run_ui(Default::default(), |ui| {
            paint_words(
                ui,
                ui.painter(),
                &product,
                (places.words, 0.0),
                Screen::Upright,
                Some(forecast.to_owned()),
                "",
            );
        });
        output.textures_delta.clear();
        let mut text = output.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) => Some(text),
            _ => None,
        });
        let hint = text.next().unwrap();
        let credit = text.next().unwrap();
        assert_eq!(
            hint.galley.text(),
            "Foretold #4 · Squee, Goblin Nabob\ntraditional foil"
        );
        assert_eq!(hint.galley.job.sections[0].format.font_id.size, 14.0);
        assert_eq!(credit.galley.rows.len(), 2);
        assert!(hint.pos.y + hint.galley.size().y < credit.pos.y);
        assert!(credit.pos.y + credit.galley.size().y <= places.bar.top());
    }

    #[test]
    fn oracle_marks_the_signed_art_card_and_the_hand_signed_foil_separately() {
        let mut game = game(SIZES[0], grey);
        let app = game.state_mut().as_mut().unwrap();
        let index = app
            .catalog
            .iter()
            .position(|p| p.id == "trk-collector")
            .unwrap();
        app.oracle.turn(true);
        app.pick(index, Pose::new(Pos2::ZERO, 100.0), 0.0);
        wait(&mut game, 0.6);
        for (position, name, kind, finish) in [
            (
                16,
                "Consider the Prime Directive",
                "gold-stamped art card",
                Finish::GoldStamped,
            ),
            (
                15,
                "Mr. Spock, Science Officer",
                "hand-signed foil",
                Finish::Signed,
            ),
        ] {
            let forecast = format!("Foretold #{position} · {name}, {kind}");
            game.get_by_label(&forecast);
            assert_eq!(pulls(&game)[position - 1].finish, finish);
            tear(&mut game, 1.0);
            click(&mut game, "All cards");
            wait(&mut game, 1.0); // Let the last card land before querying the grid.
            let marked = game.get_by_label_contains("foretold by the oracle");
            let label = marked.accesskit_node().label().unwrap();
            assert!(label.starts_with(name), "{label}");
            assert_eq!(label.contains("Art card"), finish == Finish::GoldStamped);
            click(&mut game, "Open another");
        }
    }

    #[test]
    fn a_sheet_keeps_keys_from_the_game_below() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        pick_first(&mut game);
        tear(&mut game, 1.0);
        click(&mut game, "Odds of this card");
        assert!(game.query_by_label("Close").is_some());
        press(&mut game, Key::Space);
        assert_eq!(progress(&game), Some((1, Some(0))));
    }

    #[test]
    fn a_pack_is_worth_the_sum_of_its_cards() {
        for size in SIZES {
            let mut game = game(size, grey);
            pick_first(&mut game);
            tear(&mut game, 1.0);
            press(&mut game, Key::Escape);
            wait(&mut game, 1.5);
            let line = game.get_by_label_contains("Worth").accesskit_node();
            let line = line.value().or(line.label()).unwrap();
            assert!(line.starts_with("Worth $22.50"), "{line} at {size}");
            assert!(
                line.contains(". It cost $2.45 in 1993."),
                "{line} at {size}"
            );
        }
    }

    #[test]
    fn all_odds_fit_in_the_window_that_the_game_opens_with() {
        let mut game = game(vec2(1280.0, 820.0), grey);
        for (product, label) in labels().enumerate() {
            let anywhere = Pose::new(Pos2::ZERO, 100.0);
            let app = game.state_mut().as_mut().unwrap();
            app.pick(product, anywhere, 0.0);
            wait(&mut game, 0.1);
            game.get_by_label("Odds").hover();
            wait(&mut game, 0.3);
            let hint = game.query_by_label("What is in every pack");
            assert!(hint.is_some(), "the odds of {label} do not fit");
            game.hover_at(pos2(20.0, 500.0));
            wait(&mut game, 0.1);
        }
    }

    #[test]
    fn a_keyboard_is_enough() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        game.get_by_label(&labels().next().unwrap()).focus();
        press(&mut game, Key::Enter);
        assert!(is_sealed(&game));
        press(&mut game, Key::Space);
        wait(&mut game, 1.0);
        for card in 0..15 {
            assert_eq!(progress(&game), Some((card + 1, Some(card))));
            press(&mut game, Key::Space);
        }
        assert_eq!(
            progress(&game),
            Some((15, None)),
            "all cards are spread out"
        );
        wait(&mut game, 0.5);
        press(&mut game, Key::Space);
        assert!(is_sealed(&game), "there is a new pack");
    }

    #[test]
    fn hurried_presses_count_but_do_not_skip_the_finished_pack() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        pick_first(&mut game);
        tear(&mut game, 1.0);
        // All in one frame, as when the last one took long.
        for pressed in [true, false, true, false, true, false] {
            game.input_mut().events.push(Event::Key {
                key: Key::ArrowRight,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        game.step();
        assert_eq!(progress(&game), Some((4, Some(3))));
        for _ in 0..16 {
            game.key_press(Key::Space);
            game.step();
        }
        assert_eq!(progress(&game), Some((15, None)));
    }

    #[test]
    fn a_pack_only_opens_when_torn_far_enough() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        pick_first(&mut game);
        tear(&mut game, 0.25);
        assert!(is_sealed(&game));
        tear(&mut game, 0.6);
        assert_eq!(progress(&game), Some((1, Some(0))));
    }

    /// With slow frames, most of the way is covered in the last one.
    fn swipe(game: &mut Game, rect: Rect, share: f32) {
        let start = rect.left_center() + vec2(8.0, 0.0);
        game.drag_at(start);
        game.hover_at(start + vec2(rect.width() * 0.1, 0.0));
        game.drop_at(start + vec2(rect.width() * share, 0.0));
        wait(game, 1.5);
    }

    #[test]
    fn a_quick_swipe_counts_up_to_where_it_ends() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        pick_first(&mut game);
        let pack = game.get_by_label("Tear the pack open").rect();
        swipe(&mut game, pack, 0.8);
        assert_eq!(progress(&game), Some((1, Some(0))));
    }

    #[test]
    fn a_card_can_be_turned_over_and_goes_on_face_up() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        let shows_back = |game: &Game| match &game.state().as_ref().unwrap().stage {
            Stage::Opened(opened) => opened.spread.shows_back(),
            _ => panic!("still sealed"),
        };
        pick_first(&mut game);
        tear(&mut game, 1.0);
        assert!(!shows_back(&game));
        let card = By::new().role(Role::Button).label_contains("non-foil");
        let card = game.get(card).rect();

        // Turned a little it swings back, but a flick turns it over.
        game.drag_at(card.center());
        for step in 1..=20 {
            game.hover_at(card.center() + vec2(4.0 * step as f32, 0.0));
            game.step();
        }
        game.drop_at(card.center() + vec2(80.0, 0.0));
        wait(&mut game, 1.0);
        assert!(!shows_back(&game));
        swipe(&mut game, card, 0.3);
        assert!(shows_back(&game));
        assert_eq!(progress(&game), Some((1, Some(0))));
        game.key_press(Key::F);
        wait(&mut game, 1.0);
        assert!(!shows_back(&game));

        game.key_press(Key::F);
        wait(&mut game, 1.0);
        game.key_press(Key::Space);
        wait(&mut game, 1.0);
        assert_eq!(progress(&game), Some((2, Some(1))));
        assert!(!shows_back(&game));
        game.key_press(Key::ArrowLeft);
        wait(&mut game, 1.0);
        assert!(!shows_back(&game), "it was put down on its face");
    }

    #[test]
    fn a_pack_is_spread_out_from_the_top() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        let stacked = |game: &Game| match &game.state().as_ref().unwrap().stage {
            Stage::Opened(opened) => opened.spread.stacked(),
            _ => panic!("still sealed"),
        };
        pick_first(&mut game);
        tear(&mut game, 1.0);
        for _ in 0..2 {
            press(&mut game, Key::Space);
        }
        // It is going to be over one of the cards that are still in the pile.
        game.hover_at(pos2(480.0, 480.0));
        game.key_press(Key::Escape);
        for _ in 0..36 {
            game.step();
            let mut pile = stacked(&game);
            pile.retain(|&card| card > 2);
            assert!(pile.is_sorted_by(|below, above| below > above), "{pile:?}");
        }
        wait(&mut game, 1.0);
        let raised = stacked(&game).pop().unwrap();
        assert!((3..14).contains(&raised), "the mouse is over {raised}");
    }

    #[test]
    fn missing_pictures_can_be_loaded_again() {
        static ONLINE: AtomicBool = AtomicBool::new(false);
        let mut game = game(vec2(1000.0, 760.0), |image, done| {
            if ONLINE.load(Ordering::Relaxed) {
                grey(image, done);
            } else {
                done(Box::new(|| Err("offline".to_owned())));
            }
        });
        pick_first(&mut game);
        tear(&mut game, 1.0);
        ONLINE.store(true, Ordering::Relaxed);
        click(&mut game, "Try again");
        assert!(game.query_by_label("Try again").is_none());
    }

    #[test]
    fn a_failed_download_leaves_all_buttons_free() {
        for size in SIZES {
            let mut game = game(size, |_, done| done(Box::new(|| Err("offline".to_owned()))));
            pick_first(&mut game);
            tear(&mut game, 1.0);
            // By now, half of the row has cards that can be pressed as well.
            for _ in 0..8 {
                click(&mut game, "Next card");
            }
            game.get_by_label("Try again");
            nothing_is_covered(&game, size);
        }
    }

    /// The size of a phone, of a phone on its side, and of a desktop.
    const SIZES: [Vec2; 3] = [vec2(360.0, 640.0), vec2(844.0, 390.0), vec2(1920.0, 1080.0)];

    #[test]
    fn the_shelf_scrolls_to_each_decade() {
        for size in SIZES {
            let mut game = game(size, grey);
            let window = Rect::from_min_size(Pos2::ZERO, size);
            let decades = game.state().as_ref().unwrap().groups();
            assert_eq!(decades[0].0, 1990);
            for (i, (decade, _)) in decades.into_iter().enumerate().rev() {
                let name = format!("{decade}s");
                let button = game.get_by_label(&name);
                assert!(window.contains_rect(button.rect()), "{decade} at {size}");
                button.click();
                wait(&mut game, 1.0);
                let heading = game.get_by_label(&format!("The {decade}s")).rect();
                assert!(window.contains_rect(heading), "{decade} at {size}");
                assert_eq!(decade_shown(&game), i, "{decade} at {size}");
            }
        }
    }

    fn decade_shown(game: &Game) -> usize {
        game.state().as_ref().unwrap().decade
    }

    #[test]
    fn the_decade_changes_as_the_shelf_scrolls() {
        for size in SIZES {
            let mut game = game(size, grey);
            let mut seen = vec![decade_shown(&game)];
            for label in labels() {
                game.get_by_label(&label).scroll_to_me();
                wait(&mut game, 0.6);
                seen.push(decade_shown(&game));
            }
            assert!(seen.is_sorted(), "{seen:?} at {size}");
            seen.dedup();
            assert_eq!(seen, [0, 1, 2, 3], "at {size}");
        }
    }

    fn labels() -> impl DoubleEndedIterator<Item = String> {
        catalog().into_iter().map(|product| summary(&product))
    }

    #[test]
    fn the_fonts_have_every_letter_on_the_cards() {
        let game = game(SIZES[0], grey);
        let fonts = [theme::body(14.0), theme::bold(15.0), theme::serif(20.0)];
        for card in catalog().iter().flat_map(|product| &product.cards) {
            for text in [&card.name, &card.artist, number_on_card(&card.number)] {
                for font in &fonts {
                    let known = game.ctx.fonts_mut(|all| all.has_glyphs(font, text));
                    assert!(known, "{:?} lacks a letter of {text}", font.family);
                }
            }
        }
    }

    #[test]
    fn texts_on_the_shelf_can_be_read_at_every_size() {
        let catalog = catalog();
        let mut on_two_lines = 0;
        let check = |ui: &Ui, on_two_lines: &mut usize| {
            for width in (320..2000).step_by(20) {
                for height in [320.0, 640.0, 1000.0] {
                    let whole = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height));
                    let screen = Screen::of(whole.size());
                    let places = ShelfPlaces::new(ui, whole, screen, &catalog);
                    for product in &catalog {
                        let caption = places.captions.caption(ui, product);
                        let label = format!("{} at {width} x {height}", product.id);
                        let lines = |text: &Galley| text.rows.len();
                        assert!(lines(&caption.name) <= 3, "the name of {label}");
                        // What kind of pack it is can take two of them, like when and how much.
                        assert!(lines(&caption.facts) <= 4, "the facts of {label}");
                        *on_two_lines += usize::from(lines(&caption.name) == 2);
                        let (pack, across) = places.place(0, 0.0);
                        let name = pack.left() + caption.name.size().x;
                        assert!(name <= across.max, "{label}: the name is too wide");
                        let (sign, room) = caption.sign(pack.left_bottom(), across);
                        assert!(sign.x + 0.5 * ICON <= across.max, "{label}: {sign:?}");
                        assert!(room.right() <= across.max + 0.1, "{label}: {room:?}");
                        assert!(room.expand(0.1).contains(sign), "{label}: {room:?}");
                    }
                }
            }
        };
        let game = game(SIZES[0], grey);
        let ctx = game.ctx.clone();
        let mut output = ctx.run_ui(Default::default(), |ui| check(ui, &mut on_two_lines));
        // Nobody is going to paint that.
        output.textures_delta.clear();
        assert!(on_two_lines > 0, "no name ever took two lines");
    }

    #[test]
    fn nothing_overlaps_on_the_shelf() {
        for size in SIZES {
            let game = game(size, grey);
            let packs: Vec<Rect> = labels()
                .map(|label| game.get_by_label(&label).rect())
                .collect();
            let signs = game.query_all_by_label("Odds");
            let signs: Vec<Rect> = signs.map(|sign| sign.rect()).collect();
            assert_eq!(signs.len(), packs.len());
            for (i, one) in packs.iter().enumerate() {
                assert!(
                    one.contains(signs[i].center()),
                    "{one:?} and {:?}",
                    signs[i]
                );
                for (j, other) in packs.iter().enumerate().skip(i + 1) {
                    let overlap = one.shrink(0.5).intersects(*other);
                    assert!(!overlap, "{one:?} and {other:?} on {size:?}");
                    let signs = signs[i].shrink(0.5).intersects(signs[j]);
                    assert!(!signs, "the signs of {i} and {j} on {size:?}");
                }
            }
        }
    }

    #[test]
    fn links_leave_the_game_open() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        let follow = |game: &mut Game, label: &str| {
            game.get_by_label(label).scroll_to_me();
            wait(game, 0.4);
            game.get_by_label(label).click();
            let mut new_tab = Vec::new();
            for _ in 0..4 {
                game.step();
                for command in &game.output().platform_output.commands {
                    if let OutputCommand::OpenUrl(link) = command {
                        new_tab.push(link.new_tab);
                    }
                }
            }
            assert_eq!(new_tab, [true], "{label}");
        };
        follow(&mut game, "Fan Content Policy");
        follow(&mut game, "Scryfall");
        click(&mut game, "Odds");
        let source = game.state().as_ref().unwrap().catalog[0].sources[0].clone();
        follow(&mut game, &source.label);
    }

    #[test]
    fn the_notice_of_wizards_policy_is_there_on_every_screen() {
        let notice = |game: &Game| {
            let found = game.query_by_label_contains("unofficial Fan Content permitted");
            found.map(|text| text.rect())
        };
        for size in SIZES {
            let mut game = game(size, grey);
            let window = Rect::from_min_size(Pos2::ZERO, size);
            let found = game.get_by_label_contains("unofficial Fan Content permitted");
            found.scroll_to_me();
            wait(&mut game, 1.0);
            let place = notice(&game).unwrap();
            assert!(window.contains_rect(place), "it is at {place:?} at {size}");
        }
        // On a phone there is no room for it all the time, but it is never far away.
        let mut game = game(SIZES[0], grey);
        click(&mut game, "About mishrip");
        let about = game.query_all_by_label_contains("unofficial Fan Content permitted");
        assert_eq!(
            about.count(),
            2,
            "at the end of the shelf, and in the sheet"
        );
    }

    /// Turns the wheel by 150 points, and says how far the shelf moved.
    fn turn_wheel(game: &mut Game) -> f32 {
        let first = labels().next().unwrap();
        let before = game.get_by_label(&first).rect().top();
        game.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -150.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        wait(game, 1.0);
        before - game.get_by_label(&first).rect().top()
    }

    #[test]
    fn the_wheel_scrolls_wherever_the_mouse_is() {
        for size in SIZES {
            let mut game = game(size, grey);
            let window = Rect::from_min_size(Pos2::ZERO, size);
            let header = pos2(size.x / 2.0, 20.0);
            let edge = window.right_center() - vec2(2.0, 0.0);
            let footer = window.center_bottom() - vec2(0.0, 5.0);
            // At first it is unknown where the mouse is.
            let places = [header, window.center(), edge, footer].map(Some);
            for mouse in [None].into_iter().chain(places) {
                if let Some(mouse) = mouse {
                    game.hover_at(mouse);
                    game.step();
                }
                let moved = turn_wheel(&mut game);
                let as_told = (moved - 150.0).abs() < 1.0;
                assert!(as_told, "it moved by {moved} with the mouse at {mouse:?}");
            }
        }
    }

    #[test]
    fn the_shelf_stays_where_it_is_behind_the_odds() {
        let mut game = game(SIZES[2], grey);
        click(&mut game, "Odds");
        for mouse in [pos2(300.0, 20.0), pos2(50.0, 500.0)] {
            game.hover_at(mouse);
            game.step();
            assert_eq!(turn_wheel(&mut game), 0.0, "with the mouse at {mouse}");
        }
    }

    #[test]
    fn the_odds_darken_what_lies_below_the_bars_of_a_phone() {
        let mut game = game(SIZES[0], grey);
        let bars = SafeAreaInsets(MarginF32::symmetric(0.0, 30.0));
        game.input_mut().safe_area_insets = Some(bars);
        click(&mut game, "Odds");
        let screen = game.ctx.viewport_rect();
        assert_ne!(screen, game.ctx.content_rect());
        let darkens_all = game.output().shapes.iter().any(|shape| match &shape.shape {
            Shape::Rect(rect) => {
                let seen = rect.rect.intersect(shape.clip_rect);
                rect.fill == Color32::from_black_alpha(130) && seen == screen
            }
            _ => false,
        });
        assert!(darkens_all);
    }

    #[test]
    fn the_first_swipe_already_scrolls() {
        let mut game = game(SIZES[0], grey);
        let first = labels().next().unwrap();
        let before = game.get_by_label(&first).rect();
        game.drag_at(before.center());
        for step in 1..=10 {
            game.hover_at(before.center() - vec2(0.0, 15.0 * step as f32));
            game.step();
        }
        game.drop_at(before.center() - vec2(0.0, 150.0));
        wait(&mut game, 0.5);
        let moved = before.top() - game.get_by_label(&first).rect().top();
        assert!(moved > 100.0, "it moved by {moved}");
        assert!(
            progress(&game).is_none() && !is_sealed(&game),
            "a swipe is no tap"
        );
    }

    /// Swipes over the shelf in a twelfth of a second, getting faster until the end. Up is
    /// further down the shelf.
    fn flick(game: &mut Game, way: f32) {
        let start = pos2(180.0, 400.0);
        game.drag_at(start);
        game.step();
        for step in 1..=5 {
            let share = step as f32 / 5.0;
            game.hover_at(start - vec2(0.0, way * share * (0.35 + 0.65 * share)));
            game.step();
        }
        game.drop_at(start - vec2(0.0, way));
        game.step();
    }

    fn tap(game: &mut Game, at: Pos2) {
        game.drag_at(at);
        game.step();
        game.drop_at(at);
        game.step();
    }

    #[test]
    fn quick_swipes_go_far() {
        let mut game = game(SIZES[0], grey);
        let mut before = shelf(&game).unwrap();
        let mut moved = |game: &Game| {
            let now = shelf(game).unwrap();
            std::mem::replace(&mut before, now) - now
        };
        flick(&mut game, 200.0);
        wait(&mut game, 4.0);
        let once = moved(&game);
        assert!(once > 2.0 * SIZES[0].y, "it moved by {once}");
        for _ in 0..3 {
            flick(&mut game, 200.0);
            wait(&mut game, 0.1);
        }
        wait(&mut game, 4.0);
        let three_times = moved(&game);
        assert!(three_times > 5.0 * once, "{three_times} after {once}");
        // Beyond the end it swings back.
        for _ in 0..12 {
            flick(&mut game, 200.0);
        }
        wait(&mut game, 4.0);
        let last = labels().next_back().unwrap();
        let window = Rect::from_min_size(Pos2::ZERO, SIZES[0]);
        assert!(window.contains_rect(game.get_by_label(&last).rect()));
    }

    /// What egui hears of a finger.
    fn touch(game: &mut Game, phase: TouchPhase, pos: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let touch = Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(0),
            phase,
            pos,
            force: None,
        };
        let moved = Event::PointerMoved(pos);
        let events = &mut game.input_mut().events;
        events.push(touch);
        match phase {
            TouchPhase::Start => events.extend([moved, button(true)]),
            TouchPhase::Move => events.push(moved),
            TouchPhase::End => events.extend([button(false), Event::PointerGone]),
            TouchPhase::Cancel => {
                // The app for Android sees to it that this is no tap.
                let away = Event::PointerMoved(pos + vec2(100.0, 0.0));
                events.extend([away, moved, button(false), Event::PointerGone]);
            }
        }
        game.step();
    }

    /// Puts a finger down, moves it a bit, and lifts it after so many seconds.
    fn finger(game: &mut Game, start: Pos2, way: Vec2, seconds: f32) {
        touch(game, TouchPhase::Start, start);
        let steps = (60.0 * seconds).ceil();
        for step in 1..=steps as usize {
            let share = step as f32 / steps;
            touch(game, TouchPhase::Move, start + share * way);
        }
        touch(game, TouchPhase::End, start + way);
    }

    /// Unlike a mouse, a finger is nowhere before and after that.
    fn tap_on(game: &mut Game, label: &str) {
        let place = game.get_all_by_label(label).next().unwrap().rect();
        finger(game, place.center(), Vec2::ZERO, 0.05);
        wait(game, 0.6);
    }

    #[test]
    fn buttons_forgive_thumbs_that_roll_or_rest() {
        let mut game = game(SIZES[0], grey);
        pick_first(&mut game);
        tear(&mut game, 1.0);
        let key = game.get_by_label("Next card").rect();
        let (middle, top) = (key.center(), key.center_top() + vec2(0.0, 5.0));
        let mut seen = 1;
        for (start, way, seconds, counts) in [
            (middle, Vec2::ZERO, 0.05, true),
            (middle, vec2(20.0, 9.0), 0.2, true),
            (middle, Vec2::ZERO, 1.5, true),
            (middle, vec2(3.0, 2.0), 5.0, true),
            (top, vec2(0.0, -12.0), 0.2, true),
            // On second thoughts, it goes somewhere else.
            (middle, vec2(0.0, -90.0), 0.3, false),
            (middle, vec2(0.0, -90.0), 2.0, false),
        ] {
            finger(&mut game, start, way, seconds);
            wait(&mut game, 0.6);
            seen += usize::from(counts);
            let now = progress(&game).unwrap();
            assert_eq!(now.0, seen, "after {way} in {seconds} s from {start}");
        }
        // The phone takes the finger away, for example to go home.
        for way in [Vec2::ZERO, vec2(0.0, -14.0)] {
            touch(&mut game, TouchPhase::Start, middle);
            touch(&mut game, TouchPhase::Move, middle + way);
            touch(&mut game, TouchPhase::Cancel, middle + way);
            wait(&mut game, 0.6);
            assert_eq!(progress(&game).unwrap().0, seen, "after {way}");
        }
    }

    #[test]
    fn tapping_on_does_not_throw_away_a_pack_that_nobody_has_seen() {
        for size in SIZES {
            let mut game = game(size, grey);
            pick_first(&mut game);
            let thumb = game.get_by_label("Tear it open").rect().center();
            let all = Some((15, None));
            let mut taps = 0;
            while progress(&game) != all {
                finger(&mut game, thumb, Vec2::ZERO, 0.02);
                taps += 1;
                assert!(
                    taps < 300,
                    "the thumb does not get through the pack at {size}"
                );
            }
            for _ in 0..12 {
                finger(&mut game, thumb, Vec2::ZERO, 0.02);
            }
            assert_eq!(progress(&game), all, "at {size}");
            wait(&mut game, 1.0);
            finger(&mut game, thumb, Vec2::ZERO, 0.05);
            wait(&mut game, 0.1);
            assert!(is_sealed(&game), "there is no other pack at {size}");
        }
    }

    #[test]
    fn a_finger_can_come_from_beside_a_pack_to_tear_it() {
        let sealed = |game: &Game| match &game.state().as_ref().unwrap().stage {
            Stage::Sealed(Sealed { tear, body, .. }) => {
                let size = body.pose.height * vec2(wrapper::ASPECT, 1.0);
                Some((*tear, Rect::from_center_size(body.pose.center, size)))
            }
            _ => None,
        };
        for (size, side) in SIZES
            .into_iter()
            .flat_map(|size| [(size, -1.0), (size, 1.0)])
        {
            let mut game = game(size, grey);
            tap_on(&mut game, &labels().next().unwrap());
            wait(&mut game, 1.0);
            let (_, pack) = sealed(&game).unwrap();
            let edge = pos2(
                pack.center().x + side * 0.5 * pack.width(),
                pack.top() + 0.1 * pack.height(),
            );
            let start = edge + vec2(10.0 * side, 0.0);
            // Next to the pack, a tap means nothing.
            finger(&mut game, start, Vec2::ZERO, 0.05);
            wait(&mut game, 1.0);
            assert_eq!(sealed(&game), Some((0.0, pack)), "at {size}");

            // It is not torn before the finger gets there, and never runs ahead of it.
            touch(&mut game, TouchPhase::Start, start);
            for share in [0.0, 0.25, 0.5] {
                let way = vec2(-side * share * pack.width(), 0.0);
                touch(&mut game, TouchPhase::Move, edge + way);
                let (tear, _) = sealed(&game).unwrap();
                assert!((tear - share / 0.85).abs() < 0.01, "{tear} at {size}");
            }
            let end = pos2(pack.center().x, edge.y);
            touch(&mut game, TouchPhase::End, end);
            wait(&mut game, 1.5);
            assert_eq!(progress(&game), Some((1, Some(0))), "at {size}");
        }
    }

    #[test]
    fn a_phone_is_told_where_swipes_belong_to_the_game() {
        let size = SIZES[0];
        let mut game = game(size, grey);
        let swiped = |game: &Game| game.state().as_ref().unwrap().swiped();
        assert_eq!(swiped(&game), None, "on the shelf");
        tap_on(&mut game, &labels().next().unwrap());
        let pack = swiped(&game).unwrap();
        assert!(pack.width() > size.x - 20.0, "{pack:?}");
        tap_on(&mut game, "Odds");
        assert_eq!(swiped(&game), None, "below a sheet");
        tap_on(&mut game, "Close");
        assert_eq!(swiped(&game), Some(pack));
        tear(&mut game, 1.0);
        assert_eq!(swiped(&game), None, "with a single card");
        press(&mut game, Key::ArrowRight);
        let row = swiped(&game).unwrap();
        assert!(row.left() < 20.0, "{row:?}");
        // On the other side, the phone still has its gesture.
        assert!(row.right() < 0.5 * size.x, "{row:?}");
        press(&mut game, Key::Escape);
        assert_eq!(swiped(&game), None, "with the whole pack");
    }

    #[test]
    fn a_finger_slides_along_the_row_to_look_back() {
        for size in &SIZES[..2] {
            let mut game = game(*size, grey);
            pick_first(&mut game);
            tear(&mut game, 1.0);
            for _ in 0..9 {
                press(&mut game, Key::ArrowRight);
            }
            let cards = game.get_all(By::new().role(Role::Button).label_contains("non-foil"));
            let cards = cards.map(|card| card.rect());
            let row: Vec<Rect> = cards.filter(|card| card.height() < 130.0).collect();
            assert_eq!(row.len(), 9, "all but the one that is held up");
            let (first, last) = (row[0], row[8]);
            assert!(first.left() < last.left());

            let start = last.left_center() + vec2(3.0, 0.0);
            touch(&mut game, TouchPhase::Start, start);
            let mut shown = Vec::new();
            for step in 0..=60 {
                let way = first.left() - 5.0 - start.x;
                let at = start + vec2(way * step as f32 / 60.0, 0.0);
                touch(&mut game, TouchPhase::Move, at);
                shown.extend(progress(&game).unwrap().1);
            }
            shown.dedup();
            assert_eq!(shown, [8, 7, 6, 5, 4, 3, 2, 1, 0], "at {size}");
            // Where no card has been yet, it is the latest one.
            let end = pos2(size.x - 20.0, start.y);
            touch(&mut game, TouchPhase::Move, end);
            assert_eq!(progress(&game), Some((10, Some(9))));
            touch(&mut game, TouchPhase::End, end);
            wait(&mut game, 0.5);
            assert_eq!(progress(&game), Some((10, Some(9))));
            // Without any sliding, a tap picks what is there.
            finger(
                &mut game,
                row[4].left_center() + vec2(3.0, 0.0),
                Vec2::ZERO,
                0.05,
            );
            assert_eq!(progress(&game), Some((10, Some(4))));
            // On a place where none has been yet, the words tell what to expect there. They can
            // still be read when the finger is out of the way, but not for ever.
            let step = (last.left() - first.left()) / 8.0;
            let place = first.center() + vec2(14.0 * step, 0.0);
            finger(&mut game, place, Vec2::ZERO, 0.05);
            assert_eq!(
                progress(&game),
                Some((10, Some(4))),
                "nobody asked for a card"
            );
            let words = |game: &Game, words| game.query_by_label_contains(words).is_some();
            assert!(words(&game, "Card 15 of 15. Rare. Headliner"), "at {size}");
            wait(&mut game, 5.0);
            assert!(!words(&game, "Card 15 of 15"), "at {size}");
            assert!(words(&game, "Card 5 of 15. Commons"), "at {size}");
        }
    }

    /// A phone that turns its face to the right, and whether its sensor is on.
    #[derive(Clone, Default)]
    struct Hand(Rc<Cell<(f32, bool)>>);

    impl Sensor for Hand {
        fn turn_on(&mut self, on: bool) {
            self.0.set((self.0.get().0, on));
        }

        fn read(&self) -> Option<Attitude> {
            let (angle, on) = self.0.get();
            let (sin, cos) = (0.5 * angle).sin_cos();
            on.then(|| Attitude::from_rotation([0.0, sin, 0.0, cos], 0))
        }
    }

    #[test]
    fn a_held_card_turns_with_the_phone() {
        for size in &SIZES[..2] {
            let mut game = game(*size, grey);
            let hand = Hand::default();
            let app = game.state_mut().as_mut().unwrap();
            app.feel_with(Box::new(hand.clone()));
            pick_first(&mut game);
            tear(&mut game, 1.0);
            let tilt = |game: &Game| match &game.state().as_ref().unwrap().stage {
                Stage::Opened(opened) => opened.spread.tilt(),
                _ => panic!("the pack is not open"),
            };
            let cards = game.get_all(By::new().role(Role::Button).label_contains("non-foil"));
            let card = cards.map(|card| card.rect().center()).next().unwrap();

            // A tap is over before the sensor would be of any use.
            finger(&mut game, card, Vec2::ZERO, 0.15);
            assert!(!hand.0.get().1);
            wait(&mut game, 0.6);
            assert_eq!(progress(&game), Some((2, Some(1))), "at {size}");

            touch(&mut game, TouchPhase::Start, card);
            wait(&mut game, 0.5);
            assert!(hand.0.get().1, "it is on while a finger holds the card");
            assert!(tilt(&game).length() < 0.01, "{:?}", tilt(&game));
            hand.0.set((0.2, true));
            wait(&mut game, 0.5);
            let turned = tilt(&game);
            assert!(turned.x > 0.25 && turned.y.abs() < 0.01, "{turned:?}");
            // Nobody has to let go after a while.
            wait(&mut game, 12.0);
            assert!((tilt(&game) - turned).length() < 0.02, "{:?}", tilt(&game));
            // Something else comes to the front for a moment, like a call.
            for paused in [true, false] {
                game.state_mut().as_mut().unwrap().pause(paused);
                wait(&mut game, 0.5);
                assert_eq!(hand.0.get().1, !paused);
            }
            // A finger can turn it at the same time.
            touch(&mut game, TouchPhase::Move, card - vec2(60.0, 0.0));
            wait(&mut game, 0.2);
            assert!(tilt(&game).x < turned.x - 0.2, "{:?}", tilt(&game));
            touch(&mut game, TouchPhase::Move, card);
            wait(&mut game, 0.2);
            touch(&mut game, TouchPhase::End, card);
            assert!(!hand.0.get().1, "it is off again");
            wait(&mut game, 1.5);
            assert!(tilt(&game).length() < 0.01, "{:?}", tilt(&game));
            assert_eq!(progress(&game), Some((2, Some(1))), "that was no tap");
        }
    }

    #[test]
    fn the_mat_turns_the_card_without_covering_it() {
        for size in &SIZES[..2] {
            let mut game = game(*size, grey);
            let hand = Hand::default();
            game.state_mut()
                .as_mut()
                .unwrap()
                .feel_with(Box::new(hand.clone()));
            pick_first(&mut game);
            tear(&mut game, 1.0);
            let hero = game
                .get_all(By::new().role(Role::Button).label_contains("non-foil"))
                .next()
                .unwrap()
                .rect();
            let mat = pos2(5.0, hero.center().y);
            assert!(!hero.contains(mat), "at {size}");
            let tilt = |game: &Game| match &game.state().as_ref().unwrap().stage {
                Stage::Opened(opened) => opened.spread.tilt(),
                _ => panic!("the pack is not open"),
            };
            finger(&mut game, mat, Vec2::ZERO, 0.1);
            assert!(!hand.0.get().1);
            touch(&mut game, TouchPhase::Start, mat);
            wait(&mut game, 0.5);
            assert!(hand.0.get().1, "holding off the card at {size}");
            hand.0.set((0.2, true));
            wait(&mut game, 0.5);
            let turned = tilt(&game);
            assert!(turned.x > 0.25, "{turned:?} at {size}");
            touch(&mut game, TouchPhase::Move, mat + vec2(65.0, 0.0));
            wait(&mut game, 0.15);
            assert!(tilt(&game).x > turned.x + 0.2);
            touch(&mut game, TouchPhase::Cancel, mat);
            assert!(!hand.0.get().1);
            assert_eq!(progress(&game), Some((1, Some(0))));
            tap_on(&mut game, "Next card");
            assert_eq!(progress(&game), Some((2, Some(1))));
            tap_on(&mut game, "Odds");
            touch(&mut game, TouchPhase::Start, mat);
            wait(&mut game, 0.5);
            assert!(!hand.0.get().1, "the sheet covers the table");
            touch(&mut game, TouchPhase::End, mat);
        }
    }

    #[test]
    fn not_everybody_wants_to_tilt_the_phone() {
        let mut game = game(SIZES[0], grey);
        let has_switch = |game: &Game| game.query_by_label("Tilt to shine").is_some();
        tap_on(&mut game, "About mishrip");
        assert!(!has_switch(&game), "nobody tilts a computer");
        tap_on(&mut game, "Close");
        let hand = Hand::default();
        let app = game.state_mut().as_mut().unwrap();
        app.feel_with(Box::new(hand.clone()));
        tap_on(&mut game, "About mishrip");
        tap_on(&mut game, "Tilt to shine");
        assert!(has_switch(&game), "the sheet stays open");
        tap_on(&mut game, "Close");
        assert_eq!(keep::setting("tilt").as_deref(), Some("off"));

        pick_first(&mut game);
        tear(&mut game, 1.0);
        let cards = game.get_all(By::new().role(Role::Button).label_contains("non-foil"));
        let card = cards.map(|card| card.rect().center()).next().unwrap();
        touch(&mut game, TouchPhase::Start, card);
        wait(&mut game, 1.0);
        assert!(!hand.0.get().1, "the sensor stays off");
        touch(&mut game, TouchPhase::End, card);
        wait(&mut game, 0.6);
        assert_eq!(
            progress(&game),
            Some((2, Some(1))),
            "a long tap still counts"
        );
    }

    /// A phone that does not allow its sensor, and how often it was asked to.
    #[derive(Clone, Default)]
    struct Guarded(Rc<Cell<u32>>);

    impl Sensor for Guarded {
        fn turn_on(&mut self, _: bool) {}

        fn read(&self) -> Option<Attitude> {
            None
        }

        fn ask(&self) {
            self.0.set(self.0.get() + 1);
        }

        fn permission(&self) -> Permission {
            Permission::Missing
        }
    }

    #[test]
    fn a_phone_is_asked_for_its_sensor_when_a_finger_has_held_a_card() {
        let mut game = game(SIZES[0], grey);
        let phone = Guarded::default();
        let app = game.state_mut().as_mut().unwrap();
        app.feel_with(Box::new(phone.clone()));
        pick_first(&mut game);
        tear(&mut game, 1.0);
        let cards = game.get_all(By::new().role(Role::Button).label_contains("non-foil"));
        let card = cards.map(|card| card.rect().center()).next().unwrap();
        finger(&mut game, card, Vec2::ZERO, 0.15);
        wait(&mut game, 0.6);
        assert_eq!(phone.0.get(), 0, "a tap needs no sensor");
        touch(&mut game, TouchPhase::Start, card);
        wait(&mut game, 1.0);
        assert_eq!(phone.0.get(), 0, "the question would come between");
        touch(&mut game, TouchPhase::End, card);
        assert_eq!(phone.0.get(), 1);

        // The player says no, and thinks better of it.
        for paused in [true, false] {
            game.state_mut().as_mut().unwrap().pause(paused);
        }
        assert_eq!(keep::setting("tilt").as_deref(), Some("off"));
        finger(&mut game, card, Vec2::ZERO, 1.0);
        assert_eq!(phone.0.get(), 1);
        press(&mut game, Key::Escape);
        press(&mut game, Key::Escape);
        tap_on(&mut game, "About mishrip");
        tap_on(&mut game, "Tilt to shine");
        assert_eq!(phone.0.get(), 2);
    }

    #[test]
    fn a_sheet_can_be_pulled_down() {
        let is_there = |game: &Game| game.state().as_ref().unwrap().has_sheet();
        for size in &SIZES[..2] {
            let mut game = game(*size, grey);
            let middle = 0.5 * size.x;
            // By its title, by the list on it, and by neither.
            for (from, down, seconds, leaves) in [
                (0.0, 50.0, 0.5, false),
                (0.0, 0.5 * size.y, 0.5, true),
                (0.0, 60.0, 0.06, true),
                (110.0, 50.0, 0.5, false),
                (110.0, 0.5 * size.y, 0.4, true),
                (110.0, 60.0, 0.06, true),
                (-40.0, 0.0, 0.05, true),
            ] {
                tap_on(&mut game, "Odds");
                assert!(is_there(&game));
                let title = game.get(By::new().role(Role::Heading)).rect();
                let start = match from {
                    // Next to it, on what is behind.
                    from if from < 0.0 => pos2(10.0, title.top().min(size.y) - 40.0),
                    from => pos2(middle, title.center().y + from),
                };
                let start = start.max(pos2(5.0, 5.0));
                finger(&mut game, start, vec2(0.0, down), seconds);
                wait(&mut game, 0.6);
                let label = format!("pulled by {down} from {start} at {size}");
                assert_eq!(is_there(&game), !leaves, "{label}");
                if !leaves {
                    let now = game.get(By::new().role(Role::Heading)).rect();
                    assert!(now.distance_to_pos(title.min) < 1.0, "{label}: {now:?}");
                    press(&mut game, Key::Escape);
                }
                assert!(game.query_by_label("Close").is_none(), "{label}");
            }
        }
    }

    #[test]
    fn a_list_on_a_sheet_scrolls_before_the_sheet_is_pulled() {
        let mut game = game(SIZES[0], grey);
        tap_on(&mut game, "About mishrip");
        let place = |game: &Game| {
            let title = game.get(By::new().role(Role::Heading)).rect().top();
            (title, game.get_by_label("How to play").rect().top())
        };
        let (title, start) = place(&game);
        finger(&mut game, pos2(180.0, 400.0), vec2(0.0, -150.0), 0.5);
        wait(&mut game, 1.0);
        let (still, up) = place(&game);
        assert_eq!(still, title);
        assert!(up < start - 100.0, "it scrolled from {start} to {up}");
        // The first part of the way takes the list back, and only the rest pulls the sheet. What
        // the finger is on stays below it, also when it moves back up.
        let at = pos2(180.0, 180.0);
        touch(&mut game, TouchPhase::Start, at);
        for way in [5.0, 60.0, 150.0, 300.0, 430.0, 250.0, 30.0, 0.0, 430.0] {
            for _ in 0..2 {
                touch(&mut game, TouchPhase::Move, at + vec2(0.0, way));
            }
            let (sheet, list) = place(&game);
            let pulled = (way - (start - up)).max(0.0);
            assert!((list - up - way).abs() < 1.0, "the list is at {list}");
            assert!((sheet - title - pulled).abs() < 1.0, "it is at {sheet}");
        }
        touch(&mut game, TouchPhase::End, at + vec2(0.0, 430.0));
        wait(&mut game, 0.6);
        assert!(game.query_by_role(Role::Heading).is_none());
        // Every sheet starts at the top.
        tap_on(&mut game, "About mishrip");
        assert_eq!(place(&game), (title, start));
    }

    #[test]
    fn fingers_have_room_on_every_screen_of_a_phone() {
        let check = |game: &Game, size: Vec2, screen: &str| {
            let window = Rect::from_min_size(Pos2::ZERO, size);
            for role in [Role::Button, Role::RadioButton] {
                for thing in game.query_all_by_role(role) {
                    let label = thing.accesskit_node().label().unwrap_or_default();
                    let place = thing.rect();
                    // Fingers slide along the row of cards.
                    let is_card = label.contains("non-foil");
                    if is_card || !window.contains_rect(place) {
                        continue;
                    }
                    let is_large = place.width() >= 46.0 && place.height() >= 46.0;
                    assert!(is_large, "{label}: {place:?} on {screen} at {size}");
                }
            }
        };
        // The last one is half the screen of a phone, next to another app.
        for size in [SIZES[0], SIZES[1], vec2(411.0, 400.0)] {
            keep::set("collection", "");
            let mut game = game(size, grey);
            check(&game, size, "the shelf");
            click(&mut game, "Odds");
            check(&game, size, "a sheet");
            click(&mut game, "Close");
            pick_first(&mut game);
            check(&game, size, "the closed pack");
            tear(&mut game, 1.0);
            check(&game, size, "the first card");
            click(&mut game, SAVE);
            press(&mut game, Key::Escape);
            wait(&mut game, 1.0);
            check(&game, size, "the whole pack");
            click(&mut game, "Other packs");
            click(&mut game, "Your collection");
            check(&game, size, "the collection");
            game.get_by_label_contains("non-foil").click();
            wait(&mut game, 1.0);
            check(&game, size, "a saved card");
        }
    }

    #[test]
    fn a_tap_only_stops_the_shelf_while_it_moves() {
        let mut game = game(SIZES[0], grey);
        flick(&mut game, 200.0);
        wait(&mut game, 0.2);
        // Whatever is there then, there are packs or buttons all over the shelf.
        for y in [200.0, 300.0, 400.0] {
            flick(&mut game, 200.0);
            wait(&mut game, 0.2);
            tap(&mut game, pos2(100.0, y));
            let stopped = shelf(&game).unwrap();
            wait(&mut game, 1.0);
            let after = shelf(&game).expect("it opened a pack");
            assert!((after - stopped).abs() < 1.0, "{stopped}, later {after}");
        }
        // From now on taps count again.
        let window = Rect::from_min_size(Pos2::ZERO, SIZES[0]).shrink(60.0);
        let mut packs = labels().map(|label| game.get_by_label(&label).rect().center());
        let pack = packs.find(|pack| window.contains(*pack)).unwrap();
        drop(packs);
        tap(&mut game, pack);
        assert!(is_sealed(&game), "nothing was picked at {pack}");
    }

    #[test]
    fn the_shelf_can_be_sent_elsewhere_while_it_moves() {
        let mut game = game(SIZES[0], grey);
        let window = Rect::from_min_size(Pos2::ZERO, SIZES[0]);
        for decade in ["2010s", "1990s"] {
            flick(&mut game, 200.0);
            wait(&mut game, 0.2);
            game.get_by_label(decade).click();
            wait(&mut game, 2.0);
            let heading = game.get_by_label(&format!("The {decade}")).rect();
            assert!(window.contains_rect(heading), "{decade} is at {heading}");
        }
    }

    #[test]
    fn the_tab_key_reaches_packs_further_down() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        let last = labels().next_back().unwrap();
        // The two links, the logo, three icons and the decades come first, and next to every pack
        // is another icon.
        let decades = game.state().as_ref().unwrap().groups().len();
        for _ in 0..decades + 6 + 2 * (catalog().len() - 1) + 1 {
            press(&mut game, Key::Tab);
        }
        let pack = game.get_by_label(&last);
        assert!(pack.is_focused(), "{last} was not reached");
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 760.0));
        assert!(screen.contains_rect(pack.rect()), "it is out of view");
    }

    #[test]
    fn every_screen_works_on_a_phone() {
        play_every_pack(SIZES[0]);
    }

    #[test]
    fn every_screen_works_on_a_phone_on_its_side() {
        play_every_pack(SIZES[1]);
    }

    #[test]
    fn every_screen_works_on_a_desktop() {
        play_every_pack(SIZES[2]);
    }

    /// Buttons lie on nothing else that can be pressed, and all of them can be seen.
    fn nothing_is_covered(game: &Game, size: Vec2) {
        let window = Rect::from_min_size(Pos2::ZERO, size);
        let is_control = |label: &str| {
            let odds = label.starts_with("Odds");
            let sound = label.starts_with("Turn the sound");
            let others = [
                "Next card",
                "All cards",
                "See all cards",
                "Turn over",
                "Other packs",
                "Try again",
                "Open packs",
                "Back to collection",
                "Your collection",
                SAVE,
                TAKE_OUT,
            ];
            odds || sound || others.contains(&label) || label == "mishrip, all packs"
        };
        let things = game.get_all(By::new().role(Role::Button));
        let things: Vec<(String, Rect)> = things
            .map(|thing| {
                (
                    thing.accesskit_node().label().unwrap_or_default(),
                    thing.rect(),
                )
            })
            .collect();
        for (i, (label, one)) in things.iter().enumerate() {
            if !is_control(label) {
                continue;
            }
            assert!(
                window.contains_rect(*one),
                "{label} is at {one:?} on {size:?}"
            );
            for (j, (other, rect)) in things.iter().enumerate() {
                let apart = i == j || !one.shrink(0.5).intersects(*rect);
                assert!(apart, "{label} and {other} are both at {one:?} on {size:?}");
            }
        }
    }

    fn play_every_pack(size: Vec2) {
        let mut game = game(size, grey);
        let on_screen = |game: &Game, label: &str| {
            let rect = game.get_all_by_label(label).next().unwrap().rect();
            let screen = Rect::from_min_size(pos2(0.0, 0.0), size);
            assert!(screen.contains_rect(rect), "{label} is at {rect:?}");
        };
        // The main one is where the thumb already is, whatever it is about to do.
        let mut corner = None;
        let mut is_main = |game: &Game, label: &str| {
            on_screen(game, label);
            let key = game.get_by_label(label).rect();
            let corner = *corner.get_or_insert(key.right_bottom());
            let moved = corner.distance(key.right_bottom());
            assert!(moved < 0.5, "{label} is {moved} away from the others");
            assert!(key.height() >= FINGER, "{label} is only {key:?}");
        };
        for (i, product) in catalog().iter().enumerate() {
            let anywhere = Pose::new(Pos2::ZERO, 100.0);
            game.state_mut().as_mut().unwrap().pick(i, anywhere, 0.0);
            wait(&mut game, 0.6);
            on_screen(&game, "Tear the pack open");
            is_main(&game, "Tear it open");
            click(&mut game, "Odds");
            on_screen(&game, "Close");
            click(&mut game, "Close");
            tear(&mut game, 1.0);
            is_main(&game, "Next card");
            click(&mut game, "Next card");
            assert_eq!(progress(&game), Some((2, Some(1))), "{}", product.id);
            while game.query_by_label("Next card").is_some() {
                nothing_is_covered(&game, size);
                press(&mut game, Key::ArrowRight);
            }
            nothing_is_covered(&game, size);
            is_main(&game, "See all cards");
            click(&mut game, "See all cards");
            is_main(&game, "Open another");
            on_screen(&game, "Other packs");
            click(&mut game, "Other packs");
            assert!(progress(&game).is_none());
        }
    }
}
