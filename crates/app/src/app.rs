//! Pick a pack, tear it open, look through the cards.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    Align, CentralPanel, Context, CursorIcon, FontId, Frame, Hyperlink, Key, Label, Layout,
    Painter, Panel, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke, TextStyle,
    Ui, UiBuilder, UiKind, UiStackInfo, Vec2, WidgetInfo, accesskit::Role, emath::GuiRounding,
    lerp, pos2, scroll_area::ScrollSource, style::ScrollAnimation, vec2,
};
use eframe::glow;
use mishrip_core::{Finish, Places, Product, Pull, catalog};
use rand::{SeedableRng as _, rngs::StdRng};

use crate::card::{Body, Pose, centered, leaning};
use crate::glide::{self, Shown};
use crate::images::{self, Images};
use crate::odds::{self, Question};
use crate::prices::{self, Prices};
use crate::scene::{Room, Scene};
use crate::signs;
use crate::sound::{Noise, Sound};
use crate::spread::{
    Spread, Table, Wish, dragged_by, focus_ring, presses, primary, wants_back, way_back,
};
use crate::theme;
use crate::wrapper::{self, Skins, Wrapper};

/// Required by the Wizards of the Coast Fan Content Policy, in Wizards' own words.
const FAN_CONTENT: &str = "mishrip is unofficial Fan Content permitted under the Fan Content \
    Policy. Not approved/endorsed by Wizards. Portions of the materials used are property of \
    Wizards of the Coast. ©Wizards of the Coast LLC.";
const SCRYFALL: &str =
    "Card data, pictures and prices come from Scryfall, which does not endorse mishrip.";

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
}

pub struct Mishrip {
    catalog: Vec<Product>,
    skins: Skins,
    images: Images,
    prices: Prices,
    /// Where the good cards lie in the packs that this was needed for so far.
    places: HashMap<usize, Places>,
    sound: Sound,
    /// Nothing if the graphics driver is too old for 3D.
    scene: Option<Scene>,
    /// Finishes whose shaders will be needed soon.
    films: Vec<Finish>,
    /// Where the lamp in the player's hand is, and how bright.
    hand: Pos2,
    hand_light: f32,
    rng: StdRng,
    /// The pack whose decade the shelf shall scroll to.
    jump: Option<usize>,
    stage: Stage,
    /// The product whose odds are being shown, and the card that they are about.
    odds: Option<(usize, Option<Pull>)>,
}

enum Stage {
    Shelf,
    Sealed(Sealed),
    Opened(Box<Opened>),
}

/// A pack in hand. What is inside is already decided, so its pictures can start loading.
struct Sealed {
    product: usize,
    pulls: Vec<Pull>,
    body: Body,
    since: f64,
    /// How far the top is torn, from 0 to 1, and how fast that goes, per second.
    tear: f32,
    speed: f32,
    /// Tearing the rest of the way on its own.
    ripping: bool,
    from_right: bool,
}

struct Opened {
    product: usize,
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
    width: f32,
    name_size: f32,
    short_months: bool,
}

impl CaptionStyle {
    /// The name of a set. One that is too long for a line has its subtitle on the next.
    fn name(&self, ui: &Ui, product: &Product) -> String {
        let font = theme::serif(self.name_size);
        let name = product.set.clone();
        let line = ui.painter().layout_no_wrap(name, font, theme::INK);
        match product.set.split_once(": ") {
            Some((title, subtitle)) if line.size().x > self.width => {
                format!("{title}:\n{subtitle}")
            }
            _ => product.set.clone(),
        }
    }

    /// Of the name and the kind of a pack. On a narrow shelf, both can take two lines.
    fn title_height(&self, ui: &Ui, product: &Product) -> f32 {
        let name = (self.name(ui, product), theme::serif(self.name_size));
        let kind = (product.kind.clone(), TextStyle::Body.resolve(ui.style()));
        let lines = [name, kind].map(|(text, font)| {
            let text = ui.painter().layout(text, font, theme::INK, self.width);
            text.size().y
        });
        lines.iter().sum()
    }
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
        };
        Self::with(outside, &cc.egui_ctx, cc.gl.clone(), seed)
    }

    pub(crate) fn with(
        outside: Outside,
        ctx: &Context,
        gl: Option<Arc<glow::Context>>,
        seed: Option<u64>,
    ) -> Self {
        theme::install(ctx);
        Self {
            catalog: catalog(),
            skins: Skins::new(ctx.clone()),
            images: Images::new(ctx.clone(), outside.pictures),
            prices: Prices::new(ctx.clone(), outside.prices),
            places: HashMap::new(),
            sound: outside.sound,
            scene: gl.and_then(Scene::new),
            films: Vec::new(),
            hand: Pos2::ZERO,
            hand_light: 0.0,
            rng: seed.map_or_else(rand::make_rng, StdRng::seed_from_u64),
            jump: None,
            stage: Stage::Shelf,
            odds: None,
        }
    }

    /// Whether there is nothing to go back from, so that going back leaves the app.
    pub fn is_on_shelf(&self) -> bool {
        matches!(self.stage, Stage::Shelf) && self.odds.is_none()
    }

    /// Keeps quiet for as long as the game is not in front, as is right on a phone.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pause(&mut self, paused: bool) {
        self.sound.pause(paused);
    }

    /// One step back: from the odds to the pack, from a card to all of them, and from a pack to
    /// the shelf.
    fn go_back(&mut self, time: f64) {
        if self.odds.take().is_some() {
            return;
        }
        if let Stage::Opened(opened) = &mut self.stage {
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
        let pulls = self.catalog[product].open(&mut self.rng);
        let cards = &self.catalog[product].cards;
        for pull in &pulls {
            self.images.request(&cards[pull.card].image, pull.finish);
        }
        for pull in &pulls {
            self.images.request(&cards[pull.card].back(), pull.finish);
        }
        let names = pulls.iter().map(|pull| &*cards[pull.card].image.id);
        self.prices.request(names);
        known(&mut self.places, &self.catalog, product);
        self.films = pulls.iter().map(|pull| pull.finish).collect();
        self.films.extend([Finish::Nonfoil]);
        self.films.sort();
        self.films.dedup();
        self.sound.play(Noise::Pick);
        self.stage = Stage::Sealed(Sealed {
            product,
            pulls,
            body: Body::at(from),
            since: time,
            tear: 0.0,
            speed: 0.0,
            ripping: false,
            from_right: false,
        });
    }

    fn current_product(&self) -> Option<usize> {
        match &self.stage {
            Stage::Shelf => None,
            Stage::Sealed(sealed) => Some(sealed.product),
            Stage::Opened(opened) => Some(opened.product),
        }
    }

    /// Works through what makes the first look at a card slow, a bit in each frame.
    fn prepare(&mut self, ctx: &Context) {
        if let Some(scene) = &self.scene
            && let Some(finish) = self.films.pop()
        {
            scene.prepare(finish);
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

    fn header(&mut self, ui: &mut Ui) {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if logo(ui) {
                self.stage = Stage::Shelf;
                self.jump = Some(0);
            }
            let product = self.current_product();
            if product.is_none() {
                self.decades(ui);
            } else {
                ui.add_space(4.0);
                if way_back(ui) {
                    self.stage = Stage::Shelf;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let muted = self.sound.is_muted();
                let pressed = signs::loudspeaker(ui, muted).clicked();
                if pressed || presses(ui, Key::M) > 0 {
                    self.sound.mute(!muted);
                }
                if let Some(product) = product {
                    self.odds_sign(ui, product);
                }
            });
        });
    }

    /// The small "i" that tells the odds of a pack.
    fn odds_sign(&mut self, ui: &mut Ui, product: usize) {
        let sign = scroll_to_focus(signs::info(ui, "Odds"));
        odds::hint(&sign, || Question {
            product: &self.catalog[product],
            places: known(&mut self.places, &self.catalog, product),
            pull: None,
        });
        if sign.clicked() {
            self.odds = Some((product, None));
        }
    }

    /// Buttons that scroll the shelf.
    fn decades(&mut self, ui: &mut Ui) {
        let short = ui.available_width() < 320.0;
        if short {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.spacing_mut().button_padding.x = 6.0;
        } else {
            ui.add_space(8.0);
        }
        for (decade, packs) in self.groups() {
            let name = match short {
                true => format!("’{:02}s", decade % 100),
                false => format!("{decade}s"),
            };
            if ui.button(name).clicked() {
                self.jump = Some(packs.start);
            }
        }
    }

    fn shelf(&mut self, ui: &mut Ui, time: f64) {
        const HEADING: f32 = 52.0;
        /// With more packs in a row, they would be hard to tell apart.
        const MOST: usize = 8;
        let whole = ui.max_rect();
        let area = whole;
        // Space around each pack. The outermost ones line up with the header.
        let margin = side_margin(area).min(14.0);
        let area = area.shrink2(vec2(side_margin(area) - margin, 0.0));
        let groups = self.groups();
        // In a short, wide window there is only room for the text beside the packs.
        let beside = area.height() < 420.0 && area.width() > 600.0;
        let narrowest = if beside { 350.0 } else { 176.0 };
        let columns = ((area.width() / narrowest) as usize).clamp(1, MOST);
        let cell = (area.width() / columns as f32).min(400.0);
        // A whole row should fit on the screen, with its heading and the text below.
        let text = if beside { 0.0 } else { 192.0 };
        let height = (area.height() - HEADING - text)
            .min((cell - 2.0 * margin) / wrapper::ASPECT)
            .clamp(180.0, 660.0);
        let pack = vec2(height * wrapper::ASPECT, height);
        let left = area.center().x - cell * columns as f32 / 2.0;
        let text_width = match beside {
            true => cell - pack.x - 3.0 * margin,
            false => cell - margin,
        }
        .round_ui();
        let style = self.caption_style(ui, text_width);
        // Packs stand in the middle of their cells, unless the text is beside them.
        let indent = match beside {
            true => margin,
            false => (cell - pack.x) / 2.0,
        };

        // The wheel also turns the shelf while the mouse is over the header, as after a click on a
        // decade. And before the mouse has moved once, when egui does not know where it is.
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let elsewhere = !mouse.is_some_and(|mouse| whole.contains(mouse));
        let pass_wheel_on = elsewhere && self.odds.is_none();
        let jump = self.jump.take();
        let mut places = Vec::new();
        let shelf = |ui: &mut Ui| {
            if pass_wheel_on {
                let delta = ui.input(|input| input.smooth_scroll_delta());
                ui.scroll_with_delta_animation(delta, ScrollAnimation::none());
            }
            let mut picked = None;
            for (decade, group) in groups {
                let start = pos2(left + indent, ui.cursor().top());
                let heading = Rect::from_min_size(start, vec2(area.width(), HEADING));
                ui.allocate_rect(heading, Sense::hover());
                if jump == Some(group.start) {
                    ui.scroll_to_rect(heading, Some(Align::TOP));
                }
                let title = format!("The {decade}s");
                let layout = Layout::left_to_right(Align::Center);
                ui.new_child(UiBuilder::new().max_rect(heading).layout(layout))
                    .label(RichText::new(title).font(theme::serif(25.0)));

                for first in group.clone().step_by(columns) {
                    let row = first..(first + columns).min(group.end);
                    let top = ui.cursor().top();
                    let mut bottom = top;
                    let titles = row
                        .clone()
                        .map(|i| style.title_height(ui, &self.catalog[i]));
                    let tallest = titles.fold(0.0, f32::max);
                    for i in row {
                        let x = left + (i - first) as f32 * cell;
                        let rect = Rect::from_min_size(pos2(x + indent, top), pack);
                        let (start, align) = if beside {
                            let start = rect.right_top() + vec2(1.5 * margin, height * 0.2);
                            (start, Align::Min)
                        } else {
                            let start = pos2(x + margin / 2.0, rect.bottom() + margin);
                            (start, Align::Center)
                        };
                        let end = pos2(start.x + text_width, f32::INFINITY);
                        let builder = UiBuilder::new()
                            .id_salt(i)
                            .max_rect(Rect::from_min_max(start, end).round_ui())
                            .layout(Layout::top_down(align));
                        let mut text = ui.new_child(builder);
                        places.push(rect);
                        let (pose, clicked) = self.shelf_pack(ui, i, rect, time);
                        if self.caption(&mut text, i, &style, tallest) || clicked {
                            picked = Some((i, pose));
                        }
                        bottom = bottom.max(rect.bottom()).max(text.min_rect().bottom());
                    }
                    let end = pos2(left + cell * columns as f32, bottom + margin);
                    ui.allocate_rect(Rect::from_min_max(pos2(left, top), end), Sense::hover());
                }
            }
            picked
        };
        // What scrolls out of view fades into the mat, which egui does not know about.
        let mat = Frame::NONE.fill(theme::MAT);
        let mat = UiStackInfo::new(UiKind::CentralPanel).with_frame(mat);
        let mat = UiBuilder::new().ui_stack_info(mat);
        // egui only learns of a touch screen from the first touch, and would miss that swipe.
        let scroll = ScrollArea::vertical().scroll_source(ScrollSource::ALL);
        let scroll = scroll.auto_shrink(false);
        let shown = ui.scope_builder(mat, |ui| glide::show(ui, scroll, shelf));
        let Shown { inner, ahead } = shown.inner;
        self.load_skins(area, &places, ahead);
        if let Some((product, pose)) = inner {
            self.pick(product, pose, time);
        }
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

    /// Texts below the packs are alike, so the longest ones decide what all of them look like.
    fn caption_style(&self, ui: &Ui, width: f32) -> CaptionStyle {
        const FULL: f32 = 19.0;
        let painter = ui.painter();
        let widest = |font: FontId, text: fn(&Product) -> String| {
            let width = |text| {
                painter
                    .layout_no_wrap(text, font.clone(), theme::INK)
                    .size()
                    .x
            };
            let texts = self.catalog.iter().map(text);
            texts.map(width).fold(1.0, f32::max)
        };
        // The longest names go on two lines, instead of making all others small.
        let name = widest(theme::serif(FULL), |product| {
            let parts = product.set.split_inclusive(": ");
            parts.max_by_key(|part| part.len()).unwrap_or("").to_owned()
        });
        let sold = widest(TextStyle::Body.resolve(ui.style()), |product| {
            sold(product, false)
        });
        CaptionStyle {
            width,
            // Anything smaller is hard to read, so then a name may take two lines.
            name_size: (FULL * (width - 1.0) / name).clamp(14.0, FULL),
            short_months: sold > width,
        }
    }

    /// What the shelf says about a pack. Returns whether to open one. The tallest title of the
    /// row keeps the buttons on one line.
    fn caption(&mut self, ui: &mut Ui, i: usize, style: &CaptionStyle, tallest: f32) -> bool {
        let product = &self.catalog[i];
        ui.add_space(tallest - style.title_height(ui, product));
        let name = RichText::new(style.name(ui, product));
        ui.label(name.font(theme::serif(style.name_size)));
        ui.label(&product.kind);
        ui.label(sold(product, style.short_months));
        ui.add_space(2.0);
        let row = vec2(107.0, 38.0);
        let layout = Layout::left_to_right(Align::Center);
        let buttons = ui.allocate_ui_with_layout(row, layout, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let open = scroll_to_focus(ui.add(primary("Open"))).clicked();
            self.odds_sign(ui, i);
            open
        });
        let credit = RichText::new(&self.catalog[i].wrapper.credit).small();
        ui.label(credit.color(theme::INK_DIM));
        buttons.inner
    }

    /// A pack that can be picked. Returns where it is and whether that happened.
    fn shelf_pack(&self, ui: &Ui, product: usize, rect: Rect, time: f64) -> (Pose, bool) {
        let id = ui.scope_id().with(product);
        let response = scroll_to_focus(ui.interact(rect, id, Sense::click()));
        response.widget_info(|| {
            let Product { set, kind, .. } = &self.catalog[product];
            let label = format!("{set} {kind}");
            WidgetInfo::labeled(Role::Button, true, label)
        });
        let animate = |what: &str, on: bool, seconds: f32| {
            ui.ctx().animate_bool_with_time(id.with(what), on, seconds)
        };
        let pressed = animate("press", response.hovered(), 0.15);
        let raised = animate("raise", response.hovered() || response.has_focus(), 0.12);
        let mouse = ui.input(|input| input.pointer.latest_pos());
        let pose = Pose {
            center: rect.center() - vec2(0.0, 7.0 * raised),
            height: rect.height() * (1.0 + 0.018 * raised),
            tilt: pressed * mouse.map_or(Vec2::ZERO, |mouse| leaning(rect, mouse)),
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
        focus_ring(
            ui.painter(),
            &response,
            rect.translate(pose.center - rect.center()),
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        (pose, response.clicked())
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
    fn sealed(&self, ui: &mut Ui, sealed: &mut Sealed, time: f64, seconds: f32) -> Fate {
        let area = ui.max_rect();
        // In a low window, the way back in the header has to do.
        let has_way_back = area.height() > 480.0;
        let below = if has_way_back { 108.0 } else { 62.0 };
        let height = (area.height() - below)
            .min(area.width() * 0.8 / wrapper::ASPECT)
            .clamp(160.0, 900.0);
        let rest = Rect::from_center_size(
            area.center() - vec2(0.0, 0.5 * below - 11.0),
            vec2(height * wrapper::ASPECT, height),
        );
        let arrival = theme::progress(time, sealed.since, 0.4);
        let response = ui.interact(rest, ui.scope_id().with("sealed"), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Tear the pack open"));
        let response = response.on_hover_and_drag_cursor(CursorIcon::Grab);
        if let Some(drag) = dragged_by(ui, &response).filter(|_| !sealed.ripping) {
            sealed.from_right = drag.x < 0.0;
            let tear = (drag.x.abs() / (rest.width() * 0.85)).min(1.0);
            let speed = (tear - sealed.tear) / seconds.max(1e-3);
            sealed.speed += 0.4 * (speed - sealed.speed);
            sealed.tear = tear;
        }
        let key = presses(ui, Key::Space) + presses(ui, Key::Enter) > 0;
        if response.clicked() || key || (response.drag_stopped() && sealed.tear > COMMITTED) {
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
            center: rest.center() + vec2(0.012 * height * pull, 0.0),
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
        let hint = if ui.input(|input| input.has_touch_screen()) {
            "Drag across the top to tear it open, or tap it."
        } else {
            "Drag across the top to tear it open, or press Space."
        };
        let hint = centered(hint, theme::body(14.0), theme::INK_DIM, area.width() * 0.9);
        let below = pos2(area.center().x, rest.bottom() + 18.0);
        let hint = painter.layout_job(hint);
        painter.set_opacity(arrival * (1.0 - tear));
        painter.galley(below, hint, theme::INK_DIM);
        if tear >= 1.0 {
            return Fate::Torn(at_rest);
        }

        let middle = pos2(area.center().x, rest.bottom() + 66.0);
        let place = Rect::from_center_size(middle, vec2(140.0, 38.0));
        let layout = Layout::top_down(Align::Center);
        let builder = UiBuilder::new().max_rect(place).layout(layout);
        let back = ui.scope_builder(builder, |ui| {
            ui.set_opacity(arrival * (1.0 - tear));
            has_way_back && way_back(ui)
        });
        if back.inner {
            return Fate::PutBack;
        }
        Fate::Held
    }

    fn opened(&mut self, ui: &mut Ui, mut opened: Box<Opened>, time: f64, seconds: f32) -> Stage {
        let area = ui.max_rect();
        let painter = free_painter(ui);
        let product = opened.product;
        let table = Table {
            product: &self.catalog[product],
            places: &self.places[&product],
            images: &self.images,
            prices: &self.prices,
            room: self.room(ui.ctx(), time),
            area,
            time,
            seconds,
        };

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
            let cards = on_the_way(age, pack, opened.spread.in_hand(area));
            opened.spread.carry(cards, seconds);
            wrappers = self.wrapper(product, pack, opened.from_right).map(|torn| {
                let mut leaving = torn;
                leaving.pulled = pulled_out(age);
                leaving.pose = around(cards, leaving.pulled, opened.from_right);
                (leaving, torn)
            });
            true
        } else {
            opened.spread.glide(area, seconds)
        };
        // The cards come out between the back of the pack and its front. After that all of it is
        // in front, on a phone also of the text below the cards.
        let holding = wrappers.filter(|(leaving, _)| leaving.pulled < wrapper::CARDS_OUT);
        if let Some((leaving, _)) = holding {
            leaving.paint_mouth(&painter, &table.room);
        }
        opened.spread.paint(&painter, table);

        let mut retry = false;
        let mut wish = None;
        let ready = theme::progress(time, opened.since + CARDS_OUT_SECONDS, 0.25);
        if ready > 0.0 {
            ui.set_opacity(ready);
            wish = opened.spread.controls(ui, table, &mut retry);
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
            Some(Wish::Odds(pull)) => {
                self.odds = Some((product, Some(pull)));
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

        let side = side_margin(ui.max_rect()) as i8;
        let edge = Frame::NONE.inner_margin(eframe::egui::Margin::symmetric(side, 10));
        Panel::top("header")
            .frame(edge)
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui));
        Panel::bottom("footer")
            .frame(edge)
            .show_separator_line(false)
            .show(ui, footer);
        CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            match std::mem::replace(&mut self.stage, Stage::Shelf) {
                Stage::Shelf => self.shelf(ui, time),
                Stage::Sealed(mut sealed) => {
                    let fate = self.sealed(ui, &mut sealed, time, seconds);
                    self.sound
                        .tear(sealed.tear.min(1.0), sealed.speed, sealed.from_right);
                    self.stage = match fate {
                        Fate::Held => Stage::Sealed(sealed),
                        Fate::PutBack => Stage::Shelf,
                        Fate::Torn(rest) => {
                            self.sound.play(Noise::TornOff);
                            Stage::Opened(Box::new(Opened {
                                product: sealed.product,
                                spread: Spread::new(
                                    &self.catalog[sealed.product],
                                    &self.places[&sealed.product],
                                    sealed.pulls,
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
                Stage::Opened(opened) => self.stage = self.opened(ui, opened, time, seconds),
            }
        });

        if let Some((product, pull)) = self.odds {
            let question = Question {
                product: &self.catalog[product],
                places: known(&mut self.places, &self.catalog, product),
                pull,
            };
            if !odds::window(ui.ctx(), &question) {
                self.odds = None;
            }
        }
    }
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

/// How far text stays away from the sides of the window.
fn side_margin(area: Rect) -> f32 {
    (area.width() * 0.03).clamp(12.0, 32.0)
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

fn footer(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
    let small = |text: &str| RichText::new(text).size(11.0).color(theme::INK_DIM);
    ui.horizontal_wrapped(|ui| {
        ui.label(small(FAN_CONTENT));
        ui.label(small(SCRYFALL));
        let policy = "https://company.wizards.com/en/legal/fancontentpolicy";
        for (name, url) in [
            ("Fan Content Policy", policy),
            ("Scryfall", "https://scryfall.com"),
        ] {
            let link = Hyperlink::from_label_and_url(small(name).underline(), url);
            // In the same tab, the pack on the table would be gone.
            ui.add(link.open_in_new_tab(true));
        }
    });
}

/// The name of the game over a torn line, which leads home. Returns whether it was pressed.
fn logo(ui: &mut Ui) -> bool {
    let name = RichText::new("mishrip")
        .font(theme::serif(23.0))
        .color(theme::INK);
    let response = ui.add(Label::new(name).sense(Sense::click()));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "mishrip, all packs"));
    // It tears a bit further under the mouse.
    let active = response.hovered() || response.has_focus();
    let torn = ui.ctx().animate_bool_with_time(response.id, active, 0.15);
    let mark = response.rect;
    let points = (0..=14)
        .map(|i| {
            let along = i as f32 / 14.0;
            let ragged = theme::jitter(i + 3) * (1.8 + 1.2 * torn);
            let y = mark.bottom() + 1.0 + ragged + 3.0 * torn * along * along;
            pos2(mark.left() + mark.width() * along, y)
        })
        .collect();
    let line = Stroke::new(1.5 + 0.7 * torn, theme::BLADE);
    ui.painter().add(Shape::line(points, line));
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use eframe::egui::{
        Color32, ColorImage, Event, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand,
        SafeAreaInsets, Shape, TouchPhase, Vec2, accesskit::Role,
    };
    use eframe::epaint::MarginF32;
    use egui_kittest::{
        Harness,
        kittest::{By, NodeT as _, Queryable as _},
    };
    use mishrip_core::ImageRef;

    use super::*;
    use crate::images::Done;
    use crate::spread::number_on_card;

    type Game = Harness<'static, Option<Mishrip>>;

    fn grey(_: ImageRef, done: Done) {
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
                        };
                        *app = Some(Mishrip::with(outside, ui.ctx(), None, Some(4)));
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
            let last = game.state().as_ref().unwrap().catalog.len() - 1;
            let last = game.get_all_by_label("Open").nth(last).unwrap();
            last.scroll_to_me();
            wait(&mut game, 1.0);
            let buttons = game.get_all_by_label("Open");
            buttons.last().unwrap().click();
            wait(&mut game, 0.6);
            assert!(is_sealed(&game), "at {size}");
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
                game.get_all_by_label("Open")
                    .nth(20)
                    .unwrap()
                    .scroll_to_me();
                wait(&mut game, 1.0);
                let before = shelf(&game);
                let label = labels().nth(20).unwrap();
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
            let mut game = game(SIZES[0], grey);
            assert!(is_on_shelf(&game));
            click(&mut game, "Odds");
            assert!(!is_on_shelf(&game), "the odds are open");
            press(&mut game, key);
            assert!(is_on_shelf(&game));

            click(&mut game, "Open");
            press(&mut game, key);
            assert!(is_on_shelf(&game), "a closed pack has been put back");

            click(&mut game, "Open");
            tear(&mut game, 1.0);
            click(&mut game, "Odds of this card");
            press(&mut game, key);
            assert_eq!(progress(&game), Some((1, Some(0))), "only the odds close");
            press(&mut game, key);
            assert_eq!(progress(&game), Some((15, None)), "all cards are out");
            press(&mut game, key);
            assert!(is_on_shelf(&game));
        }
    }

    #[test]
    fn a_window_keeps_keys_from_the_game_below() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        click(&mut game, "Open");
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
            click(&mut game, "Open");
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
        game.get_by_label("Limited Edition Alpha Booster Pack")
            .focus();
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
        click(&mut game, "Open");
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
        click(&mut game, "Open");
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
        click(&mut game, "Open");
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
        click(&mut game, "Open");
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
        click(&mut game, "Open");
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
        click(&mut game, "Open");
        tear(&mut game, 1.0);
        ONLINE.store(true, Ordering::Relaxed);
        click(&mut game, "Try again");
        assert!(game.query_by_label("Try again").is_none());
    }

    #[test]
    fn a_failed_download_leaves_all_buttons_free() {
        for size in SIZES {
            let mut game = game(size, |_, done| done(Box::new(|| Err("offline".to_owned()))));
            click(&mut game, "Open");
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
            for (decade, _) in decades.into_iter().rev() {
                let names = [format!("{decade}s"), format!("’{:02}s", decade % 100)];
                let button = names.iter().find_map(|name| game.query_by_label(name));
                let button = button.expect("there is a button for each decade");
                assert!(window.contains_rect(button.rect()), "{decade} at {size}");
                button.click();
                wait(&mut game, 1.0);
                let heading = game.get_by_label(&format!("The {decade}s")).rect();
                assert!(window.contains_rect(heading), "{decade} at {size}");
            }
        }
    }

    fn labels() -> impl DoubleEndedIterator<Item = String> {
        let label = |product: Product| format!("{} {}", product.set, product.kind);
        catalog().into_iter().map(label)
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
    fn the_buttons_of_a_row_line_up() {
        let names = catalog().into_iter().map(|product| product.set);
        let longest = names.max_by_key(String::len).unwrap();
        let mut on_two_lines = 0;
        for width in (400..1500).step_by(50) {
            let game = game(vec2(width as f32, 820.0), grey);
            let packs = labels().map(|label| game.get_by_label(&label).rect().top());
            let buttons = game
                .get_all_by_label("Open")
                .map(|button| button.rect().top());
            let packs: Vec<(f32, f32)> = packs.zip(buttons).collect();
            assert_eq!(packs.len(), catalog().len());
            for pair in packs.windows(2).filter(|pair| pair[0].0 == pair[1].0) {
                assert!((pair[0].1 - pair[1].1).abs() < 0.5, "{pair:?} at {width}");
            }
            let names = [longest.clone(), longest.replace(": ", ":\n")];
            // The Lord of the Rings has two boosters.
            let mut found = names.iter().flat_map(|name| game.query_all_by_label(name));
            let name = found.next();
            let height = name.expect("it is on the shelf").rect().height();
            on_two_lines += usize::from(height > 30.0);
        }
        assert!(on_two_lines > 0, "{longest} never took two lines");
    }

    #[test]
    fn nothing_overlaps_on_the_shelf() {
        for size in SIZES {
            let game = game(size, grey);
            let packs = labels().map(|label| game.get_by_label(&label).rect());
            let buttons = ["Open", "Odds"].map(|label| game.get_all_by_label(label));
            let buttons = buttons.into_iter().flatten().map(|button| button.rect());
            let things: Vec<Rect> = packs.chain(buttons).collect();
            assert_eq!(things.len(), 3 * catalog().len());
            for (i, one) in things.iter().enumerate() {
                for other in &things[i + 1..] {
                    assert!(!one.intersects(*other), "{one:?} and {other:?} on {size:?}");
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
                rect.fill == Color32::from_black_alpha(100) && seen == screen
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
        for decade in ["’10s", "’90s"] {
            flick(&mut game, 200.0);
            wait(&mut game, 0.2);
            game.get_by_label(decade).click();
            wait(&mut game, 2.0);
            let title = format!(
                "The {}{}",
                if decade == "’90s" { "19" } else { "20" },
                &decade["’".len()..]
            );
            let heading = game.get_by_label(&title).rect();
            assert!(window.contains_rect(heading), "{title} is at {heading}");
        }
    }

    #[test]
    fn the_tab_key_reaches_packs_further_down() {
        let mut game = game(vec2(1000.0, 760.0), grey);
        let last = labels().next_back().unwrap();
        // The logo, the decades, the loudspeaker and the two links come first, and every pack has
        // two buttons.
        let decades = game.state().as_ref().unwrap().groups().len();
        for _ in 0..decades + 4 + 3 * (catalog().len() - 1) + 1 {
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
                "Show the whole pack",
                "Turn over",
                "Other packs",
                "Try again",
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
        let centered = |game: &Game, first: &str, last: &str| {
            let rect = |label| game.get_all_by_label(label).last().unwrap().rect();
            let row = rect(first) | rect(last);
            let off = row.center().x - size.x / 2.0;
            assert!(size.x > 640.0 || off.abs() < 3.0, "{first} is {off} off");
        };
        for (i, product) in catalog().iter().enumerate() {
            let anywhere = Pose::new(Pos2::ZERO, 100.0);
            game.state_mut().as_mut().unwrap().pick(i, anywhere, 0.0);
            wait(&mut game, 0.6);
            on_screen(&game, "Tear the pack open");
            click(&mut game, "Odds");
            on_screen(&game, "Close");
            click(&mut game, "Close");
            tear(&mut game, 1.0);
            on_screen(&game, "Next card");
            click(&mut game, "Next card");
            assert_eq!(progress(&game), Some((2, Some(1))), "{}", product.id);
            centered(&game, "Next card", "Other packs");
            while game.query_by_label("Next card").is_some() {
                nothing_is_covered(&game, size);
                press(&mut game, Key::ArrowRight);
            }
            nothing_is_covered(&game, size);
            centered(&game, "Show the whole pack", "Other packs");
            click(&mut game, "Show the whole pack");
            on_screen(&game, "Open another");
            centered(&game, "Open another", "Other packs");
            // Both the header and the row below the cards have one.
            click(&mut game, "Other packs");
            assert!(progress(&game).is_none());
        }
    }
}
