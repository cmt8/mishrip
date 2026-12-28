//! The cards of an opened pack: looked at one by one, then spread out on the mat.

use eframe::egui::{
    Align, Align2, Button, Color32, CornerRadius, CursorIcon, Event, Grid, Id, Key, Layout,
    Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use mishrip_core::{Card, Finish, Product, Pull, Rarity};

use crate::card::{ASPECT, Body, CardView, Pose, TALLEST, leaning};
use crate::images::{Images, Picture};
use crate::odds::{one_in, percent};
use crate::scene::{Glow, Room};
use crate::sound::Noise;
use crate::theme;

pub struct Spread {
    pulls: Vec<Pull>,
    /// Which of them are rare, or better.
    rare: Vec<bool>,
    /// Which of them are something special.
    scarce: Vec<bool>,
    cards: Vec<Body>,
    /// The rest of the pack in the player's hand: all cards that wait for their turn.
    deck: Body,
    /// Where on the roll their foil was cut. In every pack it glitters in other places.
    cut: usize,
    /// How many cards have been revealed. The latest stays on the rest until the next one.
    seen: usize,
    /// The card held up for a close look. Without one, all cards are spread out.
    focus: Option<usize>,
    /// The card being put down, which passes over the others.
    leaving: Option<usize>,
    /// The card under the mouse, and how it leans there.
    hovered: Option<(usize, Vec2)>,
    hold: Option<Hold>,
    /// The whole pack has been spread out at least once.
    finished: bool,
    /// The first card that was still in the pile when the pack was last spread out.
    dealt_from: usize,
    opened_at: f64,
    /// When the latest card was revealed.
    revealed_at: f64,
    /// When the pack was last spread out.
    put_down_at: f64,
    /// What has just happened, for the ears.
    noises: Vec<Noise>,
    /// The good card that was revealed last has not been heard yet.
    unheard: bool,
}

/// How many different pieces of foil there are.
const CUTS: usize = 251;

/// Remembered from the first time on, as the player needs no hint after that.
#[derive(Clone, Copy)]
struct HasTurnedACard;

/// The player is turning the card that is held up.
#[derive(Clone, Copy)]
struct Hold {
    /// How it was tilted when that began.
    start: Vec2,
    /// How far the hand has moved since.
    drag: Vec2,
}

/// What the player asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    AnotherPack,
    OtherPacks,
}

/// Everything needed to show the pack.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub product: &'a Product,
    pub images: &'a Images,
    pub room: Room<'a>,
    pub area: Rect,
    pub time: f64,
    /// Since the last frame.
    pub seconds: f32,
}

impl Spread {
    /// Starts with all cards in one pile at `pose`, inside the pack. The front of the first one
    /// is there to be seen at `time`.
    pub fn new(product: &Product, pulls: Vec<Pull>, pose: Pose, time: f64) -> Self {
        let deck = Body::at(pose);
        let mut cards = vec![deck.clone(); pulls.len()];
        for card in &mut cards[1..] {
            card.wait(f32::INFINITY);
        }
        let cut = pulls
            .iter()
            .fold(7, |cut, pull| (31 * cut + pull.card) % CUTS);
        let scarce = product.scarce_cards();
        let scarce = pulls
            .iter()
            .map(|pull| scarce.contains(&(pull.card, pull.finish)));
        let rare = pulls
            .iter()
            .map(|pull| product.cards[pull.card].rarity >= Rarity::Rare);
        Self {
            rare: rare.collect(),
            scarce: scarce.collect(),
            dealt_from: cards.len(),
            cards,
            deck,
            cut,
            pulls,
            seen: 1,
            focus: Some(0),
            leaving: None,
            hovered: None,
            hold: None,
            finished: false,
            opened_at: time,
            revealed_at: time,
            put_down_at: time,
            noises: Vec::new(),
            unheard: true,
        }
    }

    /// What there is to hear since the last call.
    pub fn noises(&mut self, time: f64) -> Vec<Noise> {
        if self.unheard && time >= self.revealed_at {
            self.unheard = false;
            let i = self.seen - 1;
            if self.scarce[i] {
                self.noises.push(Noise::Scarce);
            } else if self.rare[i] {
                self.noises.push(Noise::Rare);
            }
        }
        std::mem::take(&mut self.noises)
    }

    /// On to the next card, or to the spread after the last one.
    fn next(&mut self, time: f64) {
        let Some(i) = self.focus else { return };
        if i + 1 == self.pulls.len() {
            return self.put_down(time);
        }
        self.look_at(i + 1);
        if i + 1 == self.seen {
            // It slides off the one below.
            self.cards[i].push(vec2(-1.6, 0.0), -0.9);
            self.cards[i + 1].wait(0.0);
            self.seen += 1;
            self.revealed_at = time + 0.06;
            self.unheard = true;
            self.noises.push(Noise::Slide);
        } else {
            self.noises.push(Noise::Flip);
        }
    }

    fn back(&mut self) {
        if let Some(i) = self.focus.filter(|&i| i > 0) {
            self.look_at(i - 1);
            self.noises.push(Noise::Flip);
        }
    }

    fn look_at(&mut self, i: usize) {
        self.lay_down();
        self.focus = Some(i);
    }

    /// Spreads out the whole pack.
    fn put_down(&mut self, time: f64) {
        self.dealt_from = self.left_on_deck().unwrap_or(self.seen);
        self.lay_down();
        // The rest is dealt out one after the other.
        for (order, card) in (1..).zip(&mut self.cards[self.dealt_from..]) {
            card.wait(DEAL_SECONDS * order as f32);
        }
        self.unheard = false;
        let dealt = self.dealt_from < self.cards.len();
        self.noises
            .push(if dealt { Noise::Deal } else { Noise::Slide });
        self.seen = self.pulls.len();
        self.finished = true;
        self.put_down_at = time;
    }

    /// From 0 to 1 once all cards have been spread out and lie there.
    fn lying(&self, time: f64) -> f32 {
        let dealing = DEAL_SECONDS * (self.cards.len() - self.dealt_from) as f32;
        theme::progress(time, self.put_down_at + f64::from(dealing) + 0.25, 0.2)
    }

    /// Lets go of the card that is held up, face up.
    fn lay_down(&mut self) {
        self.hold = None;
        self.leaving = self.focus.take();
        if let Some(i) = self.leaving {
            self.cards[i].face_up();
        }
    }

    /// Where the player holds the cards to look at them.
    pub fn in_hand(&self, area: Rect) -> Pose {
        held_up(&Places::new(area, self.pulls.len()))
    }

    /// Takes all of them along with a hand that is at `pose` now.
    pub fn carry(&mut self, pose: Pose, seconds: f32) {
        self.deck.carry(pose, seconds);
        for card in &mut self.cards {
            card.follow(&self.deck);
        }
    }

    /// The latest card, if it is still on top of the rest although the player holds up another.
    fn left_on_deck(&self) -> Option<usize> {
        let latest = self.seen - 1;
        let looks_back = self.focus.is_some_and(|i| i != latest);
        (looks_back && !self.finished).then_some(latest)
    }

    /// All cards from the bottom up, the way they lie on each other.
    pub fn stacked(&self) -> Vec<usize> {
        let count = self.cards.len();
        let resting = self.left_on_deck();
        // In the pile, each card lies on the next one, also while they are dealt out.
        let mut cards: Vec<usize> = if self.focus.is_some() {
            let pile = resting.unwrap_or(self.seen);
            (pile..count).rev().chain(0..pile).collect()
        } else {
            let pile = self.dealt_from;
            (0..pile).chain((pile..count).rev()).collect()
        };
        let hovered = self.hovered.map(|(i, _)| i);
        for raised in [self.focus, hovered, self.leaving].into_iter().flatten() {
            if resting != Some(raised) {
                cards.retain(|&i| i != raised);
                cards.push(raised);
            }
        }
        cards
    }

    /// Moves the cards towards where they belong. Returns whether any is still moving.
    pub fn glide(&mut self, area: Rect, seconds: f32) -> bool {
        let places = Places::new(area, self.pulls.len());
        let hovered = self.hovered;
        let lean_of = |i| hovered.and_then(|(at, lean)| (at == i).then_some(lean));
        let in_hand = Pose {
            tilt: self.focus.and_then(lean_of).unwrap_or_default(),
            ..held_up(&places)
        };
        // Only the card on top is turned around.
        let deck = match self.hold {
            Some(_) => held_up(&places),
            None => in_hand,
        };
        let mut moving = self.deck.glide(deck, seconds);
        let left_on_deck = self.left_on_deck();
        for (i, card) in self.cards.iter_mut().enumerate() {
            if card.is_waiting() {
                card.follow(&self.deck);
            }
            let held = self.focus == Some(i);
            let target = match self.focus {
                Some(_) if held => in_hand,
                Some(_) if left_on_deck == Some(i) => deck,
                focus => {
                    let places = focus.map_or(&places.grid, |_| &places.strip);
                    let pose = Pose::on(places[i]);
                    lean_of(i).map_or(pose, |lean| Pose {
                        height: pose.height * 1.06,
                        tilt: 1.4 * lean,
                        lift: 0.16,
                        ..pose
                    })
                }
            };
            if let Some(Hold { start, drag }) = self.hold.filter(|_| held) {
                card.hold(target, start, drag, seconds);
                moving = true;
            } else if card.glide(target, seconds) {
                moving = true;
            } else if self.leaving == Some(i) {
                self.leaving = None;
            }
        }
        moving
    }

    pub fn paint(&self, painter: &Painter, table: Table<'_>) {
        let places = Places::new(table.area, self.pulls.len());
        if self.focus.is_some() {
            let faint = 0.22 * theme::progress(table.time, self.opened_at + 0.6, 0.4);
            for slot in &places.strip {
                let line = Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(faint));
                let corners = CornerRadius::same(4);
                painter.rect_stroke(*slot, corners, line, StrokeKind::Inside);
            }
        }
        // Light comes out from under all that is in the player's hand.
        let mut glow = self.focus.and_then(|i| self.glow(painter, table, i));
        let resting = self.left_on_deck();
        let rest = self.cards.iter().filter(|card| card.is_waiting()).count();
        for i in self.stacked() {
            if !self.cards[i].is_waiting() {
                let on_the_rest = rest > 0 || resting.is_some_and(|below| below != i);
                CardView {
                    shadow: if on_the_rest { self.apart(i) } else { 1.0 },
                    glow: glow.take_if(|_| [self.focus, resting].contains(&Some(i))),
                    ..self.view(table, i)
                }
                .paint(painter, &table.room, &self.cards[i]);
            } else if i + rest == self.cards.len() {
                // Of those that wait, only the one on top can be seen.
                CardView {
                    count: rest,
                    under: usize::from(self.focus.is_some()) + usize::from(resting.is_some()),
                    shadow: theme::progress(table.time, self.opened_at, 0.4),
                    glow: glow.take(),
                    ..self.view(table, i)
                }
                .paint(painter, &table.room, &self.deck);
            }
        }
        if self.focus.is_none() {
            let lying = self.lying(table.time);
            for (i, pull) in self.pulls.iter().enumerate() {
                let card = &table.product.cards[pull.card];
                let pose = self.cards[i].pose;
                let below = pose.rect().center_bottom() + vec2(0.0, 7.0);
                // Its name shows up once it has arrived and no other flies over it.
                let way = places.grid[i].center().distance(pose.center) / pose.height;
                let mut painter = painter.clone();
                painter.multiply_opacity(lying * (1.0 - 3.0 * way).clamp(0.0, 1.0));
                let font = theme::body(12.0);
                let mut name = LayoutJob::simple_singleline(
                    card.name.clone(),
                    font,
                    theme::rarity(card.rarity),
                );
                name.wrap = TextWrapping::truncate_at_width(places.grid[i].width());
                name.halign = Align::Center;
                painter.galley(below, painter.layout_job(name), theme::INK);
            }
        }
    }

    /// How a card looks by itself on the mat.
    fn view<'a>(&self, table: Table<'a>, i: usize) -> CardView<'a> {
        let pull = &self.pulls[i];
        let card = &table.product.cards[pull.card];
        CardView {
            card,
            finish: pull.finish,
            front: table.images.get(&card.image, pull.finish),
            back: table.images.get(&card.back(), pull.finish),
            count: 1,
            under: 0,
            shadow: 1.0,
            glow: None,
            seed: ((self.cut + 17 * i) % CUTS) as f32,
        }
    }

    /// From 0 for a card that lies flat on the rest to 1 for one that has been taken off it.
    fn apart(&self, i: usize) -> f32 {
        let (card, deck) = (self.cards[i].pose, self.deck.pose);
        let way = card.center.distance(deck.center) / deck.height;
        let turned = card.tilt - deck.tilt;
        let turned = turned.x.sin().abs() + turned.y.sin().abs();
        (8.0 * way + 3.0 * turned).min(1.0)
    }

    /// Light from under a good card, in beams when it is a really scarce one. That one also
    /// gives off sparks, which are painted right away. All of it stays beneath the card.
    fn glow(&self, painter: &Painter, table: Table<'_>, i: usize) -> Option<Glow> {
        let pull = &self.pulls[i];
        let card = &table.product.cards[pull.card];
        let scarce = self.scarce[i];
        if !self.rare[i] && !scarce {
            return None;
        }
        let colour = match pull.finish {
            Finish::SilverScroll => Color32::from_rgb(0xdc, 0xe9, 0xf2),
            Finish::GoldStamped | Finish::Gold | Finish::GleamingGold => {
                theme::rarity(Rarity::Rare)
            }
            _ => theme::rarity(card.rarity),
        };
        let fresh = i + 1 == self.seen && !self.finished;
        let age = if fresh {
            theme::progress(table.time, self.revealed_at, GLOW_SECONDS)
        } else {
            1.0
        };
        let burst = (1.0 - age).powi(2);
        if scarce && age > 0.0 && age < 1.0 {
            self.paint_sparks(painter, self.cards[i].pose, colour, age);
        }
        let lit = if fresh {
            theme::progress(table.time, self.revealed_at, 0.1)
        } else {
            1.0
        };
        Some(Glow {
            colour,
            strength: lit * (0.20 + 0.9 * burst),
            reach: 0.13 + 0.33 * burst,
            beams: if scarce { 1.0 } else { 0.0 },
        })
    }

    fn paint_sparks(&self, painter: &Painter, pose: Pose, colour: Color32, age: f32) {
        let rect = pose.rect();
        for spark in 0..46 {
            let drift = theme::scatter(spark);
            let around = std::f32::consts::TAU * (spark as f32 + drift.x) / 46.0;
            let out = Vec2::angled(around);
            let start = rect.center() + 0.5 * out * rect.size();
            let speed = 0.10 + 0.22 * drift.x.abs();
            let gone = 1.0 - (1.0 - age).powi(3);
            let at = start + (out + drift * 0.5) * pose.height * speed * gone;
            let size = pose.height * (0.006 + 0.008 * drift.y.abs()) * (1.0 - age);
            let bright = colour.lerp_to_gamma(Color32::WHITE, drift.x.abs());
            painter.add(star(at.to_vec2(), size, bright));
        }
    }

    /// Everything that reacts to the player: the cards, keys, buttons and card details.
    pub fn controls(&mut self, ui: &mut Ui, table: Table<'_>, retry: &mut bool) -> Option<Wish> {
        let places = Places::new(table.area, self.pulls.len());
        let id = ui.scope_id().with("spread");
        let forward = presses(ui, Key::Space) + presses(ui, Key::Enter);
        let (left, right) = (presses(ui, Key::ArrowLeft), presses(ui, Key::ArrowRight));
        let escape = presses(ui, Key::Escape) > 0;
        let flips = presses(ui, Key::F);

        self.hovered = None;
        let mouse = ui.input(|input| input.pointer.hover_pos());
        let over = |response: &Response, place: Rect| {
            let mouse = mouse.filter(|_| response.hovered());
            mouse.map(|mouse| leaning(place, mouse))
        };
        let Some(focus) = self.focus else {
            let lying = self.lying(table.time);
            if lying == 0.0 {
                // The mouse should not pull cards out of the pile.
                return None;
            }
            ui.multiply_opacity(lying);
            for (i, &cell) in places.grid.iter().enumerate() {
                let response = ui.interact(cell, id.with(i), Sense::click());
                self.describe(ui, &response, table.product, i, self.cards[i].pose.rect());
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                if let Some(lean) = over(&response, cell) {
                    self.hovered = Some((i, lean));
                } else if response.has_focus() {
                    self.hovered = Some((i, Vec2::ZERO));
                }
                if response.clicked() {
                    self.look_at(i);
                    self.noises.push(Noise::Flip);
                }
            }
            let wish = self.spread_ui(ui, table, &places);
            let settled = table.time - self.put_down_at > PAUSE_SECONDS;
            return if forward > 0 && settled {
                Some(Wish::AnotherPack)
            } else {
                wish
            };
        };

        let resting = self.left_on_deck();
        for i in (0..self.seen).filter(|&i| i != focus) {
            let place = places.strip[i];
            let thumbnail = ui.interact(place, id.with(i), Sense::click());
            self.describe(ui, &thumbnail, table.product, i, place);
            let thumbnail = thumbnail.on_hover_cursor(CursorIcon::PointingHand);
            if let Some(lean) = over(&thumbnail, place).filter(|_| resting != Some(i)) {
                self.hovered = Some((i, lean));
            }
            if thumbnail.clicked() {
                self.look_at(i);
                self.noises.push(Noise::Flip);
            }
        }
        let hero = ui.interact(places.hero, id.with("hero"), Sense::click_and_drag());
        let place = self.cards[focus].pose.rect();
        self.describe(ui, &hero, table.product, focus, place);
        let hero = hero.on_hover_and_drag_cursor(CursorIcon::Grab);
        if let Some(lean) = over(&hero, places.hero) {
            self.hovered = Some((focus, lean));
        }
        self.turn_by_hand(ui, &hero, focus, table.seconds, held_up(&places));

        let action = self.details_ui(ui, table, &places, focus, retry);
        let put_down = escape
            || action == Some(Action::PutDown)
            || (self.finished && (hero.clicked() || forward > 0));
        let by_hand = hero.clicked() || action == Some(Action::Next);
        // A slow frame can bring several presses at once.
        let steps = forward + right + usize::from(by_hand);
        if put_down {
            self.put_down(table.time);
        } else if steps > 0 {
            (0..steps).for_each(|_| self.next(table.time));
        } else if left > 0 {
            (0..left).for_each(|_| self.back());
        } else if (flips + usize::from(action == Some(Action::TurnOver))) % 2 == 1 {
            self.cards[focus].turn_over();
            self.noises.push(Noise::Flip);
        }
        None
    }

    /// Lets the player drag the card around to look at it from all sides.
    fn turn_by_hand(&mut self, ui: &Ui, hero: &Response, i: usize, seconds: f32, target: Pose) {
        let card = &mut self.cards[i];
        if let Some(drag) = dragged_by(ui, hero) {
            let start = self.hold.map_or(card.pose.tilt, |hold| hold.start);
            self.hold = Some(Hold { start, drag });
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            ui.data_mut(|data| data.insert_temp(Id::NULL, HasTurnedACard));
        }
        if hero.drag_stopped()
            && let Some(Hold { start, drag }) = self.hold.take()
        {
            // A slow frame can end with most of the way still to go.
            card.hold(target, start, drag, seconds);
            card.let_go();
        }
    }

    /// Tells screen readers which card this is, and shows it is selected by keyboard.
    fn describe(&self, ui: &Ui, response: &Response, product: &Product, i: usize, place: Rect) {
        focus_ring(ui.painter(), response, place);
        let pull = &self.pulls[i];
        let card = &product.cards[pull.card];
        response.widget_info(|| {
            let mut label = format!("{}, {}", card.name, kind(card, pull.finish));
            if self.cards[i].shows_back() {
                label += ", lying on its face";
            }
            WidgetInfo::labeled(Role::Button, true, label)
        });
    }

    /// Name, printing and odds of the card being looked at.
    fn details_ui(
        &self,
        ui: &mut Ui,
        table: Table<'_>,
        places: &Places,
        i: usize,
        retry: &mut bool,
    ) -> Option<Action> {
        let pull = &self.pulls[i];
        let product = table.product;
        let card = &product.cards[pull.card];
        let slot = &product.slots[pull.slot];
        let align = if places.compact {
            Align::Center
        } else {
            Align::Min
        };
        let builder = UiBuilder::new()
            .max_rect(places.details)
            .layout(Layout::top_down(align));
        let mut action = None;
        ui.scope_builder(builder, |ui| {
            let size = if places.compact { 20.0 } else { 27.0 };
            ui.label(
                RichText::new(&card.name)
                    .font(theme::serif(size))
                    .color(theme::INK),
            );
            let colour = theme::rarity(card.rarity);
            ui.label(
                RichText::new(kind(card, pull.finish))
                    .font(theme::bold(15.0))
                    .color(colour),
            );

            let copies = product.copies_per_pack(pull.card, pull.finish);
            let mut odds = one_in(copies);
            if product.is_estimate(pull.card, pull.finish) {
                odds += " (estimate)";
            }
            if !places.brief {
                let mut printing = format!("{} {}", card.set, number_on_card(&card.number));
                if !card.language.is_empty() {
                    printing += &format!(" in {}", card.language);
                }
                // The Poison Counter does not say who drew it.
                if !card.artist.is_empty() {
                    printing += &format!(", art by {}", card.artist);
                }
                ui.label(RichText::new(printing).color(theme::INK_DIM));
                ui.add_space(18.0);
                let alike = product
                    .slot_odds(pull.slot)
                    .into_iter()
                    .find(|kind| {
                        kind.treatment == card.treatment
                            && kind.rarity == card.rarity
                            && kind.finish == pull.finish
                    })
                    .map_or(0.0, |kind| kind.chance);
                Grid::new("facts")
                    .num_columns(2)
                    .spacing(vec2(18.0, 7.0))
                    .show(ui, |ui| {
                        let mut fact = |label: &str, value: &str| {
                            ui.label(RichText::new(label).color(theme::INK_DIM));
                            ui.label(RichText::new(value).font(theme::bold(15.0)));
                            ui.end_row();
                        };
                        if let Some((number, run)) = pull.serial {
                            fact("Serial number", &format!("{number} of {run}"));
                        }
                        fact("This exact card", &odds);
                        fact("Slot", &slot.label);
                        fact("Its kind in this slot", &percent(alike));
                    });
                ui.add_space(20.0);
            } else {
                let serial = pull
                    .serial
                    .map(|(number, run)| format!(", number {number} of {run}"));
                let line = format!("This exact card: {odds}{}", serial.unwrap_or_default());
                ui.label(RichText::new(line).color(theme::INK_DIM));
                ui.add_space(6.0);
            }

            if matches!(table.images.get(&card.image, pull.finish), Picture::Failed) {
                ui.label(
                    RichText::new("Scryfall did not send this picture.").color(theme::INK_DIM),
                );
                *retry |= ui.button("Try again").clicked();
                ui.add_space(6.0);
            }
            let last = i + 1 == self.pulls.len();
            let buttons = |ui: &mut Ui| {
                // There is no room for this on a phone, but a flick does it as well.
                if card.double_faced && !places.compact && ui.button("Turn over").clicked() {
                    action = Some(Action::TurnOver);
                }
                if self.finished {
                    if ui.button("Back to the pack").clicked() {
                        action = Some(Action::PutDown);
                    }
                } else {
                    if !last && ui.add(primary("Next card")).clicked() {
                        action = Some(Action::Next);
                    }
                    let whole = "Show the whole pack";
                    let whole = if last {
                        primary(whole)
                    } else {
                        Button::new(whole)
                    };
                    if ui.add(whole).clicked() {
                        action = Some(Action::PutDown);
                    }
                }
            };
            if places.compact {
                // A centred row: egui needs to be told how wide it will be.
                let width = match (self.finished, last) {
                    (true, _) => 136.0,
                    (false, true) => 170.0,
                    (false, false) => 270.0,
                };
                let row = vec2(width, 38.0);
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), buttons);
            } else {
                ui.horizontal(buttons);
            }
            let knows = ui.data(|data| data.get_temp::<HasTurnedACard>(Id::NULL).is_some());
            if !places.brief && !knows {
                ui.add_space(10.0);
                let hint = "Drag the card to turn it. F turns it over.";
                ui.label(RichText::new(hint).color(theme::INK_DIM));
            }
        });
        action
    }

    /// The line above the spread and the buttons below it.
    fn spread_ui(&self, ui: &mut Ui, table: Table<'_>, places: &Places) -> Option<Wish> {
        let product = table.product;
        let painter = ui.painter();
        let (first, second) = places
            .title
            .split_top_bottom_at_y(places.title.top() + 34.0);
        let title = |size| {
            let font = theme::serif(size);
            painter.layout_no_wrap(product.set.clone(), font, theme::INK)
        };
        // Only the longest names on the smallest screens do not fit.
        let fits = (first.width() / title(20.0).size().x).min(1.0);
        let title = title(20.0 * fits);
        let left = first.left_center() - vec2(0.0, title.size().y / 2.0);
        let (line, align) = if places.compact {
            (second, Align2::LEFT_CENTER)
        } else {
            let beside = first.left() + title.size().x + 24.0;
            (first.with_min_x(beside), Align2::RIGHT_CENTER)
        };
        painter.galley(left, title, theme::INK);

        let scarcest = self
            .pulls
            .iter()
            .filter(|pull| product.cards[pull.card].rarity > Rarity::Extra)
            .min_by(|a, b| {
                let copies = |pull: &Pull| product.copies_per_pack(pull.card, pull.finish);
                copies(a).total_cmp(&copies(b))
            });
        if let Some(pull) = scarcest {
            let name = &product.cards[pull.card].name;
            let front = name.split(" // ").next().unwrap_or(name);
            let odds = one_in(product.copies_per_pack(pull.card, pull.finish));
            let about = if product.is_estimate(pull.card, pull.finish) {
                "about "
            } else {
                ""
            };
            let font = theme::body(14.0);
            let text = format!("Scarcest pull: {front}, {about}{odds}");
            let mut job = LayoutJob::simple_singleline(text, font, theme::INK_DIM);
            job.wrap = TextWrapping::truncate_at_width(line.width());
            let text = painter.layout_job(job);
            let place = align.align_size_within_rect(text.size(), line);
            painter.galley(place.min, text, theme::INK_DIM);
        }

        let mut wish = None;
        let builder = UiBuilder::new()
            .max_rect(places.buttons)
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(builder, |ui| {
            if ui.add(primary("Open another")).clicked() {
                wish = Some(Wish::AnotherPack);
            }
            if ui.button("Other packs").clicked() {
                wish = Some(Wish::OtherPacks);
            }
        });
        wish
    }

    /// Whether light or text is still fading.
    pub fn is_fading(&self, time: f64) -> bool {
        match self.focus {
            Some(_) => time - self.revealed_at < GLOW_SECONDS,
            None => self.lying(time) < 1.0,
        }
    }

    pub fn has_foils(&self) -> bool {
        let visible = &self.pulls[..self.seen];
        visible.iter().any(|pull| pull.finish != Finish::Nonfoil)
    }

    #[cfg(test)]
    pub fn progress(&self) -> (usize, Option<usize>) {
        (self.seen, self.focus)
    }

    #[cfg(test)]
    pub fn shows_back(&self) -> bool {
        self.focus.is_some_and(|i| self.cards[i].shows_back())
    }
}

/// How long a good card glows brightly after it is revealed.
const GLOW_SECONDS: f64 = 1.5;
/// How long after each other the cards leave the pile when it is spread out.
const DEAL_SECONDS: f32 = 0.03;
/// Hurrying through the cards should not throw away the pack before it has been seen whole.
const PAUSE_SECONDS: f64 = 0.7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Next,
    TurnOver,
    PutDown,
}

/// Where things go in the space available.
struct Places {
    hero: Rect,
    details: Rect,
    strip: Vec<Rect>,
    title: Rect,
    grid: Vec<Rect>,
    buttons: Rect,
    /// Details go under the card rather than beside it.
    compact: bool,
    /// There is only room for the most important details.
    brief: bool,
}

impl Places {
    fn new(area: Rect, count: usize) -> Self {
        let area = area.shrink2(vec2((area.width() * 0.03).clamp(10.0, 32.0), 10.0));

        let strip_height = (area.height() * 0.15).clamp(48.0, 150.0);
        let (upper, strip) = area.split_top_bottom_at_y(area.bottom() - strip_height);
        let upper = upper.with_max_y(upper.bottom() - 22.0);
        let compact = upper.width() < 640.0;
        let (hero, details) = if compact {
            let details_height = 128.0;
            let height =
                (upper.height() - details_height - 12.0).min(upper.width() * 0.92 / ASPECT);
            let height = height.max(80.0);
            let hero = Rect::from_min_size(
                pos2(upper.center().x - height * ASPECT / 2.0, upper.top()),
                vec2(height * ASPECT, height),
            );
            let details = Rect::from_min_max(pos2(upper.left(), hero.bottom() + 14.0), upper.max);
            (hero, details)
        } else {
            let gap = (upper.width() * 0.045).clamp(24.0, 56.0);
            let details_width = (upper.width() * 0.32).clamp(240.0, 330.0);
            let room = upper.width() - gap - details_width;
            let height = (upper.height() - 8.0).min(room / ASPECT).min(TALLEST);
            let width = height * ASPECT;
            // The pair sits in the middle together.
            let left = upper.center().x - (width + gap + details_width) / 2.0;
            let top = upper.center().y - height / 2.0;
            let hero = Rect::from_min_size(pos2(left, top), vec2(width, height));
            let details = Rect::from_min_max(
                pos2(hero.right() + gap, hero.top() + (height * 0.16).min(90.0)),
                pos2(hero.right() + gap + details_width, upper.bottom()),
            );
            (hero, details)
        };
        let brief = compact || details.height() < 340.0;

        // On a phone, the line about the scarcest card goes below the name of the set.
        let title = area.with_max_y(area.top() + if compact { 54.0 } else { 34.0 });
        let buttons_width = 238.0_f32.min(area.width());
        let buttons = Rect::from_center_size(
            pos2(area.center().x, area.bottom() - 22.0),
            vec2(buttons_width, 44.0),
        );
        let middle = Rect::from_min_max(
            pos2(area.left(), title.bottom() + 12.0),
            pos2(area.right(), buttons.top() - 10.0),
        );
        Self {
            hero,
            details,
            strip: row(strip, count),
            title,
            grid: grid(middle, count),
            buttons,
            compact,
            brief,
        }
    }
}

/// Lines cards up from left to right, overlapping them if there is not enough room.
fn row(area: Rect, count: usize) -> Vec<Rect> {
    let size = vec2(area.height() * ASPECT, area.height());
    let step = (size.x + 8.0).min((area.width() - size.x) / (count.max(2) - 1) as f32);
    let width = step * (count.max(1) - 1) as f32 + size.x;
    let start = pos2(area.center().x - width / 2.0, area.top());
    (0..count)
        .map(|i| Rect::from_min_size(start + vec2(step * i as f32, 0.0), size))
        .collect()
}

/// Scryfall adds a star where one number stands for two cards, one of them only as a foil.
pub fn number_on_card(number: &str) -> &str {
    number.trim_end_matches('★')
}

/// Lays cards out in the number of columns that makes them largest.
fn grid(area: Rect, count: usize) -> Vec<Rect> {
    const CAPTION: f32 = 24.0;
    let gap = (area.width() * 0.014).clamp(7.0, 18.0);
    let height_with = |columns: usize| {
        let rows = count.div_ceil(columns) as f32;
        let across = (area.width() - gap * (columns - 1) as f32) / columns as f32;
        let down = (area.height() - gap * (rows - 1.0)) / rows - CAPTION;
        down.min(across / ASPECT).max(10.0)
    };
    let columns = (1..=count.max(1))
        .max_by(|&a, &b| height_with(a).total_cmp(&height_with(b)))
        .unwrap_or(1);
    let height = height_with(columns);
    let size = vec2(height * ASPECT, height);
    let rows = count.div_ceil(columns);
    let total = rows as f32 * (height + CAPTION) + (rows.max(1) - 1) as f32 * gap;
    let top = area.top() + ((area.height() - total) / 2.0).max(0.0);
    (0..count)
        .map(|i| {
            let (row, column) = (i / columns, i % columns);
            let in_row = columns.min(count - row * columns);
            let width = in_row as f32 * (size.x + gap) - gap;
            let x = area.center().x - width / 2.0 + column as f32 * (size.x + gap);
            let y = top + row as f32 * (height + CAPTION + gap);
            Rect::from_min_size(pos2(x, y), size)
        })
        .collect()
}

/// Where a card is while the player looks at it.
fn held_up(places: &Places) -> Pose {
    Pose {
        lift: 0.10,
        ..Pose::on(places.hero)
    }
}

/// "Borderless mythic rare, traditional foil"
fn kind(card: &Card, finish: Finish) -> String {
    let mut words = crate::odds::kind(&card.treatment, card.rarity);
    words += ", ";
    words += &finish.label().to_lowercase();
    words
}

/// How often a key was just pressed. Holding it down counts once, and a button that is
/// selected by keyboard keeps its keys to itself.
pub fn presses(ui: &Ui, wanted: Key) -> usize {
    if ui.memory(|memory| memory.focused().is_some()) {
        return 0;
    }
    let is_press = |event: &&Event| match event {
        Event::Key {
            key,
            pressed,
            repeat,
            ..
        } => *key == wanted && *pressed && !*repeat,
        _ => false,
    };
    ui.input(|input| input.events.iter().filter(is_press).count())
}

/// How far something is being dragged, up to where it is let go. egui leaves out the last
/// stretch, which is most of a quick swipe when frames take long.
pub fn dragged_by(ui: &Ui, response: &Response) -> Option<Vec2> {
    let (origin, now) =
        ui.input(|input| (input.pointer.press_origin(), input.pointer.interact_pos()));
    if response.drag_started()
        && let Some(origin) = origin
    {
        ui.data_mut(|data| data.insert_temp(response.id, origin));
    }
    if !response.dragged() && !response.drag_stopped() {
        return None;
    }
    let start: Pos2 = ui.data(|data| data.get_temp(response.id))?;
    Some(now? - start)
}

/// Shows where the keyboard is, for things egui does not draw itself.
pub fn focus_ring(painter: &Painter, response: &Response, rect: Rect) {
    if response.has_focus() {
        let line = Stroke::new(2.0, theme::BLADE);
        painter.rect_stroke(
            rect.expand(4.0),
            CornerRadius::same(8),
            line,
            StrokeKind::Outside,
        );
    }
}

/// The one button on screen that matters most.
pub fn primary(text: &str) -> Button<'static> {
    let text = RichText::new(text)
        .font(theme::bold(15.0))
        .color(theme::MAT);
    Button::new(text).fill(theme::BLADE).stroke(Stroke::NONE)
}

fn star(at: Vec2, size: f32, colour: Color32) -> Shape {
    let points = (0..8)
        .map(|i| {
            let reach = if i % 2 == 0 { size } else { size * 0.32 };
            (at + Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * reach).to_pos2()
        })
        .collect();
    Shape::convex_polygon(points, colour, Stroke::NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_stay_on_screen_at_every_size() {
        for (width, height) in [
            (360.0, 560.0),
            (800.0, 480.0),
            (1280.0, 640.0),
            (2560.0, 1300.0),
        ] {
            let area = Rect::from_min_size(pos2(0.0, 50.0), vec2(width, height));
            for count in [8, 15, 16] {
                let places = Places::new(area, count);
                let cards = [places.hero]
                    .into_iter()
                    .chain(places.strip)
                    .chain(places.grid);
                for card in cards {
                    assert!(area.contains_rect(card), "{card:?} is outside {area:?}");
                    assert!(
                        (card.width() / card.height() - ASPECT).abs() < 1e-3,
                        "stretched"
                    );
                }
                assert!(area.contains_rect(places.details));
            }
        }
    }
}
