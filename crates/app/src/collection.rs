//! The cards that the player has saved, and the page that shows them.

use eframe::egui::{
    Align, CursorIcon, Pos2, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2, text::LayoutJob,
    text::TextWrapping, vec2,
};
use mishrip_core::{Card, Finish, Flaw, Product, Pull};
use serde::{Deserialize, Serialize};

use crate::buttons::{Icon, focus_ring};
use crate::card::{ASPECT, Body, CardView, leaning};
use crate::images::Images;
use crate::layout::{self, Screen};
use crate::prices::{Prices, Sum, Worth};
use crate::scene::Room;
use crate::spread::{kind, lifted, short_worth, worth_of};
use crate::{glide, keep, theme};

/// Where they are written down, each on a line of its own, the latest at the end.
const SETTING: &str = "collection";

/// A saved card, written down in a way that stays true when the data of the game change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    product: String,
    /// Scryfall's name for it, which every printing has for itself.
    card: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flaw: Option<Flaw>,
    finish: Finish,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    serial: Option<(u32, u32)>,
    /// What its pack was opened with in oracle mode. Then it is no lucky find.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
}

/// The same card, as the game knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Saved {
    /// Index into the catalog.
    pub product: usize,
    pub pull: Pull,
    pub seed: Option<u64>,
}

impl Entry {
    pub fn new(product: &Product, pull: &Pull, seed: Option<u64>) -> Self {
        let image = &product.cards[pull.card].image;
        Self {
            product: product.id.clone(),
            card: image.id.clone(),
            flaw: image.flaw,
            finish: pull.finish,
            serial: pull.serial,
            seed,
        }
    }

    /// Looks the card up. It is not there if the game has lost its pack since.
    fn find(&self, catalog: &[Product]) -> Option<Saved> {
        let index = catalog
            .iter()
            .position(|product| product.id == self.product)?;
        let product = &catalog[index];
        let is_it = |card: &Card| card.image.id == self.card && card.image.flaw == self.flaw;
        let card = product.cards.iter().position(is_it)?;
        let slot = product.slots.iter().position(|slot| {
            let mut draws = slot.draws.iter().filter(|draw| draw.finish == self.finish);
            draws.any(|draw| product.sheets[draw.sheet].positions.contains(&card))
        })?;
        Some(Saved {
            product: index,
            pull: Pull {
                card,
                finish: self.finish,
                slot,
                stray: false,
                serial: self.serial,
            },
            seed: self.seed,
        })
    }
}

#[derive(Default)]
pub struct Collection {
    entries: Vec<Entry>,
    /// Lines that this version of the game cannot read. It keeps them as they are.
    others: Vec<String>,
}

impl Collection {
    pub fn load() -> Self {
        keep::setting(SETTING).map_or_else(Self::default, |text| Self::read(&text))
    }

    fn read(text: &str) -> Self {
        let mut collection = Self::default();
        for line in text.lines() {
            match serde_json::from_str(line) {
                Ok(entry) => collection.entries.push(entry),
                Err(_) => collection.others.push(line.to_owned()),
            }
        }
        collection
    }

    pub fn has(&self, entry: &Entry) -> bool {
        self.entries.contains(entry)
    }

    /// Puts a card in, or takes it out if it is there already.
    pub fn toggle(&mut self, entry: Entry) {
        // Another window of the game may have changed something. A browser that keeps nothing for
        // websites only knows what is here.
        if let Some(text) = keep::setting(SETTING) {
            *self = Self::read(&text);
        }
        match self.entries.iter().position(|saved| *saved == entry) {
            Some(i) => drop(self.entries.remove(i)),
            None => self.entries.push(entry),
        }
        let lines = self.entries.iter().map(serde_json::to_string);
        let lines = lines.collect::<Result<Vec<_>, _>>();
        match lines {
            Ok(lines) => keep::set(SETTING, &[&self.others[..], &lines].concat().join("\n")),
            Err(error) => log::warn!("could not write down the collection: {error}"),
        }
    }

    /// All cards that the game still knows, the latest first.
    pub fn cards(&self, catalog: &[Product]) -> Vec<Saved> {
        let entries = self.entries.iter().rev();
        entries.filter_map(|entry| entry.find(catalog)).collect()
    }
}

/// Everything needed to show the page.
pub struct Page<'a> {
    pub catalog: &'a [Product],
    pub cards: &'a [Saved],
    pub images: &'a Images,
    pub prices: &'a Prices,
    pub room: Room<'a>,
    pub screen: Screen,
}

/// What came of showing it.
#[derive(Default)]
pub struct Shown {
    /// The cards that are in view, or soon could be.
    pub near: Vec<usize>,
    /// The one that the player wants to look at, and where it lies.
    pub picked: Option<(usize, Rect)>,
}

/// Between the cards, and the room for the words below each of them.
const GAP: f32 = 14.0;
const WORDS: f32 = 42.0;

impl Page<'_> {
    pub fn show(&self, ui: &mut Ui) -> Shown {
        let view = ui.max_rect();
        let area = layout::inside(view);
        if self.cards.is_empty() {
            self.say_that_it_is_empty(ui, area);
            return Shown::default();
        }
        let narrowest = match self.screen {
            Screen::Upright => 104.0,
            Screen::Low => 92.0,
            Screen::Wide => 150.0,
        };
        let columns = (((area.width() + GAP) / (narrowest + GAP)) as usize).max(2);
        let width = (area.width() + GAP) / columns as f32 - GAP;
        let size = vec2(width, width / ASPECT);
        let step = size + vec2(GAP, WORDS + GAP);
        // The next row is always there, for the Tab key.
        let beyond = (0.5 * view.height()).max(step.y);
        let reach = view.expand2(vec2(0.0, beyond));

        let list = |ui: &mut Ui| {
            let mut shown = Shown::default();
            self.title(ui, area);
            let start = pos2(area.left(), ui.cursor().top());
            let rows = self.cards.len().div_ceil(columns) as f32;
            let all = vec2(area.width(), rows * step.y);
            ui.allocate_rect(Rect::from_min_size(start, all), Sense::hover());
            for i in 0..self.cards.len() {
                let at = vec2((i % columns) as f32, (i / columns) as f32);
                let place = Rect::from_min_size(start + at * step, size);
                if reach.intersects(place) {
                    shown.near.push(i);
                    if self.card(ui, i, place) {
                        shown.picked = Some((i, place));
                    }
                }
            }
            shown
        };
        glide::show_on_mat(ui, list).inner
    }

    /// A card with its name and price. Returns whether it was picked.
    fn card(&self, ui: &Ui, i: usize, place: Rect) -> bool {
        let Saved { pull, seed, .. } = &self.cards[i];
        let card = self.front(i);
        let whole = place.with_max_y(place.bottom() + WORDS);
        let button = ui.interact(whole, ui.scope_id().with(i), Sense::click());
        if button.gained_focus() {
            button.scroll_to_me(None);
        }
        let worth = short_worth(worth_of(self.prices, card, pull.finish), pull);
        button.widget_info(|| {
            let label = format!("{}, {}, {worth}", card.name, kind(card, pull.finish));
            WidgetInfo::labeled(Role::Button, true, label)
        });
        focus_ring(ui.painter(), &button, place);
        let mouse = ui.input(|input| input.pointer.hover_pos());
        let mouse = mouse.filter(|_| button.hovered());
        let lean = mouse.map(|mouse| leaning(place, mouse));
        if ui.is_rect_visible(whole.expand(GAP)) {
            let view = CardView {
                card,
                finish: pull.finish,
                front: self.images.get(&card.image, pull),
                back: self.images.get(&card.back(), pull),
                count: 1,
                under: 0,
                shadow: 1.0,
                glow: None,
                seed: (pull.card % 251) as f32,
            };
            let body = Body::at(lifted(place, lean, 1.04));
            view.paint(ui.painter(), &self.room, &body);
            let below = place.center_bottom() + vec2(0.0, 7.0);
            self.words(ui, card, &worth, seed.is_some(), below, place.width());
        }
        button.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn front(&self, i: usize) -> &Card {
        let Saved { product, pull, .. } = &self.cards[i];
        &self.catalog[*product].cards[pull.card]
    }

    /// The name and the price below a card, with the eye of the oracle if it knew about it.
    fn words(&self, ui: &Ui, card: &Card, worth: &str, foretold: bool, below: Pos2, width: f32) {
        const EYE: f32 = 16.0;
        let painter = ui.painter();
        let line = |text: &str, font, colour| {
            let mut text = LayoutJob::simple_singleline(text.to_owned(), font, colour);
            text.wrap = TextWrapping::truncate_at_width(width);
            text.halign = Align::Center;
            painter.layout_job(text)
        };
        let colour = theme::rarity(card.rarity);
        let name = line(&card.name, theme::body(12.5), colour);
        painter.galley(below, name, colour);
        let price = line(worth, theme::bold(13.5), theme::INK);
        let below = below + vec2(0.0, 16.0);
        if foretold {
            let left = below.x - 0.5 * price.size().x - 0.5 * EYE - 4.0;
            let middle = pos2(left, below.y + 0.5 * price.size().y);
            Icon::Eye.paint(painter, middle, EYE, theme::ORACLE_INK);
        }
        painter.galley(below, price, theme::INK);
    }

    /// How many cards there are, and what they are worth.
    fn title(&self, ui: &mut Ui, area: Rect) {
        let mut sum = Sum::default();
        for (i, Saved { pull, .. }) in self.cards.iter().enumerate() {
            if let Worth::Price(price) = worth_of(self.prices, self.front(i), pull.finish) {
                sum += price;
            }
        }
        let count = match self.cards.len() {
            1 => "1 card".to_owned(),
            count => format!("{count} cards"),
        };
        let facts = match sum == Sum::default() {
            true => count,
            false => format!("{count}, worth {sum}"),
        };
        // On its side, a phone has no height to spare.
        let is_low = self.screen == Screen::Low;
        let size = vec2(area.width(), if is_low { 42.0 } else { 66.0 });
        let start = pos2(area.left(), ui.cursor().top());
        let place = ui.allocate_rect(Rect::from_min_size(start, size), Sense::hover());
        place.widget_info(|| {
            let words = format!("Collection, {facts}");
            WidgetInfo::labeled(Role::Label, true, words)
        });
        let painter = ui.painter();
        let line = |text: &str, font, colour| painter.layout_no_wrap(text.to_owned(), font, colour);
        let name = line("Collection", theme::serif(25.0), theme::INK);
        let beside = vec2(name.size().x + 14.0, 11.0);
        let facts = line(&facts, theme::body(15.0), theme::INK_DIM);
        let at = start + if is_low { beside } else { vec2(0.0, 36.0) };
        painter.galley(start + vec2(0.0, 2.0), name, theme::INK);
        painter.galley(at, facts, theme::INK_DIM);
    }

    fn say_that_it_is_empty(&self, ui: &Ui, area: Rect) {
        let painter = ui.painter();
        let line = |text: &str, font, colour| {
            let mut text =
                LayoutJob::simple(text.to_owned(), font, colour, area.width().min(340.0));
            text.halign = Align::Center;
            painter.layout_job(text)
        };
        let middle = area.center_top() + vec2(0.0, 0.32 * area.height());
        let colour = theme::MAT_LINE.lerp_to_gamma(theme::MAT, 0.45);
        Icon::Save.paint(painter, middle, 56.0, colour);
        let title = line("Nothing saved yet", theme::serif(22.0), theme::INK);
        painter.galley(middle + vec2(0.0, 44.0), title, theme::INK);
        let hint = "Open a pack, and press the bookmark next to the price of a card.";
        let hint = line(hint, theme::body(15.0), theme::INK_DIM);
        painter.galley(middle + vec2(0.0, 80.0), hint, theme::INK_DIM);
    }
}

#[cfg(test)]
mod tests {
    use mishrip_core::catalog;

    use super::*;

    #[test]
    fn every_card_is_found_again() {
        let catalog = catalog();
        for (index, product) in catalog.iter().enumerate() {
            for seed in 0..40 {
                for pull in product.open_with(seed) {
                    let saved = Entry::new(product, &pull, Some(seed)).find(&catalog);
                    let saved = saved.unwrap_or_else(|| panic!("{}: {pull:?}", product.id));
                    let same = Pull {
                        slot: saved.pull.slot,
                        stray: false,
                        ..pull
                    };
                    assert_eq!(
                        saved,
                        Saved {
                            product: index,
                            pull: same,
                            seed: Some(seed)
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn nothing_is_lost_that_the_game_does_not_know() {
        let catalog = catalog();
        let pack = catalog[0].open_with(1);
        let entry = |i: usize| Entry::new(&catalog[0], &pack[i], None);
        keep::set(SETTING, "{\"from\":\"the future\"}\nnonsense");
        let mut collection = Collection::load();
        assert_eq!(collection.cards(&catalog), []);
        let strange = Entry {
            product: "gone".to_owned(),
            ..entry(3)
        };
        for entry in [entry(0), strange.clone(), entry(1), entry(2)] {
            collection.toggle(entry);
        }
        collection.toggle(entry(1));
        let collection = Collection::load();
        let cards = collection.cards(&catalog);
        let found: Vec<usize> = cards.iter().map(|saved| saved.pull.card).collect();
        assert_eq!(found, [pack[2].card, pack[0].card]);
        assert!(collection.has(&strange) && !collection.has(&entry(1)));
        let text = keep::setting(SETTING).unwrap();
        assert!(text.starts_with("{\"from\":\"the future\"}\nnonsense\n{"));
    }

    #[test]
    fn two_windows_do_not_undo_each_other() {
        let catalog = catalog();
        let pack = catalog[0].open_with(2);
        let entry = |i: usize| Entry::new(&catalog[0], &pack[i], None);
        let (mut one, mut other) = (Collection::load(), Collection::load());
        one.toggle(entry(0));
        other.toggle(entry(1));
        one.toggle(entry(2));
        assert_eq!(Collection::load().cards(&catalog).len(), 3);
        for i in 0..3 {
            other.toggle(entry(i));
        }
        one.toggle(entry(3));
        assert_eq!(Collection::load().cards(&catalog).len(), 1);
    }
}
