//! Puts odds into words, and shows every rate a booster is built on.

use eframe::egui::{
    Align, Context, CornerRadius, Frame, Hyperlink, Id, Layout, Margin, Modal, RichText,
    ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};
use mishrip_core::{Finish, Product, Rarity};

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

fn thousands(number: u64) -> String {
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

/// Shows the odds on top of everything else. Returns false once the player closes them.
pub fn window(ctx: &Context, product: &Product) -> bool {
    let screen = ctx.content_rect().size();
    let width = (screen.x - 64.0).min(560.0);
    let id = Id::unique("odds");
    let area = Modal::default_area(id).default_height(screen.y);
    let frame = Frame::popup(&ctx.global_style()).inner_margin(Margin::symmetric(20, 16));
    let modal = Modal::new(id).area(area).frame(frame).show(ctx, |ui| {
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
        } = product;
        ui.label(RichText::new(format!("{set} {kind}: {contents}")).color(theme::INK_DIM));
        ui.add_space(8.0);
        ScrollArea::vertical()
            .max_height(screen.y - 190.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(width - 14.0);
                slots(ui, product);
                notes(ui, product);
            });
        close
    });
    !(modal.inner || modal.should_close())
}

fn slots(ui: &mut Ui, product: &Product) {
    let mut draws = product.slots.iter().flat_map(|slot| &slot.draws);
    let has_foils = draws.any(|draw| draw.finish != Finish::Nonfoil);
    for (i, slot) in product.slots.iter().enumerate() {
        let title = match slot.count {
            1 => slot.label.clone(),
            count => format!("{count} × {}", slot.label),
        };
        ui.add_space(10.0);
        ui.label(RichText::new(title).font(theme::bold(15.0)));
        let odds = product.slot_odds(i);
        // Saying "traditional foil" on every line only helps if some lines differ.
        let same_finish = odds.iter().all(|kind| kind.finish == odds[0].finish);
        if same_finish && has_foils {
            let finish = odds[0].finish.label();
            ui.label(RichText::new(finish).small().color(theme::INK_DIM));
        }
        for line in odds {
            let mut text = kind(line.treatment, line.rarity);
            if !same_finish {
                text = format!("{text}, {}", line.finish.label().to_lowercase());
            }
            let mut chance = percent(line.chance);
            if line.estimate {
                chance = format!("estimated {chance}");
            }
            let colour = theme::rarity(line.rarity);
            bar(ui, &text, &chance, line.chance as f32, colour);
        }
    }
}

fn bar(ui: &mut Ui, label: &str, value: &str, share: f32, colour: eframe::egui::Color32) {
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
        let role = eframe::egui::accesskit::Role::Label;
        eframe::egui::WidgetInfo::labeled(role, true, format!("{label}: {value}"))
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
