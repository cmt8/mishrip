//! The cards of an opened pack: looked at one by one, then spread out on the mat.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Event, Galley, Grid, Id, Key, Layout,
    Painter, PointerButton, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind,
    TextFormat, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use mishrip_core::{Card, Finish, Place, Product, Pull, Rarity};

use crate::buttons::{self, Action, FINGER, Icon, fitting, focus_ring};
use crate::card::{ASPECT, Body, CardView, Pose, TALLEST, leaning};
use crate::collection::{Collection, Entry};
use crate::images::{Images, Picture};
use crate::layout::{self, Screen};
use crate::odds::{self, Question};
use crate::prices::{Price, Prices, Sum, Worth};
use crate::scene::{Glow, Room};
use crate::signs::{self, Mark};
use crate::sound::Noise;
use crate::theme;

pub struct Spread {
    pulls: Vec<Pull>,
    /// The exact position promised on the wrapper in Oracle mode.
    foretold: Option<usize>,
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
    /// The place in the row that the player points at, and until when the words there are about it.
    asked: Option<(usize, f64)>,
    /// The whole pack has been spread out at least once.
    finished: bool,
    /// The first card that was still in the pile when the pack was last spread out.
    dealt_from: usize,
    opened_at: f64,
    /// When each of them turned up. That is still to come for those in the pile.
    turned_up: Vec<f64>,
    /// When the pack was last spread out, and how long it should lie there before another one can
    /// take its place.
    put_down_at: f64,
    pause: f64,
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
    /// How far the hand has moved since. Not at all while a finger only rests on the screen.
    drag: Vec2,
}

/// A finger that stays on the screen for longer than this holds it, and does not tap it. It is as long
/// as on Android. This only matters on a phone that feels how it is tilted.
const TAP_SECONDS: f64 = 0.4;

/// What the player asked for that is about more than the cards that lie here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    AnotherPack,
    OtherPacks,
    /// Back to all cards that the player has saved.
    Collection,
    /// To see the odds of one of the cards.
    Odds(Pull),
    /// To put a card into the collection, or to take it out again.
    Save(Pull),
}

/// Everything needed to show the pack.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub product: &'a Product,
    pub places: &'a mishrip_core::Places,
    pub images: &'a Images,
    pub prices: &'a Prices,
    pub collection: &'a Collection,
    /// What the pack was opened with, if it came from oracle mode.
    pub seed: Option<u64>,
    pub room: Room<'a>,
    pub screen: Screen,
    /// All that there is, from the header down.
    pub area: Rect,
    pub time: f64,
    /// Since the last frame.
    pub seconds: f32,
    /// How far a held card turns with the phone, if the phone can feel that.
    pub turned: Option<Vec2>,
    /// How much room a badge takes that is next to the icons in the corner.
    pub badge: f32,
}

impl Table<'_> {
    fn places(&self, count: usize) -> Places {
        let mut places = Places::new(self.area, count, self.screen);
        if self.screen == Screen::Low {
            places.title.max.x -= self.badge;
            places.details.max.x -= self.badge;
        }
        places
    }

    fn card(&self, pull: &Pull) -> &Card {
        &self.product.cards[pull.card]
    }

    fn worth(&self, pull: &Pull) -> Worth {
        worth_of(self.prices, self.card(pull), pull.finish)
    }

    fn is_saved(&self, pull: &Pull) -> bool {
        let entry = Entry::new(self.product, pull, self.seed);
        self.collection.has(&entry)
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

pub fn worth_of(prices: &Prices, card: &Card, finish: Finish) -> Worth {
    match card.image.flaw {
        // Scryfall only knows what the card is worth without its flaw.
        Some(_) => Worth::Unpriced,
        None => prices.get(&card.image.id, finish),
    }
}

/// What it says below a small card.
pub fn short_worth(worth: Worth, pull: &Pull) -> String {
    match worth {
        Worth::Price(price) => price.to_string(),
        Worth::Asking => "…".to_owned(),
        Worth::Unpriced if is_unique(pull) => PRICELESS.to_owned(),
        Worth::Unknown | Worth::Unpriced => String::new(),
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
        foretold: Option<usize>,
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
            foretold,
            seen: 1,
            focus: Some(0),
            leaving: None,
            hovered: None,
            hold: None,
            asked: None,
            finished: false,
            opened_at: time,
            turned_up,
            put_down_at: time,
            pause: 0.0,
            noises: Vec::new(),
            unheard: Some(0..1),
        }
    }

    /// A single card from the collection, which comes up from where it is at `pose`.
    pub fn alone(product: &Product, places: &mishrip_core::Places, pull: Pull, pose: Pose) -> Self {
        let mut spread = Self::new(product, places, vec![pull], None, pose, f64::NEG_INFINITY);
        spread.finished = true;
        spread.unheard = None;
        spread
    }

    /// Whether it is one from the collection. No pack has only one card.
    pub fn is_alone(&self) -> bool {
        self.pulls.len() == 1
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
        self.pause = match self.finished {
            true => DOUBLE_TAP_SECONDS,
            false => PAUSE_SECONDS,
        };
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

    /// From 0 to 1 once the whole pack has been there to be seen.
    fn settled(&self, time: f64) -> f32 {
        theme::progress(time, self.put_down_at + self.pause, 0.2)
    }

    /// Lets go of the card that is held up, face up.
    fn lay_down(&mut self) {
        self.hold = None;
        self.asked = None;
        self.leaving = self.focus.take();
        if let Some(i) = self.leaving {
            self.cards[i].face_up();
        }
    }

    /// Where the player holds the cards to look at them.
    pub fn in_hand(&self, area: Rect, screen: Screen) -> Pose {
        held_up(&Places::new(area, self.pulls.len(), screen))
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

    /// Whether the player is turning a card, or about to.
    pub fn is_held(&self) -> bool {
        self.hold.is_some()
    }

    /// Moves the cards towards where they belong, and the one in the hand along with a phone that
    /// has `turned` that far. Returns whether any is still moving.
    pub fn glide(
        &mut self,
        area: Rect,
        screen: Screen,
        seconds: f32,
        turned: Option<Vec2>,
    ) -> bool {
        let places = Places::new(area, self.pulls.len(), screen);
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
                Some(_) => lifted(places.row.cards[i], lean_of(i), IN_ROW),
                None => lifted(places.grid[i], lean_of(i), 1.06),
            };
            if let Some(Hold { start, drag }) = self.hold.filter(|_| held) {
                card.hold(target, start + turned.unwrap_or_default(), drag, seconds);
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
        let places = table.places(self.pulls.len());
        if let Some(focus) = self.focus.filter(|_| !self.is_alone()) {
            self.paint_row(painter, table, &places.row, focus);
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

    /// The whole pack in one line. The place of the card in the player's hand is lit. Where one is
    /// still to come, there is a sign if it is worth waiting for.
    fn paint_row(&self, painter: &Painter, table: Table<'_>, row: &Row, focus: usize) {
        let mut painter = painter.clone();
        painter.multiply_opacity(theme::progress(table.time, self.opened_at + 0.6, 0.4));
        let asked = self.asked(table.time);
        for (i, (place, &rect)) in self.places.iter().zip(&row.cards).enumerate() {
            let mark = Mark::of(*place);
            let edge = match mark {
                _ if self.foretold == Some(i) => Stroke::new(2.0, theme::ORACLE_INK),
                _ if i == focus => Stroke::new(2.0, theme::BLADE),
                _ if asked == Some(i) => Stroke::new(2.0, theme::INK),
                Some(mark) => Stroke::new(1.5, mark.colour()),
                None => Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(0.45)),
            };
            let fill = match i == focus {
                true => theme::BLADE.gamma_multiply(0.28),
                false => Color32::from_black_alpha(80),
            };
            let round = CornerRadius::same(3);
            painter.rect(rect, round, fill, edge, StrokeKind::Outside);
            let is_empty = i >= self.seen || i == focus;
            if is_empty && self.foretold == Some(i) {
                Icon::Eye.paint(
                    &painter,
                    rect.center(),
                    0.86 * rect.width(),
                    theme::ORACLE_INK,
                );
            } else if let Some(mark) = mark.filter(|_| is_empty) {
                let font = theme::body(0.62 * rect.width());
                signs::paint(&painter, mark.sign(), font, rect.center(), mark.colour());
            }
        }
        if let Some(i) = self.left_on_deck() {
            // The latest card is still in the player's hand, below another one.
            let lean = self
                .hovered
                .and_then(|(at, lean)| (at == i).then_some(lean));
            let copy = Body::at(lifted(row.cards[i], lean, IN_ROW));
            self.view(table, i).paint(&painter, &table.room, &copy);
        }
        let align = match table.screen {
            Screen::Low => Align2::LEFT_CENTER,
            _ => Align2::CENTER_CENTER,
        };
        let write = |place: Rect, size, text: &dyn Fn(f32) -> LayoutJob| {
            let text = fit(&painter, place.width(), size, text);
            let corner = align.align_size_within_rect(text.size(), place).min;
            painter.galley(corner, text, theme::INK_DIM);
        };
        let i = asked.unwrap_or(focus);
        write(row.caption, 14.0, &|size| self.caption(table, i, size));
        write(row.legend, 13.0, &|size| self.legend(asked, size));
    }

    /// The place in the row that the player asks about, instead of that of the card in the hand.
    fn asked(&self, time: f64) -> Option<usize> {
        let asked = self.asked.filter(|&(_, until)| time < until);
        asked.map(|(i, _)| i)
    }

    /// "Card 4 of 15", and the slot that it belongs to. What only some packs have is not given
    /// away.
    fn position<'a>(&self, table: Table<'a>, i: usize) -> (String, Option<&'a str>) {
        let pull = &self.pulls[i];
        let slot = (!pull.stray || i < self.seen).then(|| &*table.product.slots[pull.slot].label);
        (format!("Card {} of {}", i + 1, self.pulls.len()), slot)
    }

    fn caption(&self, table: Table<'_>, i: usize, size: f32) -> LayoutJob {
        let mut line = LayoutJob::default();
        let (count, slot) = self.position(table, i);
        let bold = TextFormat::simple(theme::bold(size), theme::INK);
        if self.foretold == Some(i) {
            line.append(
                "Foretold · ",
                0.0,
                TextFormat::simple(theme::bold(size), theme::ORACLE_INK),
            );
        }
        line.append(&count, 0.0, bold);
        if let Some(slot) = slot {
            let dim = TextFormat::simple(theme::body(size), theme::INK_DIM);
            line.append(slot, 10.0, dim);
        }
        line
    }

    /// What the signs in the row stand for, or more about the one that the player asks about.
    fn legend(&self, asked: Option<usize>, size: f32) -> LayoutJob {
        let mut line = LayoutJob::default();
        let mut add = |mark: Mark, space, words: &str| {
            let sign = TextFormat::simple(theme::body(size), mark.colour());
            line.append(mark.sign(), space, sign);
            let dim = TextFormat::simple(theme::body(size), theme::INK_DIM);
            line.append(words, 5.0, dim);
        };
        let asked = asked.map(|i| self.places[i]);
        if let Some((place, mark)) = asked.and_then(|place| Some((place, Mark::of(place)?))) {
            add(mark, 0.0, &mark.meaning(place));
            return line;
        }
        let marks: Vec<_> = self.places.iter().copied().map(Mark::of).collect();
        let there = Mark::ALL.map(|(mark, _)| mark).into_iter();
        for (n, mark) in there
            .filter(|mark| marks.contains(&Some(*mark)))
            .enumerate()
        {
            add(mark, if n == 0 { 0.0 } else { 16.0 }, mark.word());
        }
        line
    }

    /// The names of the cards that lie on the mat, and what they are worth.
    fn paint_captions(&self, painter: &Painter, table: Table<'_>, places: &Places) {
        let lying = self.lying(table.time);
        let best = self.best_pull(table);
        // They may be a little wider than a card.
        let step = places.grid.get(1).map_or(0.0, Rect::left) - places.grid[0].left();
        let width = places.grid[0].width();
        let (room_for_name, room) = (width.max(step - 10.0), width.max(step - 4.0));
        for (i, pull) in self.pulls.iter().enumerate() {
            let card = table.card(pull);
            let pose = self.cards[i].pose;
            let below = pose.rect().center_bottom() + vec2(0.0, 7.0);
            // They show up once the card has arrived and no other flies over it.
            let way = places.grid[i].center().distance(pose.center) / pose.height;
            let mut painter = painter.clone();
            painter.multiply_opacity(lying * (1.0 - 3.0 * way).clamp(0.0, 1.0));
            if self.foretold == Some(i) {
                painter.rect_stroke(
                    places.grid[i].expand(1.0),
                    4,
                    Stroke::new(2.0, theme::ORACLE_INK),
                    StrokeKind::Outside,
                );
            }
            let line = |text: String, font, colour, width: f32, down: f32| {
                let mut text = LayoutJob::simple_singleline(text, font, colour);
                text.wrap = TextWrapping::truncate_at_width(width);
                text.halign = Align::Center;
                let text = painter.layout_job(text);
                painter.galley(below + vec2(0.0, down), text, colour);
            };
            let price = short_worth(table.worth(pull), pull);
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
                line(name, theme::body(12.0), colour, room_for_name, 0.0);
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
            front: table.images.get(&card.image, pull),
            back: table.images.get(&card.back(), pull),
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

    /// The keys at the bottom, `ready` once the cards are out of the pack, from 0 to 1.
    pub fn keys_ui(&self, ui: &Ui, table: Table<'_>, ready: f32) -> Option<Action> {
        let places = table.places(self.pulls.len());
        let main = |words, does, ready| (buttons::Key::main(words), does, ready);
        let quiet = |words, icon, does, ready| (buttons::Key::quiet(words, icon), does, ready);
        let all = quiet("All cards", Icon::Cards, Action::AllCards, ready);
        let again = quiet("Try again", Icon::Again, Action::TryAgain, 1.0);
        let leave = buttons::OTHER_PACKS;

        let Some(focus) = self.focus else {
            let settled = self.settled(table.time);
            let another = main("Open another", Action::AnotherPack, settled);
            let quiet: &[_] = match table.prices.has_failed() {
                true => &[leave, again],
                false => &[leave],
            };
            return buttons::row(ui, places.whole_bar, table.screen, quiet, another);
        };
        let (others, main): (&[_], _) = if self.is_alone() {
            (&[leave], main("Back to collection", Action::AllCards, 1.0))
        } else if self.finished {
            (&[leave], main("Back to all cards", Action::AllCards, 1.0))
        } else if focus + 1 == self.pulls.len() {
            (&[leave], main("See all cards", Action::AllCards, ready))
        } else {
            (&[leave, all], main("Next card", Action::NextCard, ready))
        };
        buttons::row(ui, places.bar, table.screen, others, main)
    }

    /// Let a finger hold and turn the focused card from anywhere on the mat.
    /// This background target never takes keyboard focus.
    pub fn turn_area(&self, ui: &Ui, whole: Rect) -> Option<Response> {
        self.focus.map(|_| {
            ui.interact(
                whole,
                ui.scope_id().with("turn"),
                Sense::CLICK | Sense::DRAG,
            )
        })
    }

    /// Everything else that reacts to the player: the cards, keys and card details. What was
    /// pressed at the bottom comes in as an `action`.
    pub fn controls(
        &mut self,
        ui: &mut Ui,
        table: Table<'_>,
        mat: Option<&Response>,
        action: Option<Action>,
        retry: &mut bool,
    ) -> Option<Wish> {
        let places = table.places(self.pulls.len());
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
        *retry |= action == Some(Action::TryAgain);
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
            self.title_ui(ui, table, &places);
            let forward = forward > 0 && self.settled(table.time) > 0.5;
            let another = forward || action == Some(Action::AnotherPack);
            return another.then_some(Wish::AnotherPack);
        };

        if !self.is_alone() {
            self.row_ui(ui, table, &places.row, focus);
        }
        let hero = ui.interact(places.hero, id.with("hero"), Sense::click_and_drag());
        let place = self.cards[focus].pose.rect();
        self.describe(ui, &hero, table, focus, place);
        let hero = hero.on_hover_and_drag_cursor(CursorIcon::Grab);
        if let Some(lean) = over(&hero, places.hero) {
            self.hovered = Some((focus, lean));
        }
        let is_tapped = hero.clicked() && self.hold.is_none();
        let grip = mat
            .filter(|r| r.is_pointer_button_down_on() || r.drag_stopped())
            .unwrap_or(&hero);
        self.turn_by_hand(ui, table, grip, focus, held_up(&places));

        let action = self.details_ui(ui, table, &places, focus, retry).or(action);
        match action {
            Some(Action::Odds) => return Some(Wish::Odds(self.pulls[focus])),
            Some(Action::Save) => return Some(Wish::Save(self.pulls[focus])),
            _ => {}
        }
        if self.focus != Some(focus) {
            // A finger has picked another one from the row.
            return None;
        }
        let put_down =
            action == Some(Action::AllCards) || (self.finished && (is_tapped || forward > 0));
        let by_hand = is_tapped || action == Some(Action::NextCard);
        // A slow frame can bring several presses at once.
        let steps = forward + right + usize::from(by_hand);
        if self.is_alone() && (put_down || steps + left > 0) {
            return put_down.then_some(Wish::Collection);
        } else if put_down {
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

    /// The cards in the row, all but the one that is held up.
    fn row_ui(&mut self, ui: &Ui, table: Table<'_>, row: &Row, focus: usize) {
        let id = ui.scope_id().with("spread");
        // The cards are small, and a finger is not. So it can slide along the row, also above and
        // below them, and whatever it is on comes up.
        let finger = ui.interact(row.all(), id.with("row"), Sense::drag());
        for i in (0..self.seen).filter(|&i| i != focus) {
            let place = row.cards[i];
            let thumbnail = ui.interact(place, id.with(i), Sense::click());
            self.describe(ui, &thumbnail, table, i, place);
            let thumbnail = thumbnail.on_hover_cursor(CursorIcon::PointingHand);
            let mouse = ui.input(|input| input.pointer.hover_pos());
            if let Some(mouse) = mouse.filter(|_| thumbnail.hovered()) {
                self.hovered = Some((i, leaning(place, mouse)));
            }
            if thumbnail.clicked() {
                self.look_at(i);
                self.noises.push(Noise::Flip);
            }
        }
        let words = ui.interact(row.caption, id.with("caption"), Sense::hover());
        words.widget_info(|| {
            let i = self.asked(table.time).unwrap_or(focus);
            let (mut words, slot) = self.position(table, i);
            let meaning = Mark::of(self.places[i]).map(|mark| mark.meaning(self.places[i]));
            for more in [slot, meaning.as_deref()].into_iter().flatten() {
                words += ". ";
                words += more;
            }
            WidgetInfo::labeled(Role::Label, true, words)
        });

        let pointer = ui.input(|input| match finger.dragged() {
            true => input.pointer.interact_pos(),
            false => input.pointer.hover_pos(),
        });
        let is_there = finger.contains_pointer() || finger.dragged();
        let Some(at) = pointer.filter(|_| is_there) else {
            // What a finger has asked about can be read once it is out of the way.
            self.asked = self.asked.filter(|(_, until)| until.is_finite());
            return;
        };
        let (on, latest) = (row.nearest(at), self.seen - 1);
        let from = ui.input(|input| input.pointer.press_origin());
        let slides = finger.dragged() && from.is_some_and(|from| row.nearest(from) <= latest);
        if slides && self.focus != Some(on.min(latest)) {
            self.look_at(on.min(latest));
            self.noises.push(Noise::Flip);
        }
        let until = match ui.input(|input| input.any_touches()) {
            true => table.time + READING_SECONDS,
            false => f64::INFINITY,
        };
        self.asked = Some((on, until));
        if until.is_finite() {
            let wait = Duration::from_secs_f64(READING_SECONDS);
            ui.ctx().request_repaint_after(wait);
        }
    }

    /// Where a finger can slide along the cards.
    fn slide(&self, row: &Row) -> Rect {
        let ends = row.cards[0].left() - 4.0..=row.cards[self.seen - 1].right() + 4.0;
        Rect::from_x_y_ranges(ends, row.all().y_range())
    }

    /// The same, if there is more than one card in it.
    pub fn swiped(&self, area: Rect, screen: Screen) -> Option<Rect> {
        let row = Places::new(area, self.pulls.len(), screen).row;
        (self.focus.is_some() && self.seen > 1).then(|| self.slide(&row))
    }

    /// Lets the player drag the card around to look at it from all sides, or hold it with a finger
    /// anywhere on the mat and turn it with the phone.
    fn turn_by_hand(&mut self, ui: &Ui, table: Table<'_>, grip: &Response, i: usize, target: Pose) {
        let card = &mut self.cards[i];
        if let Some(drag) = dragged_by(ui, grip) {
            let start = self.hold.map_or(card.pose.tilt, |hold| hold.start);
            self.hold = Some(Hold { start, drag });
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            ui.data_mut(|data| data.insert_temp(Id::NULL, HasTurnedACard));
        } else if self.hold.is_none() && table.turned.is_some() {
            let rest = rests(ui, grip);
            if rest.is_some_and(|rest| rest >= TAP_SECONDS) {
                self.hold = Some(Hold {
                    start: card.pose.tilt,
                    drag: Vec2::ZERO,
                });
            } else if let Some(rest) = rest {
                let wait = Duration::from_secs_f64(TAP_SECONDS - rest);
                ui.ctx().request_repaint_after(wait);
            }
        }
        if !grip.is_pointer_button_down_on()
            && let Some(Hold { start, drag }) = self.hold.take()
            && drag != Vec2::ZERO
        {
            // A slow frame can end with most of the way still to go.
            let start = start + table.turned.unwrap_or_default();
            card.hold(target, start, drag, table.seconds);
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
            if self.foretold == Some(i) {
                label += ", foretold by the oracle";
            }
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
        let is_below = places.details.top() > places.hero.bottom();
        let align = if is_below { Align::Center } else { Align::Min };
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
                let name_font = fitting(ui, name, theme::serif(22.0), width);
                let kind_font = fitting(ui, &kind, theme::bold(15.0), width);
                (name, name_font, kind_font)
            } else {
                (&*card.name, theme::serif(27.0), theme::bold(15.0))
            };
            ui.spacing_mut().item_spacing.y = if places.brief { 2.0 } else { 6.0 };
            ui.label(RichText::new(name).font(name_font).color(theme::INK));
            let colour = theme::rarity(card.rarity);
            ui.label(RichText::new(kind).font(kind_font).color(colour));

            if table.screen == Screen::Low {
                let printing = printing(card);
                let font = fitting(ui, &printing, theme::body(14.0), places.details.width());
                ui.label(RichText::new(printing).font(font).color(theme::INK_DIM));
            }
            let so_far = table.sum(&self.pulls[..self.seen]);
            let missing = match table.images.get(&card.image, pull) {
                Picture::Failed => Some("Scryfall did not send this picture."),
                _ if table.prices.has_failed() => Some("Scryfall did not send any prices."),
                _ => None,
            };
            if !places.brief {
                action = self.printing_ui(ui, table, pull, so_far.filter(|_| !self.is_alone()));
            } else if missing.is_none() {
                let so_far = so_far.filter(|_| i > 0).map(|sum| sum.to_string());
                let room = places.details.width() - beside_price(ui, card);
                let line = short_price(ui, table, pull, so_far.as_deref(), room);
                action = action.or(price_ui(ui, table, pull, line));
            }
            if let Some(missing) = missing {
                // Otherwise the bookmark is next to the price.
                let place = try_again(ui, missing, places.brief, retry);
                if place.is_some_and(|place| save_ui(ui, table, pull, place)) {
                    action = Some(Action::Save);
                }
            }
            let knows = ui.data(|data| data.get_temp::<HasTurnedACard>(Id::NULL).is_some());
            if !places.brief && !knows {
                ui.add_space(6.0);
                let hint = match ui.input(|input| input.has_touch_screen()) {
                    true => "Drag anywhere to turn it. A flick turns it over.",
                    false => "Drag the card to turn it. F turns it over.",
                };
                ui.label(RichText::new(hint).color(theme::INK_DIM));
            }
        });
        action
    }

    /// All that there is to know about a card, where there is room for it.
    fn printing_ui(
        &self,
        ui: &mut Ui,
        table: Table<'_>,
        pull: &Pull,
        so_far: Option<Sum>,
    ) -> Option<Action> {
        let printing = printing(table.card(pull));
        ui.label(RichText::new(printing).color(theme::INK_DIM));
        ui.add_space(10.0);
        let (price, known, note) = price_tag(table, pull);
        let colour = if known { theme::INK } else { theme::INK_DIM };
        let price = ui
            .painter()
            .layout_no_wrap(price, theme::bold(30.0), colour);
        let action = price_ui(ui, table, pull, price);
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
                if let Some(sum) = so_far {
                    fact("Pack so far", &sum.to_string());
                }
            });
        ui.add_space(12.0);
        action
    }

    /// The line above the spread.
    fn title_ui(&self, ui: &Ui, table: Table<'_>, places: &Places) {
        let product = table.product;
        let painter = ui.painter();
        let (first, second) = places
            .title
            .split_top_bottom_at_y(places.title.top() + 34.0);
        let font = fitting(ui, &product.set, theme::serif(20.0), first.width());
        let title = painter.layout_no_wrap(product.set.clone(), font, theme::INK);
        let left = first.left_center() - vec2(0.0, title.size().y / 2.0);
        let (line, align) = if places.compact {
            (second, Align2::LEFT_CENTER)
        } else {
            let beside = first.left() + title.size().x + 24.0;
            (first.with_min_x(beside), Align2::RIGHT_CENTER)
        };
        painter.galley(left, title, theme::INK);

        // As much of it as there is room for.
        let texts = [3, 2, 1, 0].map(|detail| self.balance(table, detail));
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
    }

    /// What the pack is worth, and what it cost. The more `detail`, from 0 to 3, the longer.
    fn balance(&self, table: Table<'_>, detail: usize) -> LayoutJob {
        const LARGE: f32 = 17.0;
        let mut line = LayoutJob::default();
        let dim = small_beside(LARGE);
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
        let bold = TextFormat::simple(theme::bold(LARGE), theme::INK);
        if detail == 0 {
            write(&sum.to_string(), &bold);
            return line;
        }
        let Product { price, .. } = table.product;
        let year = table.product.year();
        write("Worth ", &dim);
        write(&sum.to_string(), &bold);
        if detail == 3 {
            write(" today", &dim);
        }
        write(&format!(". It cost {price}"), &dim);
        if detail > 1 {
            write(&format!(" in {year}"), &dim);
        }
        write(".", &dim);
        if let Some(best) = self.best_pull(table).filter(|_| detail == 3) {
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
    pub fn tilt(&self) -> Vec2 {
        self.focus.map_or(Vec2::ZERO, |i| self.cards[i].pose.tilt)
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
/// Neither should a second tap by mistake.
const DOUBLE_TAP_SECONDS: f64 = 0.35;
/// How long the words in the row stay on what a finger has asked about.
const READING_SECONDS: f64 = 4.0;
/// How much the small cards there grow below the mouse.
const IN_ROW: f32 = 1.16;
/// How high the keys are that stand in a line of text.
const SMALL_KEY: f32 = 42.0;
const TURN_OVER: buttons::Key<'static> = buttons::Key::quiet("Turn over", Icon::Flip);

/// Where things go in the space available.
struct Places {
    hero: Rect,
    details: Rect,
    row: Row,
    /// For the buttons while a card is held up.
    bar: Rect,
    title: Rect,
    grid: Vec<Rect>,
    /// The cards of the grid have their names below them.
    names: bool,
    /// For the buttons while the whole pack lies there.
    whole_bar: Rect,
    /// There is no room for much on one line.
    compact: bool,
    /// There is only room for the most important details.
    brief: bool,
}

impl Places {
    fn new(area: Rect, count: usize, screen: Screen) -> Self {
        let area = layout::inside(area);
        let (whole, whole_bar) = layout::above_bar(area, screen);
        let (hand, column) = layout::beside_hand(area);
        // On its side, a phone has no height to spare for anything but the card.
        let (upper, bar) = match screen {
            Screen::Low => layout::above_bar(column, screen),
            _ => (whole, whole_bar),
        };
        let compact = screen == Screen::Upright;
        let tallest = match screen {
            Screen::Upright => 56.0,
            Screen::Low => 44.0,
            Screen::Wide => (0.13 * upper.height()).clamp(48.0, 120.0),
        };
        let row = Row::new(upper, count, tallest);
        // On large screens it is right below the card, which has a shadow.
        let gap = if screen == Screen::Wide { 18.0 } else { 4.0 };
        let upper = upper.with_max_y(row.all().top() - gap);
        let (hero, details) = match screen {
            Screen::Upright if upper.height() < 260.0 => {
                // This is only half the screen of a phone, next to another app.
                let hero = upper.with_max_x(upper.left() + ASPECT * upper.height());
                (hero, upper.with_min_x(hero.right() + 20.0))
            }
            Screen::Upright => {
                const DETAILS: f32 = 102.0;
                const GAP: f32 = 12.0;
                let room = upper.height() - DETAILS - GAP;
                let height = room.min(0.92 * upper.width() / ASPECT).max(80.0);
                let size = vec2(height * ASPECT, height);
                let top = upper.top() + 0.35 * (room - height).max(0.0);
                let hero = Rect::from_min_size(pos2(upper.center().x - 0.5 * size.x, top), size);
                let details = upper.with_min_y(hero.bottom() + GAP);
                (hero, details)
            }
            Screen::Low => {
                let height = hand.height().min(hand.width() / ASPECT);
                let size = vec2(height * ASPECT, height);
                // The other icons are in the corner.
                let details = upper.with_max_x(upper.right() - 2.0 * FINGER);
                (Rect::from_center_size(hand.center(), size), details)
            }
            Screen::Wide => {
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
            }
        };
        let brief = screen.is_small() || details.height() < 320.0;

        // On a phone, the line about what it is worth goes below the name of the set.
        let mut title = whole.with_max_y(whole.top() + if compact { 58.0 } else { 38.0 });
        if screen == Screen::Low {
            title.max.x -= 2.0 * FINGER + 8.0;
        }
        let middle = whole
            .with_min_y(title.bottom() + 8.0)
            .with_max_y(whole.bottom() - 4.0);
        // Under each card is its price, and where there is room also its name. A few letters of
        // that would not say much.
        let with_names = grid(middle, count, vec2(120.0, 40.0));
        let names = !compact && with_names[0].width() > 56.0;
        Self {
            hero,
            details,
            row,
            bar,
            title,
            grid: match names {
                true => with_names,
                false => grid(middle, count, vec2(0.0, 24.0)),
            },
            names,
            whole_bar,
            compact,
            brief,
        }
    }
}

/// The whole pack in one line, from the first card to the last.
struct Row {
    /// Says which card the player looks at.
    caption: Rect,
    cards: Vec<Rect>,
    /// Says what the signs in the row stand for.
    legend: Rect,
}

impl Row {
    /// Goes at the bottom of an `area`.
    fn new(area: Rect, count: usize, tallest: f32) -> Self {
        const CAPTION: f32 = 25.0;
        const LEGEND: f32 = 25.0;
        if count == 1 {
            // A card from the collection has none, only some space for its shadow.
            let space = area.with_min_y(area.bottom() - 16.0);
            return Self {
                caption: space,
                cards: vec![space],
                legend: space,
            };
        }
        let gap = (0.012 * area.width()).clamp(3.0, 9.0);
        let width = (area.width() + gap) / count as f32 - gap;
        let height = tallest.min(width / ASPECT);
        let size = vec2(height * ASPECT, height);
        let step = size.x + gap;
        let left = area.center().x - 0.5 * (step * count as f32 - gap);
        let (above, legend) = area.split_top_bottom_at_y(area.bottom() - LEGEND);
        let (above, cards) = above.split_top_bottom_at_y(above.bottom() - height);
        let card = |i| Rect::from_min_size(pos2(left + step * i as f32, cards.top()), size);
        Self {
            caption: above.with_min_y(above.bottom() - CAPTION),
            cards: (0..count).map(card).collect(),
            legend,
        }
    }

    fn all(&self) -> Rect {
        self.caption | self.legend
    }

    /// Which place a finger or the mouse is on.
    fn nearest(&self, at: Pos2) -> usize {
        let away = |card: &Rect| (card.center().x - at.x).abs();
        let places = (0..self.cards.len()).map(|i| (i, away(&self.cards[i])));
        places
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(0, |(i, _)| i)
    }
}

/// Lays out text in a `size`, or in a smaller one if it would be wider than a `width`.
fn fit(painter: &Painter, width: f32, size: f32, text: &dyn Fn(f32) -> LayoutJob) -> Arc<Galley> {
    let full = painter.layout_job(text(size));
    match width / full.size().x {
        share if share < 1.0 => painter.layout_job(text(size * share)),
        _ => full,
    }
}

/// Scryfall adds a star where one number stands for two cards, one of them only as a foil.
pub fn number_on_card(number: &str) -> &str {
    number.trim_end_matches('★')
}

/// Lays cards out in the number of columns that makes them largest, with room for a `caption`
/// below each. That may be wider than a card where there is enough room next to it.
fn grid(area: Rect, count: usize, caption: Vec2) -> Vec<Rect> {
    let gap = (area.width() * 0.014).clamp(7.0, 18.0);
    let height_with = |columns: usize| {
        let rows = count.div_ceil(columns) as f32;
        let across = (area.width() - gap * (columns - 1) as f32) / columns as f32;
        let down = (area.height() - gap * (rows - 1.0)) / rows - caption.y;
        down.min(across / ASPECT).max(10.0)
    };
    // If several are as good, the fewest of them fill the rows most evenly.
    let columns = (1..=count.max(1))
        .rev()
        .max_by(|&a, &b| height_with(a).total_cmp(&height_with(b)))
        .unwrap_or(1);
    let height = height_with(columns);
    let size = vec2(height * ASPECT, height);
    let step = gap + size.x.max(caption.x);
    let step = step.min((area.width() + gap) / columns as f32);
    let rows = count.div_ceil(columns);
    let total = rows as f32 * (height + caption.y) + (rows.max(1) - 1) as f32 * gap;
    let top = area.top() + ((area.height() - total) / 2.0).max(0.0);
    (0..count)
        .map(|i| {
            let (row, column) = (i / columns, i % columns);
            let in_row = columns.min(count - row * columns);
            let width = (in_row - 1) as f32 * step + size.x;
            let x = area.center().x - width / 2.0 + column as f32 * step;
            let y = top + row as f32 * (height + caption.y + gap);
            Rect::from_min_size(pos2(x, y), size)
        })
        .collect()
}

/// Where a card lies, and how it leans and grows when the mouse is over it.
pub fn lifted(place: Rect, lean: Option<Vec2>, growth: f32) -> Pose {
    let pose = Pose::on(place);
    lean.map_or(pose, |lean| Pose {
        height: pose.height * growth,
        tilt: 1.4 * lean,
        lift: 0.16,
        ..pose
    })
}

/// Where a card is while the player looks at it.
fn held_up(places: &Places) -> Pose {
    Pose {
        lift: 0.10,
        ..Pose::on(places.hero)
    }
}

/// "Borderless mythic rare, traditional foil"
pub fn kind(card: &Card, finish: Finish) -> String {
    let mut words = crate::odds::kind(&card.treatment, card.rarity);
    words += ", ";
    words += &finish.label().to_lowercase();
    words
}

/// "ARN 26, art by Ken Meyer, Jr."
fn printing(card: &Card) -> String {
    let mut words = format!("{} {}", card.set, number_on_card(&card.number));
    if !card.language.is_empty() {
        words += &format!(" in {}", card.language);
    }
    // The Poison Counter does not say who drew it.
    if !card.artist.is_empty() {
        words += &format!(", art by {}", card.artist);
    }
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

/// Small letters that stand on the same line as others of a `larger` size. egui would put them
/// lower, where the tails of the larger ones end.
fn small_beside(larger: f32) -> TextFormat {
    const SIZE: f32 = 14.0;
    // How far this font goes up from the line that it stands on, and down from it.
    const UP: f32 = 0.982;
    const DOWN: f32 = 0.243;
    TextFormat {
        line_height: Some(UP * SIZE + DOWN * larger),
        ..TextFormat::simple(theme::body(SIZE), theme::INK_DIM)
    }
}

/// How much room there has to be next to the price of a card for what can be pressed there.
fn beside_price(ui: &Ui, card: &Card) -> f32 {
    let key = || TURN_OVER.width(ui, SMALL_KEY);
    2.0 * FINGER + if card.double_faced { key() } else { 0.0 }
}

/// The bookmark that puts a card into the collection. Returns whether it was pressed.
fn save_ui(ui: &Ui, table: Table<'_>, pull: &Pull, place: Rect) -> bool {
    let (icon, label) = match table.is_saved(pull) {
        true => (Icon::Saved, "Take the card out of the collection"),
        false => (Icon::Save, "Save the card to the collection"),
    };
    let (sign, is_pressed) = buttons::icon(ui, icon, label, place);
    if !ui.input(|input| input.has_touch_screen()) {
        sign.on_hover_text(label);
    }
    is_pressed
}

/// The price of a card, and that of the pack `so_far` as far as there is room for it.
fn short_price(
    ui: &Ui,
    table: Table<'_>,
    pull: &Pull,
    so_far: Option<&str>,
    room: f32,
) -> Arc<Galley> {
    let (price, known, _) = price_tag(table, pull);
    let line = |more: Option<String>| {
        let colour = if known { theme::INK } else { theme::INK_DIM };
        let bold = TextFormat::simple(theme::bold(19.0), colour);
        let dim = small_beside(19.0);
        let mut line = LayoutJob::default();
        line.append(&price, 0.0, bold);
        if let Some(more) = more {
            line.append(&more, 12.0, dim);
        }
        ui.painter().layout_job(line)
    };
    let words = so_far.map(|sum| [format!("pack so far {sum}"), format!("so far {sum}")]);
    let lines = words.into_iter().flatten().map(|more| line(Some(more)));
    let mut lines = lines.filter(|line| line.size().x <= room);
    lines.next().unwrap_or_else(|| line(None))
}

/// A line with the price of a card. Next to it are a small "i" that tells the odds, the bookmark,
/// and for a card with two fronts a key that turns it over.
fn price_ui(ui: &mut Ui, table: Table<'_>, pull: &Pull, price: Arc<Galley>) -> Option<Action> {
    let card = table.card(pull);
    let width = price.size().x + beside_price(ui, card);
    let (_, place) = ui.allocate_space(vec2(width, SMALL_KEY));
    let end = label_in(ui, place, price);

    let sign = Rect::from_center_size(end + vec2(0.5 * FINGER, 0.0), vec2(FINGER, FINGER));
    let bookmark = sign.translate(vec2(FINGER, 0.0));
    let (sign, is_pressed) = buttons::icon(ui, Icon::Info, "Odds of this card", sign);
    odds::hint(&sign, || table.question(pull));
    let key = place.with_min_x(bookmark.right());
    if card.double_faced && TURN_OVER.show(ui, key, 1.0) {
        return Some(Action::TurnOver);
    }
    if save_ui(ui, table, pull, bookmark) {
        return Some(Action::Save);
    }
    is_pressed.then_some(Action::Odds)
}

/// Text on the left of a line that has more in it. Returns where the text ends.
fn label_in(ui: &Ui, line: Rect, text: Arc<Galley>) -> Pos2 {
    let corner = pos2(line.left(), line.center().y - 0.5 * text.size().y);
    let place = Rect::from_min_size(corner, text.size());
    let label = ui.interact(place, ui.scope_id().with("label"), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text.text()));
    ui.painter().galley(corner, text, theme::INK);
    pos2(place.right(), line.center().y)
}

/// Says what is missing, and offers to ask for it again. Returns the place of one more button, if
/// there shall be room for it.
fn try_again(ui: &mut Ui, missing: &str, more: bool, retry: &mut bool) -> Option<Rect> {
    const GAP: f32 = 12.0;
    let key = buttons::Key::quiet("Try again", Icon::Again);
    let wide = key.width(ui, SMALL_KEY);
    let width = GAP + wide + if more { FINGER } else { 0.0 };
    let room = ui.available_width() - width;
    let text = missing.to_owned();
    let text = ui
        .painter()
        .layout(text, theme::body(14.0), theme::INK_DIM, room);
    let (_, place) = ui.allocate_space(vec2(text.size().x + width, SMALL_KEY));
    let end = label_in(ui, place, text);
    let key_at = Rect::from_x_y_ranges(end.x + GAP..=end.x + GAP + wide, place.y_range());
    *retry |= key.show(ui, key_at, 1.0);
    let middle = key_at.right_center() + vec2(0.5 * FINGER, 0.0);
    more.then(|| Rect::from_center_size(middle, vec2(FINGER, FINGER)))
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

/// How far something is being dragged.
fn dragged_by(ui: &Ui, response: &Response) -> Option<Vec2> {
    dragged(ui, response).map(|(start, now)| now - start)
}

/// How many seconds a finger has been on something.
fn rests(ui: &Ui, response: &Response) -> Option<f64> {
    if !response.is_pointer_button_down_on() || !ui.input(|input| input.any_touches()) {
        return None;
    }
    let (now, since) = ui.input(|input| (input.time, input.pointer.press_start_time()));
    since.map(|since| now - since)
}

/// Where something was before it was dragged, and where it is now, up to where it is let go. egui
/// leaves out the last stretch, which is most of a quick swipe when frames take long.
pub fn dragged(ui: &Ui, response: &Response) -> Option<(Pos2, Pos2)> {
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
    let start = ui.data(|data| data.get_temp(response.id))?;
    Some((start, now?))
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
        for (width, height, screen, names) in [
            (1280.0, 700.0, Screen::Wide, true),
            (360.0, 600.0, Screen::Upright, false),
            (640.0, 340.0, Screen::Low, false),
        ] {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            let places = Places::new(area, 15, screen);
            assert_eq!(places.names, names, "{width} x {height}");
        }
    }

    #[test]
    fn cards_stay_on_screen_at_every_size() {
        for (width, height, screen) in [
            (320.0, 500.0, Screen::Upright),
            (411.0, 780.0, Screen::Upright),
            // Next to another app
            (411.0, 342.0, Screen::Upright),
            (568.0, 320.0, Screen::Low),
            (914.0, 390.0, Screen::Low),
            (700.0, 500.0, Screen::Wide),
            (2560.0, 1300.0, Screen::Wide),
        ] {
            let area = Rect::from_min_size(pos2(0.0, 50.0), vec2(width, height));
            for count in [8, 15, 20] {
                let places = Places::new(area, count, screen);
                let top = places.grid[0].top();
                let columns = places.grid.iter().filter(|card| card.top() == top).count();
                let rows = places.grid.iter().step_by(columns).count();
                assert_eq!(columns, count.div_ceil(rows), "the rows are not even");
                let row = &places.row;
                for pair in row.cards.windows(2) {
                    assert!(pair[0].right() + 2.0 < pair[1].left(), "they overlap");
                }
                for other in [places.hero, places.details, places.bar] {
                    let apart = !row.all().shrink(0.5).intersects(other);
                    assert!(apart, "{other:?} and {:?} in {area:?}", row.all());
                }
                assert!(area.contains_rect(row.all()));
                for &card in row.cards.iter().chain(&places.grid).chain([&places.hero]) {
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
            collection: &Collection::default(),
            seed: None,
            room: Room {
                scene: None,
                window: area,
                dot: 1.0,
                time: 0.0,
                hand: Pos2::ZERO,
                hand_light: 0.0,
            },
            screen: Screen::Wide,
            turned: None,
            badge: 0.0,
            area,
            time: 0.0,
            seconds: 0.1,
        };
        let pulls = product.open(&mut StdRng::seed_from_u64(61));
        let pose = Pose::new(area.center(), 400.0);
        let mut spread = Spread::new(product, &places, pulls, None, pose, table.time);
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
