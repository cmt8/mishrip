//! Puts odds into words, and shows every rate a booster is built on.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use eframe::egui::{
    Align, Color32, Context, CornerRadius, Frame, Galley, Hyperlink, Id, Label, LayerId, Layout,
    Margin, Modal, Order, Response, RichText, ScrollArea, Sense, Stroke, TextFormat, Tooltip, Ui,
    WidgetInfo, accesskit, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use mishrip_core::{Finish, Places, Product, Pull, Rarity, Slot};

use crate::signs::Mark;
use crate::theme;

/// "1 in 121 packs", or "2.3 per pack" for things that are not scarce at all.
pub fn one_in(copies_per_pack: f64) -> String {
    if copies_per_pack <= 0.0 {
        return "never".to_owned();
    }
    if copies_per_pack >= 0.95 {
        return format!("{copies_per_pack:.1} per pack");
    }
    let packs = 1.0 / copies_per_pack;
    if packs < 9.95 {
        let packs = format!("{packs:.1}");
        format!("1 in {} packs", packs.trim_end_matches(".0"))
    } else {
        format!("1 in {} packs", thousands(packs.round() as u64))
    }
}

pub fn thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// One decimal, as Wizards publishes them, and more for anything tiny.
pub fn percent(chance: f64) -> String {
    let percent = chance * 100.0;
    if percent >= 99.95 {
        "100%".to_owned()
    } else if percent >= 0.95 {
        format!("{percent:.1}%")
    } else if percent >= 0.0095 {
        format!("{percent:.2}%")
    } else {
        // Some cards are in fewer than one pack in 10,000, and one is in a single pack of all.
        let decimals = (1.0 - percent.max(1e-12).log10().floor()) as usize;
        format!("{percent:.decimals$}%")
    }
}

/// "Extended art rare", "Basic land", "Token", "Timeshifted"
pub fn kind(treatment: &str, rarity: Rarity) -> String {
    match (treatment, rarity) {
        ("", rarity) => rarity.label().to_owned(),
        (treatment, Rarity::Extra | Rarity::Land | Rarity::Special) => treatment.to_owned(),
        (treatment, rarity) => format!("{treatment} {}", rarity.label().to_lowercase()),
    }
}

/// What the player wants to know the odds of.
#[derive(Clone, Copy)]
pub struct Question<'a> {
    pub product: &'a Product,
    pub places: &'a Places,
    /// One card of an open pack, if it is not about the pack as a whole.
    pub pull: Option<Pull>,
}

impl Question<'_> {
    /// How scarce the card is.
    fn answers(&self) -> Option<[(&'static str, String); 2]> {
        let (product, pull) = (self.product, self.pull?);
        let card = &product.cards[pull.card];
        let mut odds = one_in(product.copies_per_pack(pull.card, pull.finish));
        if product.is_estimate(pull.card, pull.finish) {
            odds += " (estimate)";
        }
        let kinds = product.slot_odds(pull.slot).into_iter();
        let mut alike = kinds.filter(|kind| {
            (kind.treatment, kind.rarity, kind.finish)
                == (&card.treatment, card.rarity, pull.finish)
        });
        let alike = alike.next().map_or(0.0, |kind| kind.chance);
        Some([
            ("This exact card", odds),
            ("Its kind in this slot", percent(alike)),
        ])
    }

    fn mark(&self, slot: usize) -> Option<Mark> {
        Mark::of(self.places.best(slot))
    }

    /// The name of a slot, with its sign and the number of its cards.
    fn title(&self, slot: usize, size: f32) -> LayoutJob {
        let Slot { label, count, .. } = &self.product.slots[slot];
        let mut title = LayoutJob::default();
        let mut write = |text: &str, colour| {
            title.append(text, 0.0, TextFormat::simple(theme::bold(size), colour));
        };
        if let Some(mark) = self.mark(slot) {
            write(&format!("{} ", mark.sign()), mark.colour());
        }
        match count {
            1 => write(label, theme::INK),
            _ => write(&format!("{count} × {label}"), theme::INK),
        }
        title
    }
}

/// Shows the odds while the mouse is over an "i", as far as they fit on the screen.
pub fn hint<'a>(over: &Response, question: impl FnOnce() -> Question<'a>) {
    let tooltip = Tooltip::for_enabled(over).gap(8.0).width(f32::INFINITY);
    tooltip.show(|ui| overview(ui, &question()));
}

/// All odds in a few columns without any scrolling.
fn overview(ui: &mut Ui, question: &Question<'_>) {
    const GAP: f32 = 26.0;
    let screen = ui.ctx().content_rect().size();
    let width = (screen.x - 60.0).min(290.0);
    let title = |ui: &mut Ui, text: &str| {
        ui.label(RichText::new(text).font(theme::serif(17.0)));
    };
    if let (Some(pull), Some(answers)) = (question.pull, question.answers()) {
        ui.set_width(width);
        title(ui, &question.product.cards[pull.card].name);
        for (what, odds) in answers {
            ui.label(format!("{what}: {odds}"));
        }
        ui.add_space(4.0);
        return Block::new(ui, question, pull.slot, width).show(ui, width);
    }

    let slots = 0..question.product.slots.len();
    let blocks: Vec<Block> = slots
        .map(|slot| Block::new(ui, question, slot, width))
        .collect();
    let most = (((screen.x - 60.0) / (width + GAP)) as usize).clamp(1, 3);
    let columns = (1..=most).map(|count| in_columns(&blocks, count));
    let height = |columns: &[Range<usize>]| {
        let column = |range: &Range<usize>| blocks[range.clone()].iter().map(|block| block.height);
        columns
            .iter()
            .map(|range| column(range).sum())
            .fold(0.0, f32::max)
    };
    let fitting = columns
        .into_iter()
        .find(|columns| height(columns) < screen.y - 150.0);
    let Some(columns) = fitting else {
        ui.label("Click to see the odds.");
        return;
    };
    let count = columns.len() as f32;
    ui.set_width(count * width + (count - 1.0) * GAP);
    title(ui, "What is in every pack");
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for range in columns {
            ui.vertical(|ui| {
                ui.set_width(width);
                for block in &blocks[range] {
                    block.show(ui, width);
                }
            });
        }
    });
    let more = RichText::new("Click for the notes and sources.").small();
    ui.label(more.color(theme::INK_DIM));
}

/// Breaks a list into columns that are about equally high.
fn in_columns(blocks: &[Block], count: usize) -> Vec<Range<usize>> {
    let total: f32 = blocks.iter().map(|block| block.height).sum();
    let mut columns = Vec::new();
    let (mut start, mut above) = (0, 0.0);
    for (i, block) in blocks.iter().enumerate() {
        // A block goes to where most of it would be if all columns were one.
        let end = (columns.len() + 1) as f32 * total / count as f32;
        if above + 0.5 * block.height > end && i > start {
            columns.push(start..i);
            start = i;
        }
        above += block.height;
    }
    columns.push(start..blocks.len());
    columns
}

/// The odds of one slot, in small letters.
struct Block {
    title: Arc<Galley>,
    /// What it can hold, and how likely that is.
    lines: Vec<(Arc<Galley>, Arc<Galley>)>,
    height: f32,
}

impl Block {
    const BELOW_TITLE: f32 = 3.0;
    const BELOW: f32 = 12.0;

    fn new(ui: &Ui, question: &Question<'_>, slot: usize, width: f32) -> Self {
        let painter = ui.painter();
        let mut title = question.title(slot, 14.0);
        title.wrap = TextWrapping::wrap_at_width(width);
        let title = painter.layout_job(title);
        let font = theme::body(13.0);
        let line = |(text, chance, colour): (String, String, Color32)| {
            let chance = painter.layout_no_wrap(chance, font.clone(), theme::INK);
            let room = width - chance.size().x - 12.0;
            (painter.layout(text, font.clone(), colour, room), chance)
        };
        let lines: Vec<_> = kinds(question.product, slot).map(line).collect();
        let text = lines.iter().map(|(text, _)| text.size().y).sum::<f32>();
        let height = title.size().y + Self::BELOW_TITLE + text + Self::BELOW;
        Self {
            title,
            lines,
            height,
        }
    }

    fn show(&self, ui: &mut Ui, width: f32) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), Sense::hover());
        response.widget_info(|| {
            WidgetInfo::labeled(accesskit::Role::Label, true, self.title.text().to_owned())
        });
        let painter = ui.painter();
        painter.galley(rect.min, self.title.clone(), theme::INK);
        let mut top = rect.top() + self.title.size().y + Self::BELOW_TITLE;
        for (text, chance) in &self.lines {
            painter.galley(pos2(rect.left(), top), text.clone(), theme::INK);
            let left = rect.right() - chance.size().x;
            painter.galley(pos2(left, top), chance.clone(), theme::INK);
            top += text.size().y;
        }
    }
}

/// What a slot can hold in words, how likely each is, and in which colour to say it.
fn kinds(product: &Product, slot: usize) -> impl Iterator<Item = (String, String, Color32)> {
    let finishes = product.slot_odds(slot).into_iter().map(|kind| kind.finish);
    // Saying "traditional foil" on every line only helps if some lines differ.
    let varied = finishes.collect::<HashSet<_>>().len() > 1;
    product.slot_odds(slot).into_iter().map(move |line| {
        let mut text = kind(line.treatment, line.rarity);
        if varied {
            text = format!("{text}, {}", line.finish.label().to_lowercase());
        }
        let mut chance = percent(line.chance);
        if line.estimate {
            chance = format!("about {chance}");
        }
        (text, chance, theme::rarity(line.rarity))
    })
}

/// Shows all odds on top of everything else. Returns false once the player closes them.
pub fn window(ctx: &Context, question: &Question<'_>) -> bool {
    let screen = ctx.content_rect().size();
    let width = (screen.x - 64.0).min(560.0);
    let id = Id::unique("odds");
    let area = Modal::default_area(id).default_height(screen.y);
    let frame = Frame::popup(&ctx.global_style()).inner_margin(Margin::symmetric(20, 16));
    // egui would only darken the part of a phone's screen that is free of its bars.
    let whole = ctx.viewport_rect();
    let mut behind = ctx.layer_painter(LayerId::new(Order::Middle, id.with("behind")));
    behind.set_clip_rect(whole);
    behind.rect_filled(whole, 0.0, Color32::from_black_alpha(100));
    let modal = Modal::new(id).area(area).frame(frame);
    let modal = modal.backdrop_color(Color32::TRANSPARENT).show(ctx, |ui| {
        ui.set_width(width);
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Odds").font(theme::serif(24.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("Close").clicked();
            });
        });
        let Product {
            set,
            kind,
            contents,
            ..
        } = question.product;
        ui.label(RichText::new(format!("{set} {kind}: {contents}")).color(theme::INK_DIM));
        ui.add_space(8.0);
        ScrollArea::vertical()
            .max_height(screen.y - 190.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(width - 14.0);
                if let (Some(pull), Some(answers)) = (question.pull, question.answers()) {
                    let name = &question.product.cards[pull.card].name;
                    ui.label(RichText::new(name).font(theme::bold(15.0)));
                    for (what, odds) in answers {
                        ui.label(format!("{what}: {odds}"));
                    }
                    ui.add_space(8.0);
                }
                legend(ui, question);
                slots(ui, question);
                notes(ui, question.product);
            });
        close
    });
    !(modal.inner || modal.should_close())
}

/// Explains the signs in front of the slots, as far as this pack has them.
fn legend(ui: &mut Ui, question: &Question<'_>) {
    let slots = 0..question.product.slots.len();
    let marks: Vec<Mark> = slots.filter_map(|slot| question.mark(slot)).collect();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 2.0);
        for (mark, meaning) in [
            (Mark::Hit, "the hit slot, with the scarcest cards"),
            (Mark::Rare, "always rare or better"),
            (Mark::Perhaps, "rare or better now and then"),
            (Mark::Token, "the token"),
        ] {
            if !marks.contains(&mark) {
                continue;
            }
            let mut text = LayoutJob::default();
            let sign = TextFormat::simple(theme::body(13.0), mark.colour());
            text.append(mark.sign(), 0.0, sign);
            let words = TextFormat::simple(theme::body(13.0), theme::INK_DIM);
            text.append(meaning, 5.0, words);
            ui.add(Label::new(text).extend());
        }
    });
}

fn slots(ui: &mut Ui, question: &Question<'_>) {
    let product = question.product;
    let mut draws = product.slots.iter().flat_map(|slot| &slot.draws);
    let has_foils = draws.any(|draw| draw.finish != Finish::Nonfoil);
    for slot in 0..product.slots.len() {
        ui.add_space(10.0);
        ui.label(question.title(slot, 15.0));
        let odds = product.slot_odds(slot);
        let same_finish = odds.iter().all(|kind| kind.finish == odds[0].finish);
        if same_finish && has_foils {
            let finish = odds[0].finish.label();
            ui.label(RichText::new(finish).small().color(theme::INK_DIM));
        }
        for (line, (text, chance, colour)) in odds.iter().zip(kinds(product, slot)) {
            bar(ui, &text, &chance, line.chance as f32, colour);
        }
    }
}

fn bar(ui: &mut Ui, label: &str, value: &str, share: f32, colour: Color32) {
    let font = theme::body(14.0);
    let width = ui.available_width();
    let painter = ui.painter();
    let right = painter.layout_no_wrap(value.to_owned(), font.clone(), theme::INK);
    // On a phone, a long one needs a second line.
    let room = width - right.size().x - 16.0;
    let left = painter.layout(label.to_owned(), font, theme::INK, room);
    let size = vec2(width, 25.0 + left.size().y - right.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| {
        let role = accesskit::Role::Label;
        WidgetInfo::labeled(role, true, format!("{label}: {value}"))
    });
    let painter = ui.painter();
    let top = rect.top() + 9.5 - 0.5 * right.size().y;
    painter.galley(pos2(rect.left(), top), left, theme::INK);
    let start = rect.right() - right.size().x;
    painter.galley(pos2(start, top), right, theme::INK);
    let track = rect
        .with_min_y(rect.bottom() - 4.0)
        .with_max_y(rect.bottom() - 1.0);
    let corners = CornerRadius::same(1);
    painter.rect_filled(track, corners, theme::MAT_LINE.gamma_multiply(0.14));
    let filled = track.with_max_x(track.left() + (track.width() * share).max(2.0));
    painter.rect_filled(filled, corners, colour);
}

fn notes(ui: &mut Ui, product: &Product) {
    ui.add_space(18.0);
    let line = Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(0.25));
    ui.painter()
        .hline(ui.max_rect().x_range(), ui.cursor().top(), line);
    ui.add_space(12.0);
    for note in &product.notes {
        ui.label(RichText::new(note).size(14.0).color(theme::INK_DIM));
        ui.add_space(4.0);
    }
    ui.add_space(6.0);
    ui.label(RichText::new("Sources").font(theme::bold(14.0)));
    for source in &product.sources {
        let label = RichText::new(&source.label).size(14.0);
        ui.add(Hyperlink::from_label_and_url(label, &source.url).open_in_new_tab(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odds_read_naturally() {
        assert_eq!(one_in(1.0 / 121.0), "1 in 121 packs");
        assert_eq!(one_in(0.0002), "1 in 5,000 packs");
        assert_eq!(one_in(0.529), "1 in 1.9 packs");
        assert_eq!(one_in(0.5), "1 in 2 packs");
        assert_eq!(one_in(3.25), "3.2 per pack");
        assert_eq!(percent(0.598_71), "59.9%");
        assert_eq!(percent(0.0002), "0.02%");
        assert_eq!(percent(0.000_015_3), "0.0015%");
        assert_eq!(percent(0.000_000_294), "0.000029%");
        assert_eq!(
            kind("Extended art", Rarity::Mythic),
            "Extended art mythic rare"
        );
        assert_eq!(kind("Spellcraft land", Rarity::Land), "Spellcraft land");
        assert_eq!(kind("Timeshifted", Rarity::Special), "Timeshifted");
        assert_eq!(kind("", Rarity::Land), "Basic land");
    }
}
