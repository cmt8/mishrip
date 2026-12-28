//! The cards of an opened pack: looked at one by one, then spread out on the mat.

use std::ops::Range;

use eframe::egui::{
    Align, Align2, Button, Color32, CornerRadius, CursorIcon, Event, FontId, Grid, Id, Key, Layout,
    Painter, PointerButton, Pos2, Rect, Response, RichText, Sense, Shadow, Shape, Stroke,
    StrokeKind, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use mishrip_core::{Card, Finish, Place, Product, Pull, Rarity};

use crate::card::{ASPECT, Body, CardView, Pose, TALLEST, leaning};
use crate::images::{Images, Picture};
use crate::odds::{self, Question};
use crate::prices::{Price, Prices, Sum, Worth};
use crate::scene::{Glow, Room};
use crate::signs::{self, Mark};
use crate::sound::Noise;
use crate::theme;

pub struct Spread {
    pulls: Vec<Pull>,
    /// What was to be expected of each of them before the pack was opened.
    places: Vec<Place>,
    /// Which of them are rare, or better. Collectors look for misprints as well.
    rare: Vec<bool>,
    /// Which of them are among the scarcest of the set.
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
    /// When each of them turned up. That is still to come for those in the pile.
    turned_up: Vec<f64>,
    /// When the pack was last spread out.
    put_down_at: f64,
    /// What has just happened, for the ears.
    noises: Vec<Noise>,
    /// The cards that turned up last, until it is heard how good they are.
    unheard: Option<Range<usize>>,
}

/// How many different pieces of foil there are.
const CUTS: usize = 251;

/// No card for less than this, in cents, is a great find.
const SMALL_CHANGE: u64 = 2_000;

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
    /// To see the odds of one of the cards.
    Odds(Pull),
}

/// Everything needed to show the pack.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub product: &'a Product,
    pub places: &'a mishrip_core::Places,
    pub images: &'a Images,
    pub prices: &'a Prices,
    pub room: Room<'a>,
    pub area: Rect,
    pub time: f64,
    /// Since the last frame.
    pub seconds: f32,
}

impl Table<'_> {
    fn card(&self, pull: &Pull) -> &Card {
        &self.product.cards[pull.card]
    }

    fn worth(&self, pull: &Pull) -> Worth {
        let image = &self.card(pull).image;
        match image.flaw {
            // Scryfall only knows what the card is worth without its flaw.
            Some(_) => Worth::Unpriced,
            None => self.prices.get(&image.id, pull.finish),
        }
    }

    fn price(&self, pull: &Pull) -> Option<Price> {
        match self.worth(pull) {
            Worth::Price(price) => Some(price),
            _ => None,
        }
    }

    /// What some of the cards are worth together, or nothing if none of them has a price.
    fn sum(&self, pulls: &[Pull]) -> Option<Sum> {
        let mut sum = Sum::default();
        for price in pulls.iter().filter_map(|pull| self.price(pull)) {
            sum += price;
        }
        (sum != Sum::default()).then_some(sum)
    }

    fn question(&self, pull: &Pull) -> Question<'_> {
        Question {
            product: self.product,
            places: self.places,
            pull: Some(*pull),
        }
    }
}

/// Whether a card is a great find: a rare one that alone is worth more than the whole pack `cost`.
/// If nobody knows its price, it has to be one of the scarcest of the set.
fn is_treasure(worth: Worth, cost: u64, rare: bool, scarce: bool) -> bool {
    match worth {
        Worth::Price(price) => {
            (rare || scarce) && price.cents() >= SMALL_CHANGE && price.cents() > cost
        }
        Worth::Unpriced | Worth::Unknown => scarce,
        Worth::Asking => false,
    }
}

impl Spread {
    /// Starts with all cards in one pile at `pose`, inside the pack. The front of the first one
    /// is there to be seen at `time`.
    pub fn new(
        product: &Product,
        places: &mishrip_core::Places,
        pulls: Vec<Pull>,
        pose: Pose,
        time: f64,
    ) -> Self {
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
        let rare = pulls.iter().map(|pull| {
            let card = &product.cards[pull.card];
            card.rarity >= Rarity::Rare || card.image.flaw.is_some()
        });
        let mut turned_up = vec![f64::INFINITY; pulls.len()];
        turned_up[0] = time;
        Self {
            places: places.of(&pulls),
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
            turned_up,
            put_down_at: time,
            noises: Vec::new(),
            unheard: Some(0..1),
        }
    }

    fn is_treasure(&self, table: Table<'_>, i: usize) -> bool {
        let worth = table.worth(&self.pulls[i]);
        is_treasure(worth, table.product.cost(), self.rare[i], self.scarce[i])
    }

    /// What there is to hear since the last call.
    pub fn noises(&mut self, table: Table<'_>) -> Vec<Noise> {
        let turned_up = &self.turned_up;
        let unheard = self
            .unheard
            .take_if(|cards| table.time >= turned_up[cards.start]);
        if let Some(mut cards) = unheard {
            // Nobody needs to hear that there is a rare card in a whole pack.
            let rare = !self.finished && self.rare[cards.start];
            if cards.any(|i| self.is_treasure(table, i)) {
                self.noises.push(Noise::Treasure);
            } else if rare {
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
            self.turned_up[i + 1] = time + 0.06;
            self.unheard = Some(i + 1..self.seen);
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
        let count = self.cards.len();
        self.noises.push(match count - self.dealt_from {
            0 => Noise::Slide,
            dealt => Noise::Deal(dealt),
        });
        self.put_down_at = time;
        let new = self.seen..count;
        let dealt_at = self.dealt_at();
        self.turned_up[new.clone()].fill(dealt_at);
        self.unheard = Some(new).filter(|new| !new.is_empty());
        self.seen = count;
        self.finished = true;
    }

    /// One step back, from a card to the whole pack. Returns whether there was a card.
    pub fn go_back(&mut self, time: f64) -> bool {
        let held = self.focus.is_some();
        if held {
            self.put_down(time);
        }
        held
    }

    /// From 0 to 1 once all cards have been spread out and lie there.
    fn lying(&self, time: f64) -> f32 {
        theme::progress(time, self.dealt_at(), 0.2)
    }

    /// When the last card that was dealt out lands on the mat.
    fn dealt_at(&self) -> f64 {
        let dealing = DEAL_SECONDS * (self.cards.len() - self.dealt_from) as f32;
        self.put_down_at + f64::from(dealing) + 0.25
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
            let shown = theme::progress(table.time, self.opened_at + 0.6, 0.4);
            self.paint_row(painter, &places.strip, shown);
        }
        if self.focus.is_none() {
            // In a whole pack only the great finds shine, from below all other cards.
            let lying = (0..self.seen).filter(|&i| !self.cards[i].is_waiting());
            for i in lying.filter(|&i| self.is_treasure(table, i)) {
                CardView {
                    shadow: 0.0,
                    glow: self.glow(painter, table, i),
                    ..self.view(table, i)
                }
                .paint(painter, &table.room, &self.cards[i]);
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
            self.paint_captions(painter, table, &places);
        }
    }

    /// Where the cards are going to lie. Above that are signs for the places that are worth
    /// waiting for, which stay when the cards are there.
    fn paint_row(&self, painter: &Painter, row: &[Rect], shown: f32) {
        for (i, place) in self.places.iter().enumerate() {
            let (card, free) = (row[i], uncovered(row, i));
            let mark = Mark::of(*place);
            let line = match mark {
                Some(mark) => Stroke::new(1.5, mark.colour().gamma_multiply(0.75 * shown)),
                None => Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(0.22 * shown)),
            };
            if mark == Some(Mark::Hit) {
                let glow = Shadow {
                    offset: [0, 0],
                    blur: 22,
                    spread: 2,
                    color: theme::HIT.gamma_multiply(0.34 * shown),
                };
                painter.add(glow.as_shape(free, CornerRadius::same(4)));
            }
            let edge = painter.with_clip_rect(free.expand(1.0));
            edge.rect_stroke(card, CornerRadius::same(4), line, StrokeKind::Inside);
            let Some(mark) = mark else { continue };

            let colour = mark.colour().gamma_multiply(shown);
            if i >= self.seen {
                let size = (0.6 * free.width()).min(0.34 * free.height());
                let faint = colour.gamma_multiply(0.4);
                signs::paint(
                    painter,
                    mark.sign(),
                    theme::body(size),
                    free.center(),
                    faint,
                );
            }
            let bar = Rect::from_min_max(
                pos2(free.left() + 1.0, card.top() - 5.0),
                pos2(free.right() - 1.0, card.top() - 2.5),
            );
            painter.rect_filled(bar, CornerRadius::same(1), colour);
            let above = pos2(free.center().x, bar.top() - 9.0);
            let is_hit = mark == Mark::Hit;
            let sign = match free.width() > 60.0 {
                true => &format!("{} {}", mark.sign(), mark.word()),
                false => mark.sign(),
            };
            let size = if is_hit { 14.0 } else { 11.5 };
            signs::paint(painter, sign, theme::bold(size), above, colour);
        }
    }

    /// The names of the cards that lie on the mat, and what they are worth.
    fn paint_captions(&self, painter: &Painter, table: Table<'_>, places: &Places) {
        let lying = self.lying(table.time);
        let best = self.best_pull(table);
        // Prices may be a little wider than a card.
        let step = places.grid.get(1).map_or(0.0, Rect::left) - places.grid[0].left();
        let width = places.grid[0].width();
        let room = width.max(step - 4.0);
        for (i, pull) in self.pulls.iter().enumerate() {
            let card = table.card(pull);
            let pose = self.cards[i].pose;
            let below = pose.rect().center_bottom() + vec2(0.0, 7.0);
            // They show up once the card has arrived and no other flies over it.
            let way = places.grid[i].center().distance(pose.center) / pose.height;
            let mut painter = painter.clone();
            painter.multiply_opacity(lying * (1.0 - 3.0 * way).clamp(0.0, 1.0));
            let line = |text: String, font, colour, width: f32, down: f32| {
                let mut text = LayoutJob::simple_singleline(text, font, colour);
                text.wrap = TextWrapping::truncate_at_width(width);
                text.halign = Align::Center;
                let text = painter.layout_job(text);
                painter.galley(below + vec2(0.0, down), text, colour);
            };
            let price = match table.worth(pull) {
                Worth::Price(price) => price.to_string(),
                Worth::Asking => "…".to_owned(),
                Worth::Unpriced if is_unique(pull) => PRICELESS.to_owned(),
                Worth::Unknown | Worth::Unpriced => String::new(),
            };
            let colour = if best == Some(i) {
                theme::BLADE
            } else {
                theme::INK
            };
            let down = if !places.names {
                0.0
            } else {
                let name = match card.image.flaw {
                    // It is hard to tell from the plain card at this size.
                    Some(_) => format!("{} ({})", card.name, card.treatment.to_lowercase()),
                    None => card.name.clone(),
                };
                let colour = theme::rarity(card.rarity);
                line(name, theme::body(12.0), colour, width, 0.0);
                16.0
            };
            // Half a price would be misleading, so it rather gets smaller.
            let full = painter.layout_no_wrap(price.clone(), theme::bold(13.0), colour);
            let size = 13.0 * (room / full.size().x).clamp(0.7, 1.0);
            line(price, theme::bold(size), colour, room, down);
        }
    }

    /// Which card is worth the most.
    fn best_pull(&self, table: Table<'_>) -> Option<usize> {
        let values = self.pulls.iter().enumerate().filter_map(|(i, pull)| {
            let value = match table.worth(pull) {
                Worth::Price(price) => price.cents(),
                // Scryfall has no price for some numbered cards. They beat everything else, and
                // the fewer there are, the more so.
                Worth::Unpriced => u64::MAX - u64::from(pull.serial?.1),
                _ => return None,
            };
            Some((i, value))
        });
        values.max_by_key(|&(_, value)| value).map(|(i, _)| i)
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

    /// Light from under a good card, in beams when it is a great find. That one also gives off
    /// sparks, which are painted right away. All of it stays beneath the card.
    fn glow(&self, painter: &Painter, table: Table<'_>, i: usize) -> Option<Glow> {
        let pull = &self.pulls[i];
        let card = &table.product.cards[pull.card];
        let treasure = self.is_treasure(table, i);
        if !self.rare[i] && !treasure {
            return None;
        }
        let colour = match pull.finish {
            Finish::Silver | Finish::SilverScroll => Color32::from_rgb(0xdc, 0xe9, 0xf2),
            Finish::GoldStamped | Finish::Gold | Finish::GleamingGold => {
                theme::rarity(Rarity::Rare)
            }
            _ => theme::rarity(card.rarity),
        };
        let age = theme::progress(table.time, self.turned_up[i], GLOW_SECONDS);
        let burst = (1.0 - age).powi(2);
        if treasure && age > 0.0 && age < 1.0 {
            self.paint_sparks(painter, self.cards[i].pose, colour, age);
        }
        let lit = theme::progress(table.time, self.turned_up[i], 0.1);
        Some(Glow {
            colour,
            strength: lit * (0.20 + 0.9 * burst),
            reach: 0.13 + 0.33 * burst,
            beams: if treasure { 1.0 } else { 0.0 },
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
                self.describe(ui, &response, table, i, self.cards[i].pose.rect());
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
            let wish = self.spread_ui(ui, table, &places, retry);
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
            self.describe(ui, &thumbnail, table, i, place);
            let thumbnail = thumbnail.on_hover_cursor(CursorIcon::PointingHand);
            if let Some(lean) = over(&thumbnail, place).filter(|_| resting != Some(i)) {
                self.hovered = Some((i, lean));
            }
            if thumbnail.clicked() {
                self.look_at(i);
                self.noises.push(Noise::Flip);
            }
        }
        self.explain_row(ui, table, &places.strip);
        let hero = ui.interact(places.hero, id.with("hero"), Sense::click_and_drag());
        let place = self.cards[focus].pose.rect();
        self.describe(ui, &hero, table, focus, place);
        let hero = hero.on_hover_and_drag_cursor(CursorIcon::Grab);
        if let Some(lean) = over(&hero, places.hero) {
            self.hovered = Some((focus, lean));
        }
        self.turn_by_hand(ui, &hero, focus, table.seconds, held_up(&places));

        let action = self.details_ui(ui, table, &places, focus, retry);
        match action {
            Some(Action::Leave) => return Some(Wish::OtherPacks),
            Some(Action::Odds) => return Some(Wish::Odds(self.pulls[focus])),
            _ => {}
        }
        let put_down =
            action == Some(Action::PutDown) || (self.finished && (hero.clicked() || forward > 0));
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

    /// Says which slot a place in the row belongs to, while the mouse is there.
    fn explain_row(&self, ui: &Ui, table: Table<'_>, row: &[Rect]) {
        let id = ui.scope_id().with("row");
        for (i, (place, pull)) in self.places.iter().zip(&self.pulls).enumerate() {
            let free = uncovered(row, i);
            let above = free.top() - SIGNS_ABOVE;
            // Once a card is there, it belongs to the card, and only the sign is left.
            let hovered = match i < self.seen {
                true => Rect::from_x_y_ranges(free.x_range(), above..=free.top()),
                false => free.with_min_y(above),
            };
            let mark = Mark::of(*place);
            if pull.stray || (mark.is_none() && i < self.seen) {
                continue;
            }
            let response = ui.interact(hovered, id.with(i), Sense::hover());
            response.on_hover_ui(|ui| {
                ui.set_max_width(250.0);
                let slot = &table.product.slots[pull.slot].label;
                ui.label(RichText::new(slot).font(theme::bold(14.0)));
                if let Some(mark) = mark {
                    let sign = RichText::new(format!("{} {}", mark.sign(), mark.meaning(*place)));
                    ui.label(sign.size(13.0).color(mark.colour()));
                }
            });
        }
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
    fn describe(&self, ui: &Ui, response: &Response, table: Table<'_>, i: usize, place: Rect) {
        focus_ring(ui.painter(), response, place);
        let pull = &self.pulls[i];
        let card = table.card(pull);
        response.widget_info(|| {
            let mut label = format!("{}, {}", card.name, kind(card, pull.finish));
            if let Some(price) = table.price(pull) {
                label += &format!(", {price}");
            }
            if self.cards[i].shows_back() {
                label += ", lying on its face";
            }
            WidgetInfo::labeled(Role::Button, true, label)
        });
    }

    /// Name, printing and price of the card being looked at.
    fn details_ui(
        &self,
        ui: &mut Ui,
        table: Table<'_>,
        places: &Places,
        i: usize,
        retry: &mut bool,
    ) -> Option<Action> {
        let pull = &self.pulls[i];
        let card = table.card(pull);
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
            let mut kind = kind(card, pull.finish);
            let (name, name_font, kind_font) = if places.brief {
                // On a phone, there is one line for each.
                if let Some((number, run)) = pull.serial.filter(|_| !is_unique(pull)) {
                    let (first, _) = kind.split_once(", ").unwrap_or((&kind, ""));
                    kind = format!("{first}, number {number} of {run}");
                }
                let (name, width) = (front(card), places.details.width());
                let size = if places.compact { 20.0 } else { 27.0 };
                let name_font = fitting(ui, name, theme::serif, size, width);
                (
                    name,
                    name_font,
                    fitting(ui, &kind, theme::bold, 15.0, width),
                )
            } else {
                (&*card.name, theme::serif(27.0), theme::bold(15.0))
            };
            ui.label(RichText::new(name).font(name_font).color(theme::INK));
            let colour = theme::rarity(card.rarity);
            ui.label(RichText::new(kind).font(kind_font).color(colour));

            let so_far = table.sum(&self.pulls[..self.seen]);
            let missing = match table.images.get(&card.image, pull.finish) {
                Picture::Failed => Some("Scryfall did not send this picture."),
                _ if table.prices.has_failed() => Some("Scryfall did not send any prices."),
                _ => None,
            };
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
                ui.add_space(14.0);
                let (price, known, note) = price_tag(table, pull);
                let colour = if known { theme::INK } else { theme::INK_DIM };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(price).font(theme::bold(30.0)).color(colour));
                    self.odds_ui(ui, table, pull, &mut action);
                });
                ui.label(RichText::new(note).size(13.0).color(theme::INK_DIM));
                ui.add_space(12.0);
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
                        fact("Slot", &table.product.slots[pull.slot].label);
                        if let Some(sum) = so_far {
                            fact("Pack so far", &sum.to_string());
                        }
                    });
                ui.add_space(20.0);
            } else if missing.is_none() {
                // The sign stands next to the line, which is in the middle on a phone.
                let (price, known, _) = price_tag(table, pull);
                let colour = if known { theme::INK } else { theme::INK_DIM };
                let mut line = LayoutJob::default();
                let bold = TextFormat::simple(theme::bold(18.0), colour);
                line.append(&price, 0.0, bold);
                if let Some(sum) = so_far.filter(|_| i > 0) {
                    let dim = TextFormat::simple(theme::body(14.0), theme::INK_DIM);
                    line.append(&format!("pack so far {sum}"), 12.0, dim);
                }
                let line = ui.label(line).rect;
                let beside = pos2(line.right() + 20.0, line.center().y);
                let beside = Rect::from_center_size(beside, vec2(34.0, 34.0));
                let builder = UiBuilder::new().max_rect(beside);
                self.odds_ui(&mut ui.new_child(builder), table, pull, &mut action);
                ui.add_space(6.0);
            }

            if let Some(missing) = missing {
                let mut offer = |ui: &mut Ui, font| {
                    ui.label(RichText::new(missing).font(font).color(theme::INK_DIM));
                    *retry |= ui.button(TRY_AGAIN).clicked();
                };
                if places.brief {
                    // It has to do with the line where the price would be.
                    let button = width_of(ui, TRY_AGAIN, theme::body(15.0))
                        + 2.0 * ui.spacing().button_padding.x
                        + ui.spacing().item_spacing.x;
                    let room = places.details.width() - button;
                    let font = fitting(ui, missing, theme::body, 14.0, room);
                    let line = vec2(width_of(ui, missing, font.clone()) + button, 32.0);
                    let layout = Layout::left_to_right(Align::Center);
                    ui.allocate_ui_with_layout(line, layout, |ui| offer(ui, font));
                } else {
                    offer(ui, theme::body(15.0));
                    ui.add_space(6.0);
                }
            }
            self.buttons_ui(ui, card, places, i, &mut action);
            let knows = ui.data(|data| data.get_temp::<HasTurnedACard>(Id::NULL).is_some());
            if !places.brief && !knows {
                ui.add_space(10.0);
                let hint = "Drag the card to turn it. F turns it over.";
                ui.label(RichText::new(hint).color(theme::INK_DIM));
            }
        });
        action
    }

    /// The small "i" that tells the odds of a card.
    fn odds_ui(&self, ui: &mut Ui, table: Table<'_>, pull: &Pull, action: &mut Option<Action>) {
        let sign = signs::info(ui, "Odds of this card");
        odds::hint(&sign, || table.question(pull));
        if sign.clicked() {
            *action = Some(Action::Odds);
        }
    }

    /// The buttons below what is said about a card.
    fn buttons_ui(
        &self,
        ui: &mut Ui,
        card: &Card,
        places: &Places,
        i: usize,
        action: &mut Option<Action>,
    ) {
        let last = i + 1 == self.pulls.len();
        let whole = if places.compact {
            "Whole pack"
        } else {
            "Show the whole pack"
        };
        let row = |ui: &mut Ui, action: &mut Option<Action>| {
            // There is no room for this on a phone, but a flick does it as well.
            if card.double_faced && !places.compact && ui.button("Turn over").clicked() {
                *action = Some(Action::TurnOver);
            }
            if self.finished {
                if ui.button("Back to the pack").clicked() {
                    *action = Some(Action::PutDown);
                }
                return;
            }
            if !last && ui.add(primary("Next card")).clicked() {
                *action = Some(Action::Next);
            }
            let button = if last {
                primary(whole)
            } else {
                Button::new(whole)
            };
            let button = ui.add(button);
            button.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Show the whole pack"));
            if button.clicked() {
                *action = Some(Action::PutDown);
            }
        };
        if places.compact {
            // On a phone, the thumb is down here.
            let leave = (OTHER_PACKS, false);
            let labels: &[(&str, bool)] = match (self.finished, last) {
                (true, _) => &[("Back to the pack", false), leave],
                (false, true) => &[(whole, true), leave],
                (false, false) => &[("Next card", true), (whole, false), leave],
            };
            ui.spacing_mut().button_padding.x = 10.0;
            centered_row(ui, labels, |ui| {
                row(ui, action);
                if way_back(ui) {
                    *action = Some(Action::Leave);
                }
            });
        } else {
            ui.horizontal(|ui| row(ui, action));
            if !places.brief && way_back(ui) {
                *action = Some(Action::Leave);
            }
        }
    }

    /// The line above the spread and the buttons below it.
    fn spread_ui(
        &self,
        ui: &mut Ui,
        table: Table<'_>,
        places: &Places,
        retry: &mut bool,
    ) -> Option<Wish> {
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

        // As much of it as there is room for.
        let texts = [2, 1, 0].map(|detail| self.balance(table, detail));
        let mut texts = texts.map(|text| painter.layout_job(text)).into_iter();
        let text = texts.find(|text| text.size().x <= line.width());
        let text = text.unwrap_or_else(|| {
            let mut job = self.balance(table, 0);
            job.wrap = TextWrapping::truncate_at_width(line.width());
            painter.layout_job(job)
        });
        let place = align.align_size_within_rect(text.size(), line);
        painter.galley(place.min, text.clone(), theme::INK_DIM);
        let balance = ui.interact(place, ui.scope_id().with("balance"), Sense::hover());
        balance.widget_info(|| WidgetInfo::labeled(Role::Label, true, text.text()));

        let mut wish = None;
        let failed = table.prices.has_failed();
        let labels = [
            ("Open another", true),
            (OTHER_PACKS, false),
            (TRY_AGAIN, false),
        ];
        let labels = &labels[..if failed { 3 } else { 2 }];
        let builder = UiBuilder::new()
            .max_rect(places.buttons)
            .layout(Layout::top_down(Align::Center));
        ui.scope_builder(builder, |ui| {
            centered_row(ui, labels, |ui| {
                if ui.add(primary("Open another")).clicked() {
                    wish = Some(Wish::AnotherPack);
                }
                if way_back(ui) {
                    wish = Some(Wish::OtherPacks);
                }
                *retry |= failed && ui.button(TRY_AGAIN).clicked();
            });
        });
        wish
    }

    /// What the pack is worth, and what it cost. The more `detail`, from 0 to 2, the longer.
    fn balance(&self, table: Table<'_>, detail: usize) -> LayoutJob {
        let mut line = LayoutJob::default();
        let dim = TextFormat::simple(theme::body(14.0), theme::INK_DIM);
        let mut write = |text: &str, format: &TextFormat| line.append(text, 0.0, format.clone());
        let waiting = |pull: &Pull| table.worth(pull) == Worth::Asking;
        let Some(sum) = table.sum(&self.pulls) else {
            let text = match table.prices.has_failed() {
                true => "Scryfall did not send any prices.",
                false if self.pulls.iter().any(waiting) => "Asking Scryfall for the prices…",
                false => "Scryfall has no prices for these cards.",
            };
            write(text, &dim);
            return line;
        };
        let bold = |colour| TextFormat::simple(theme::bold(17.0), colour);
        let Product { price, .. } = table.product;
        let year = table.product.year();
        write("Worth ", &dim);
        write(&sum.to_string(), &bold(theme::INK));
        if detail == 2 {
            write(" today", &dim);
        }
        write(&format!(". It cost {price}"), &dim);
        if detail > 0 {
            write(&format!(" in {year}"), &dim);
        }
        write(".", &dim);
        if let Some(best) = self.best_pull(table).filter(|_| detail == 2) {
            let name = front(table.card(&self.pulls[best]));
            write(&format!("  Best pull: {name}"), &dim);
        }
        line
    }

    /// Whether light or text is still fading.
    pub fn is_fading(&self, time: f64) -> bool {
        let latest = self.turned_up[self.seen - 1];
        time - latest < GLOW_SECONDS || (self.focus.is_none() && self.lying(time) < 1.0)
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
    /// Back to the shelf.
    Leave,
    Odds,
}

/// Where things go in the space available.
struct Places {
    hero: Rect,
    details: Rect,
    strip: Vec<Rect>,
    title: Rect,
    grid: Vec<Rect>,
    /// The cards of the grid have their names below them.
    names: bool,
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
        let upper = upper.with_max_y(upper.bottom() - SIGNS_ABOVE);
        let compact = upper.width() < 640.0;
        let (hero, details) = if compact {
            let details_height = 138.0;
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
        let buttons = area.with_min_y(area.bottom() - 41.0);
        let middle = Rect::from_min_max(
            pos2(area.left(), title.bottom() + 12.0),
            pos2(area.right(), buttons.top() - 10.0),
        );
        // Under each card is its price, and where there is room also its name. A few letters of
        // that would not say much.
        let with_names = grid(middle, count, 40.0);
        let names = !compact && with_names[0].width() > 56.0;
        Self {
            hero,
            details,
            strip: row(strip, count),
            title,
            grid: match names {
                true => with_names,
                false => grid(middle, count, 24.0),
            },
            names,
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

/// How far above the row of cards its signs reach.
const SIGNS_ABOVE: f32 = 22.0;

/// The part of a card in a row that the next one does not cover.
fn uncovered(row: &[Rect], i: usize) -> Rect {
    let end = row.get(i + 1).map_or(f32::INFINITY, Rect::left);
    row[i].with_max_x(row[i].right().min(end))
}

/// Scryfall adds a star where one number stands for two cards, one of them only as a foil.
pub fn number_on_card(number: &str) -> &str {
    number.trim_end_matches('★')
}

/// Lays cards out in the number of columns that makes them largest, with room for a `caption`
/// below each.
fn grid(area: Rect, count: usize, caption: f32) -> Vec<Rect> {
    let gap = (area.width() * 0.014).clamp(7.0, 18.0);
    let height_with = |columns: usize| {
        let rows = count.div_ceil(columns) as f32;
        let across = (area.width() - gap * (columns - 1) as f32) / columns as f32;
        let down = (area.height() - gap * (rows - 1.0)) / rows - caption;
        down.min(across / ASPECT).max(10.0)
    };
    let columns = (1..=count.max(1))
        .max_by(|&a, &b| height_with(a).total_cmp(&height_with(b)))
        .unwrap_or(1);
    let height = height_with(columns);
    let size = vec2(height * ASPECT, height);
    let rows = count.div_ceil(columns);
    let total = rows as f32 * (height + caption) + (rows.max(1) - 1) as f32 * gap;
    let top = area.top() + ((area.height() - total) / 2.0).max(0.0);
    (0..count)
        .map(|i| {
            let (row, column) = (i / columns, i % columns);
            let in_row = columns.min(count - row * columns);
            let width = in_row as f32 * (size.x + gap) - gap;
            let x = area.center().x - width / 2.0 + column as f32 * (size.x + gap);
            let y = top + row as f32 * (height + caption + gap);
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

/// What the card is worth that nobody else has.
const PRICELESS: &str = "Priceless";

fn is_unique(pull: &Pull) -> bool {
    pull.serial.is_some_and(|(_, run)| run == 1)
}

/// The name on the front of a card that may have two.
fn front(card: &Card) -> &str {
    card.name.split(" // ").next().unwrap_or(&card.name)
}

/// A font in which a line fits into a width, smaller than the wished `size` if it has to be.
fn fitting(ui: &Ui, text: &str, font: fn(f32) -> FontId, size: f32, width: f32) -> FontId {
    font(size * (width / width_of(ui, text, font(size))).min(1.0))
}

fn width_of(ui: &Ui, text: &str, font: FontId) -> f32 {
    let line = ui.painter();
    let line = line.layout_no_wrap(text.to_owned(), font, theme::INK);
    line.size().x
}

/// What a card is worth in big letters, whether that is known, and a small line about it.
fn price_tag(table: Table<'_>, pull: &Pull) -> (String, bool, &'static str) {
    let without = |text: &str, note| (text.to_owned(), false, note);
    match table.worth(pull) {
        Worth::Price(price @ Price::Dollars(_)) => {
            (price.to_string(), true, "Market price today, from Scryfall")
        }
        Worth::Price(price @ Price::Euros(_)) => {
            let note = "Market price in Europe today, from Scryfall";
            (price.to_string(), true, note)
        }
        Worth::Asking => without("…", "Asking Scryfall for the price"),
        Worth::Unknown => without("No answer", "Scryfall did not send a price"),
        Worth::Unpriced if is_unique(pull) => {
            (PRICELESS.to_owned(), true, "There is only one in the world")
        }
        Worth::Unpriced => without("No price", "Scryfall has none for this version"),
    }
}

/// A row of buttons in the middle. egui has to be told beforehand how wide it is going to be, so
/// here are all labels, and whether a button is the main one, with bold letters.
fn centered_row(ui: &mut Ui, labels: &[(&str, bool)], buttons: impl FnOnce(&mut Ui)) {
    let width = |&(label, main): &(&str, bool)| {
        let font = if main { theme::bold } else { theme::body };
        width_of(ui, label, font(15.0)) + 2.0 * ui.spacing().button_padding.x
    };
    let gaps = ui.spacing().item_spacing.x * labels.len().saturating_sub(1) as f32;
    let size = vec2(labels.iter().map(width).sum::<f32>() + gaps, 38.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), buttons);
}

const OTHER_PACKS: &str = "‹ Other packs";
const TRY_AGAIN: &str = "Try again";

/// The button that leads back to the shelf. Returns whether it was pressed.
pub fn way_back(ui: &mut Ui) -> bool {
    let response = ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, fill, line) in [
            (&mut widgets.inactive, 0.10, 0.75),
            (&mut widgets.hovered, 0.24, 1.0),
            (&mut widgets.active, 0.34, 1.0),
        ] {
            state.weak_bg_fill = theme::BLADE.gamma_multiply(fill);
            state.bg_stroke = Stroke::new(1.5, theme::BLADE.gamma_multiply(line));
            state.fg_stroke = Stroke::new(1.0, theme::BLADE);
        }
        ui.button(OTHER_PACKS)
    });
    let response = response.inner;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Other packs"));
    response.clicked()
}

/// How often a key was just pressed. Holding it down counts once, and a button that is
/// selected by keyboard keeps its keys to itself. So does a window that lies on top.
pub fn presses(ui: &Ui, wanted: Key) -> usize {
    if ui.memory(|memory| memory.focused().is_some() || memory.top_modal_layer().is_some()) {
        return 0;
    }
    presses_anywhere(ui, wanted)
}

fn presses_anywhere(ui: &Ui, wanted: Key) -> usize {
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

/// Whether the player wants to go back: with a key, in the way that phones have for that, or with
/// the thumb on the side of the mouse.
pub fn wants_back(ui: &Ui) -> bool {
    let thumb = ui.input(|input| input.pointer.button_clicked(PointerButton::Extra1));
    let keys = [Key::Escape, Key::BrowserBack];
    thumb || keys.into_iter().any(|key| presses_anywhere(ui, key) > 0)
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
    use std::cmp::Ordering;

    use eframe::egui::Context;
    use rand::{SeedableRng as _, rngs::StdRng};

    use super::*;
    use crate::prices::Source;

    #[test]
    fn names_make_way_where_only_scraps_of_them_would_fit() {
        for (width, height, names) in [
            (1280.0, 640.0, true),
            // A phone upright, and on its side
            (360.0, 560.0, false),
            (740.0, 260.0, false),
        ] {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            assert_eq!(Places::new(area, 15).names, names, "{width} x {height}");
        }
    }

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

    #[test]
    fn a_great_find_is_worth_more_than_the_pack() {
        let price = |cents| Worth::Price(Price::Dollars(cents));
        // Every rare of Tempest is in one pack of 110, whether anybody wants it or not.
        assert!(!is_treasure(price(37), 295, true, true));
        assert!(!is_treasure(price(1_999), 295, true, true));
        assert!(is_treasure(price(35_400), 295, true, true));
        // The same price is a good deal in one pack and a bad one in another.
        assert!(is_treasure(price(3_000), 399, true, false));
        assert!(!is_treasure(price(3_000), 4_200, true, false));
        // Even the commons of Alpha are worth a lot, but there are eleven in every pack.
        assert!(!is_treasure(price(8_500), 245, false, false));
        // The one and only One Ring has no price.
        assert!(is_treasure(Worth::Unpriced, 4_200, true, true));
        assert!(is_treasure(Worth::Unknown, 295, true, true));
        assert!(!is_treasure(Worth::Unknown, 399, true, false));
        // Light can still come up when the price is there, but should not go out again.
        assert!(!is_treasure(Worth::Asking, 295, true, true));
    }

    /// What is heard of the rare cards while a pack is looked at, up to this card, and then
    /// spread out. Nobody knows any prices.
    fn heard(id: &str, up_to: usize) -> Vec<Noise> {
        const OFFLINE: Source = Source {
            ask: |_, done| done(Err("offline".to_owned())),
            read: || None,
            write: |_| {},
        };
        let catalog = mishrip_core::catalog();
        let product = catalog.iter().find(|product| product.id == id).unwrap();
        let places = product.places();
        let images = Images::new(Context::default(), |_, _| {});
        let mut prices = Prices::new(Context::default(), OFFLINE);
        prices.request(["any"].into_iter());
        prices.update(0.0);
        prices.update(0.0);
        assert!(prices.has_failed());

        let area = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let mut table = Table {
            product,
            places: &places,
            images: &images,
            prices: &prices,
            room: Room {
                scene: None,
                window: area,
                dot: 1.0,
                time: 0.0,
                hand: Pos2::ZERO,
                hand_light: 0.0,
            },
            area,
            time: 0.0,
            seconds: 0.1,
        };
        let pulls = product.open(&mut StdRng::seed_from_u64(61));
        let pose = Pose::new(area.center(), 400.0);
        let mut spread = Spread::new(product, &places, pulls, pose, table.time);
        let mut heard = Vec::new();
        for step in 1..40 {
            match step.cmp(&up_to) {
                Ordering::Less => spread.next(table.time),
                Ordering::Equal => spread.put_down(table.time),
                Ordering::Greater => {}
            }
            table.time += 0.1;
            heard.extend(spread.noises(table));
        }
        heard.retain(|noise| matches!(noise, Noise::Rare | Noise::Treasure));
        heard
    }

    #[test]
    fn bells_ring_once_however_a_great_find_turns_up() {
        // The last card of this pack is a Black Lotus.
        assert_eq!(heard("lea", 15), [Noise::Treasure]);
        assert_eq!(heard("lea", 14), [Noise::Treasure]);
        assert_eq!(heard("lea", 1), [Noise::Treasure]);
        // This one only has a rare that is easier to find.
        assert_eq!(heard("rtr", 16), [Noise::Rare]);
        assert_eq!(heard("rtr", 1), []);
    }
}
