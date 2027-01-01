//! What the game has to say about itself, and how it is played.

use eframe::egui::{Align, Hyperlink, Layout, RichText, Ui, UiBuilder, vec2};

use crate::buttons::{self, FINGER};
use crate::signs::{self, Mark};
use crate::theme;

/// Required by the Wizards of the Coast Fan Content Policy, in Wizards' own words.
const FAN_CONTENT: &str = "mishrip is unofficial Fan Content permitted under the Fan Content \
    Policy. Not approved/endorsed by Wizards. Portions of the materials used are property of \
    Wizards of the Coast. ©Wizards of the Coast LLC.";
const SCRYFALL: &str =
    "Card data, pictures and prices come from Scryfall, which does not endorse mishrip.";

const LINKS: [(&str, &str); 2] = [
    (
        "Fan Content Policy",
        "https://company.wizards.com/en/legal/fancontentpolicy",
    ),
    ("Scryfall", "https://scryfall.com"),
];

/// How it is played with a finger, and with a mouse and keys.
const SAVE: &str =
    "Press the bookmark next to its price. The one above the shelf leads to all saved cards.";
const WITH_FINGERS: &[(&str, &str)] = &[
    ("Tear a pack open", "Drag across its top, or tap it."),
    ("See the next card", "Tap the card."),
    ("Look back", "Slide a finger along the row of cards."),
    ("Turn a card", "Drag anywhere. A flick turns it over."),
    ("Save a card", SAVE),
    ("Go back", "Press “Other packs”."),
];
const WITH_KEYS: &[(&str, &str)] = &[
    (
        "Tear a pack open",
        "Drag across its top, click it, or press Space.",
    ),
    ("See the next card", "Click the card, or press Space."),
    (
        "Look back",
        "Click a card in the row, or press the left arrow.",
    ),
    (
        "Turn a card",
        "Drag anywhere on the mat. A flick or F turns it over.",
    ),
    ("Save a card", SAVE),
    ("Go back", "Press “Other packs”, or Esc."),
    (
        "Turn the sound off or on",
        "Press the loudspeaker, or the M key.",
    ),
];

/// The notice in small letters, as it stands at the end of a page.
pub fn notice(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
    let small = |text: &str| RichText::new(text).size(11.0).color(theme::INK_DIM);
    ui.horizontal_wrapped(|ui| {
        ui.label(small(FAN_CONTENT));
        ui.label(small(SCRYFALL));
        for (name, url) in LINKS {
            let link = Hyperlink::from_label_and_url(small(name).underline(), url);
            // In the same tab, the pack on the table would be gone.
            ui.add(link.open_in_new_tab(true));
        }
    });
}

/// What can be turned on and off here, and whether it is on.
#[derive(Clone, Copy, Debug)]
pub struct Switches {
    pub oracle: bool,
    /// Nothing where a card cannot feel how it is tilted.
    pub tilt: Option<bool>,
    /// Whether the phone does not allow that yet.
    pub tilt_is_missing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Oracle,
    Tilt,
}

/// All of it, for a sheet of its own. Returns which switch was pressed.
pub fn contents(ui: &mut Ui, with_fingers: bool, switches: Switches) -> Option<Switch> {
    let mut pressed = None;
    let title = |ui: &mut Ui, text: &str| {
        ui.label(RichText::new(text).font(theme::bold(16.0)));
        ui.add_space(6.0);
    };
    ui.spacing_mut().item_spacing.y = 1.0;
    let about = "Every pack holds a great card, and you know which. Good for trying things out.";
    if buttons::switch(ui, "Oracle mode", about, switches.oracle, theme::ORACLE) {
        pressed = Some(Switch::Oracle);
    }
    ui.add_space(14.0);
    if let Some(on) = switches.tilt {
        let about = match switches.tilt_is_missing {
            true => "Hold anywhere and tilt the phone. You have to allow the sensors.",
            false => "Hold anywhere and tilt the phone.",
        };
        if buttons::switch(ui, "Tilt to shine", about, on, theme::BLADE_EDGE) {
            pressed = Some(Switch::Tilt);
        }
        ui.add_space(14.0);
    }
    ui.add_space(6.0);
    title(ui, "How to play");
    for (what, how) in match with_fingers {
        true => WITH_FINGERS,
        false => WITH_KEYS,
    } {
        ui.label(RichText::new(*what).size(14.0).color(theme::BLADE));
        ui.label(*how);
        ui.add_space(8.0);
    }
    ui.add_space(12.0);

    title(ui, "The signs in the row of cards");
    for (mark, meaning) in Mark::ALL {
        let (_, line) = ui.allocate_space(vec2(ui.available_width(), 24.0));
        let middle = line.left_center() + vec2(8.0, 0.0);
        let font = theme::body(15.0);
        signs::paint(ui.painter(), mark.sign(), font, middle, mark.colour());
        let words = line.with_min_x(line.left() + 26.0);
        let words = UiBuilder::new()
            .max_rect(words)
            .layout(Layout::left_to_right(Align::Center));
        ui.new_child(words).label(meaning);
    }
    ui.add_space(20.0);

    title(ui, "Fan content");
    let dim = |text: &str| RichText::new(text).size(14.0).color(theme::INK_DIM);
    ui.label(dim(FAN_CONTENT));
    ui.add_space(6.0);
    ui.label(dim(SCRYFALL));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        // A finger needs some room between them.
        ui.set_height(FINGER);
        ui.spacing_mut().item_spacing.x = 28.0;
        for (name, url) in LINKS {
            let link = Hyperlink::from_label_and_url(RichText::new(name).size(15.0), url);
            ui.add(link.open_in_new_tab(true));
        }
    });
    let version = concat!("mishrip ", env!("CARGO_PKG_VERSION"));
    ui.label(RichText::new(version).size(12.0).color(theme::INK_DIM));
    ui.add_space(8.0);
    pressed
}
