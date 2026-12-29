//! Buttons. Those with words are keys that lie on the mat like the packs, and sink in under a
//! finger. The others are no more than an icon, with more room around it than can be seen.

use std::f32::consts::PI;

use eframe::egui::{
    Color32, CornerRadius, CursorIcon, Event, FontId, Id, Painter, Pos2, Rect, Response, Sense,
    Shadow, Shape, Stroke, StrokeKind, TouchPhase, Ui, Vec2, WidgetInfo, accesskit::Role, lerp,
    pos2, vec2,
};

use crate::layout::Screen;
use crate::signs;
use crate::theme;

/// The least that a finger needs, whatever a button looks like.
pub const FINGER: f32 = 48.0;

/// A finger that slips off a button by less than this still means it.
const SLIP: f32 = 10.0;

/// Where a finger may press a button that looks lower than that.
fn for_finger(place: Rect) -> Rect {
    place.expand2(vec2(0.0, 0.5 * (FINGER - place.height()).max(0.0)))
}

/// Stands on a button, next to its words or instead of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The shelf.
    Packs,
    /// All cards next to each other.
    Cards,
    /// The other side of a card.
    Flip,
    Info,
    Sound,
    Silence,
    Again,
    Close,
    /// Somebody can see what is going to happen.
    Eye,
    /// The bookmark of a card that could be saved, and of one that is.
    Save,
    Saved,
}

impl Icon {
    /// Paints it in a square around a point. All of them are drawn on squares of 24 by 24.
    pub fn paint(self, painter: &Painter, middle: Pos2, size: f32, colour: Color32) {
        let scale = size / 24.0;
        let at = |x: f32, y: f32| middle + scale * vec2(x - 12.0, y - 12.0);
        let line = Stroke::new(1.8 * scale, colour);
        let path = |points: &[(f32, f32)]| {
            let points: Vec<Pos2> = points.iter().map(|&(x, y)| at(x, y)).collect();
            // egui cuts lines off where they end.
            for end in [points.first(), points.last()].into_iter().flatten() {
                painter.circle_filled(*end, 0.5 * line.width, colour);
            }
            painter.add(Shape::line(points, line));
        };
        let card = |left, top, right, bottom| {
            let card = Rect::from_min_max(at(left, top), at(right, bottom));
            let corners = CornerRadius::same((1.2 * scale).round() as u8);
            painter.rect_stroke(card, corners, line, StrokeKind::Middle);
        };
        // Part of an ellipse, from one angle to another. 0 is on the right, and it goes on clockwise.
        let arc = |(x, y): (f32, f32), (across, down): (f32, f32), from: f32, to: f32| {
            let point = |i| {
                let (sin, cos) = lerp(from..=to, i as f32 / 24.0).sin_cos();
                (x + across * cos, y + down * sin)
            };
            path(&(0..=24).map(point).collect::<Vec<_>>());
        };
        match self {
            Self::Packs => {
                // Their ends are crimped, and one looks out from behind the other.
                const TOP: [f32; 9] = [5.0, 3.4, 5.0, 3.4, 5.0, 3.4, 5.0, 3.4, 5.0];
                let crimped = |from: f32, to: f32, teeth: &[f32]| {
                    let step = (to - from) / (teeth.len() - 1) as f32;
                    let tooth = |(i, y): (usize, &f32)| (from + step * i as f32, *y);
                    let top: Vec<_> = teeth.iter().enumerate().map(tooth).collect();
                    let bottom = top.iter().rev().map(|(x, y)| (*x, 24.0 - y)).collect();
                    [top, bottom].concat()
                };
                let mut front = crimped(2.2, 14.2, &TOP);
                front.push(front[0]);
                path(&front);
                path(&crimped(17.0, 21.8, &TOP[1..5]));
            }
            Self::Cards => {
                for (left, top) in [(4.6, 3.0), (13.4, 3.0), (4.6, 13.2), (13.4, 13.2)] {
                    card(left, top, left + 6.0, top + 7.8);
                }
            }
            Self::Flip => {
                // One half of a card, and what it looks like on the other side of an axis.
                path(&[(8.6, 5.0), (3.4, 5.0), (3.4, 19.0), (8.6, 19.0)]);
                path(&[(12.0, 2.2), (12.0, 21.8)]);
                for (x, y) in [(15.8, 5.0), (20.6, 5.0), (20.6, 9.7), (20.6, 14.3)] {
                    path(&[(x, y)]);
                    path(&[(x, 24.0 - y)]);
                }
            }
            Self::Info => {
                painter.circle_stroke(middle, 9.4 * scale, line);
                let font = theme::serif(14.0 * scale);
                signs::paint(painter, "i", font, middle, colour);
            }
            Self::Sound | Self::Silence => {
                let cone = [(8.0, 9.0), (12.4, 5.0), (12.4, 19.0), (8.0, 15.0)];
                let cone = cone.iter().map(|&(x, y)| at(x, y)).collect();
                painter.add(Shape::convex_polygon(cone, colour, Stroke::NONE));
                let back = Rect::from_min_max(at(3.4, 9.0), at(8.0, 15.0));
                painter.rect_filled(back, 0.0, colour);
                if self == Self::Sound {
                    arc((12.4, 12.0), (3.9, 3.9), -0.28 * PI, 0.28 * PI);
                    arc((12.4, 12.0), (7.9, 7.9), -0.28 * PI, 0.28 * PI);
                } else {
                    path(&[(15.8, 9.4), (21.0, 14.6)]);
                    path(&[(21.0, 9.4), (15.8, 14.6)]);
                }
            }
            Self::Again => {
                arc((12.0, 12.4), (7.8, 7.8), -0.32 * PI, 1.42 * PI);
                path(&[(17.2, 2.6), (16.6, 6.4), (12.6, 6.0)]);
            }
            Self::Close => {
                path(&[(6.4, 6.4), (17.6, 17.6)]);
                path(&[(17.6, 6.4), (6.4, 17.6)]);
            }
            Self::Eye => {
                let lid = |up: f32| -> Vec<_> {
                    let along = (0..=16).map(|i| i as f32 / 16.0);
                    let point = |t: f32| (2.0 + 20.0 * t, 12.0 - up * (PI * t).sin());
                    along.map(point).collect()
                };
                path(&lid(6.6));
                path(&lid(-6.6));
                painter.circle_filled(middle, 3.3 * scale, colour);
            }
            Self::Save | Self::Saved => {
                let bookmark = [
                    (6.2, 3.4),
                    (17.8, 3.4),
                    (17.8, 20.4),
                    (12.0, 15.8),
                    (6.2, 20.4),
                ];
                if self == Self::Saved {
                    // egui only fills what has no notch.
                    let half = |edge: f32| [(edge, 3.4), (12.0, 3.4), (12.0, 15.8), (edge, 20.4)];
                    for half in [half(6.2), half(17.8)] {
                        let half = half.iter().map(|&(x, y)| at(x, y)).collect();
                        painter.add(Shape::convex_polygon(half, colour, Stroke::NONE));
                    }
                }
                path(&[&bookmark[..], &bookmark[..1]].concat());
            }
        }
    }
}

/// Whether a button was pressed. Thumbs roll and rest on it, which egui takes for the start of a
/// drag, so what counts here is where they lift.
pub fn is_pressed(ui: &Ui, button: &Response) -> bool {
    // The phone takes a finger away that goes home from the edge of the screen, for example.
    let is_taken = |event: &Event| {
        let phase = TouchPhase::Cancel;
        matches!(event, Event::Touch { phase: found, .. } if *found == phase)
    };
    let is_lifted = button.drag_stopped() && is_on(button);
    let is_lifted = is_lifted && !ui.input(|input| input.events.iter().any(is_taken));
    button.clicked() || button.long_touched() || is_lifted
}

/// Whether a button is being held down. In a list, a finger may also be about to scroll, which
/// takes a moment to find out.
pub fn is_held(ui: &Ui, button: &Response) -> bool {
    const MOMENT: f64 = 0.08;
    if !button.is_pointer_button_down_on() || !is_on(button) {
        return false;
    }
    let in_list = !button.sense.senses_drag();
    let (now, since) = ui.input(|input| (input.time, input.pointer.press_start_time()));
    let is_new = since.is_some_and(|since| now - since < MOMENT);
    !(in_list && is_new && ui.input(|input| input.any_touches()))
}

/// Whether the finger that came down on a button is still there.
fn is_on(button: &Response) -> bool {
    let finger = button.interact_pointer_pos();
    finger.is_some_and(|finger| button.rect.expand(SLIP).contains(finger))
}

/// How a button reacts, each from 0 to 1.
struct Feel {
    /// How far it is pressed down.
    down: f32,
    /// How much the mouse or the Tab key brings it out.
    lit: f32,
}

impl Feel {
    fn of(ui: &Ui, button: &Response) -> Self {
        /// Quick taps can be over before the next frame, so it stays down for a moment.
        const MOMENT: f64 = 0.09;
        let ctx = ui.ctx();
        let now = ui.input(|input| input.time);
        let last = button.id.with("last pressed");
        let is_held = is_held(ui, button);
        if is_held || is_pressed(ui, button) {
            ui.data_mut(|data| data.insert_temp(last, now));
        }
        let since = ui.data(|data| data.get_temp::<f64>(last));
        let is_down = since.is_some_and(|since| now - since < MOMENT);
        if is_down && !is_held {
            ctx.request_repaint();
        }
        let is_lit = button.hovered() || button.has_focus();
        let turn =
            |what: &str, on, seconds| ctx.animate_bool_with_time(button.id.with(what), on, seconds);
        Self {
            down: turn("down", is_down, 0.05),
            lit: turn("lit", is_lit, 0.12),
        }
    }
}

/// A button with words on it.
#[derive(Clone, Copy, Debug)]
pub struct Key<'a> {
    words: &'a str,
    icon: Option<Icon>,
    /// It is the one on the screen that matters most.
    main: bool,
}

impl<'a> Key<'a> {
    /// How far its edge can be seen while it is not pressed.
    const EDGE: f32 = 3.0;

    pub const fn main(words: &'a str) -> Self {
        Self {
            words,
            icon: None,
            main: true,
        }
    }

    pub const fn quiet(words: &'a str, icon: Icon) -> Self {
        Self {
            words,
            icon: Some(icon),
            main: false,
        }
    }

    /// Without any icon.
    pub const fn plain(words: &'a str) -> Self {
        Self {
            words,
            icon: None,
            main: false,
        }
    }

    /// How wide it is with everything on one line.
    pub fn width(&self, ui: &Ui, height: f32) -> f32 {
        let words = width_of(ui, self.words, self.font(height));
        let icon = self.icon.map_or(0.0, |_| icon_size(height) + GAP);
        (words + icon + 0.76 * height).ceil()
    }

    fn font(&self, height: f32) -> FontId {
        let size = (0.33 * height).clamp(15.0, 18.0);
        if self.main {
            theme::bold(size)
        } else {
            theme::bold(size - 1.0)
        }
    }

    /// Puts it in its place, `ready` to be pressed or still on its way there, from 0 to 1.
    /// Returns whether it was pressed.
    pub fn show(&self, ui: &Ui, place: Rect, ready: f32) -> bool {
        // The main one keeps the keyboard when it changes its words.
        let id = match self.main {
            true => Id::unique("main key"),
            false => ui.scope_id().with(self.words),
        };
        let is_ready = ready > 0.5;
        let sense = match is_ready {
            true => Sense::click_and_drag(),
            false => Sense::hover(),
        };
        let button = ui.interact(for_finger(place), id, sense);
        button.widget_info(|| WidgetInfo::labeled(Role::Button, is_ready, self.words));
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(lerp(0.4..=1.0, ready));
        self.paint(ui, &painter, place, &Feel::of(ui, &button));
        focus_ring(ui.painter(), &button, place);
        let is_pressed = is_ready && is_pressed(ui, &button);
        button.on_hover_cursor(CursorIcon::PointingHand);
        is_pressed
    }

    fn paint(&self, ui: &Ui, painter: &Painter, place: Rect, feel: &Feel) {
        let corners = CornerRadius::same((0.24 * place.height()).min(14.0) as u8);
        let (top, edge, ink) = match self.main {
            true => (theme::BLADE, theme::BLADE_EDGE, theme::MAT),
            false => (theme::KEY, theme::KEY_EDGE, theme::INK),
        };
        let shadow = Shadow {
            offset: [0, 2],
            blur: 9,
            spread: 0,
            color: Color32::from_black_alpha((90.0 * (1.0 - 0.6 * feel.down)) as u8),
        };
        painter.add(shadow.as_shape(place, corners));
        let down = Self::EDGE * feel.down;
        let face = place
            .with_max_y(place.bottom() - Self::EDGE)
            .translate(vec2(0.0, down));
        painter.rect_filled(place.with_min_y(face.top()), corners, edge);
        let top = top
            .lerp_to_gamma(Color32::WHITE, 0.10 * feel.lit * (1.0 - feel.down))
            .lerp_to_gamma(Color32::BLACK, 0.10 * feel.down);
        painter.rect_filled(face, corners, top);
        // The lamp above the table catches its upper rim.
        let rim = painter.with_clip_rect(face.with_max_y(face.top() + 0.4 * face.height()));
        let light = Stroke::new(1.0, Color32::from_white_alpha(38));
        rim.rect_stroke(face, corners, light, StrokeKind::Inside);

        let Some(icon) = self.icon else {
            let font = fitting(
                ui,
                self.words,
                self.font(place.height()),
                face.width() - 12.0,
            );
            return sign_words(painter, self.words, font, face.center(), ink);
        };
        let size = icon_size(place.height());
        let words = width_of(ui, self.words, self.font(place.height()));
        if size + GAP + words + 16.0 <= face.width() {
            let left = face.center().x - 0.5 * (size + GAP + words);
            let middle = pos2(left + 0.5 * size, face.center().y);
            icon.paint(painter, middle, size, theme::BLADE);
            let middle = pos2(left + size + GAP + 0.5 * words, face.center().y);
            sign_words(painter, self.words, self.font(place.height()), middle, ink);
        } else {
            // On a phone, the words go below the icon.
            let font = fitting(ui, self.words, theme::body(12.5), face.width() - 6.0);
            let middle = face.center() - vec2(0.0, 0.17 * face.height());
            icon.paint(painter, middle, size, theme::BLADE);
            let below = face.center() + vec2(0.0, 0.27 * face.height());
            sign_words(painter, self.words, font, below, ink);
        }
    }
}

/// Between an icon and the words next to it.
const GAP: f32 = 8.0;

fn icon_size(height: f32) -> f32 {
    (0.42 * height).clamp(18.0, 24.0)
}

/// Words with their middle at a point. Unlike with a single sign, all of them stand on the same
/// line, whether they have a tail or not.
fn sign_words(painter: &Painter, words: &str, font: FontId, middle: Pos2, colour: Color32) {
    let words = painter.layout_no_wrap(words.to_owned(), font, colour);
    painter.galley(middle - 0.5 * words.size(), words, colour);
}

/// A font in which a line fits into a width, smaller than the wished one if it has to be.
pub fn fitting(ui: &Ui, text: &str, font: FontId, width: f32) -> FontId {
    let share = (width / width_of(ui, text, font.clone())).min(1.0);
    FontId::new(font.size * share, font.family)
}

pub fn width_of(ui: &Ui, text: &str, font: FontId) -> f32 {
    let line = ui.painter();
    let line = line.layout_no_wrap(text.to_owned(), font, theme::INK);
    line.size().x
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Puts the pack away and goes back to the shelf.
    OtherPacks,
    TearOpen,
    NextCard,
    TurnOver,
    /// Spreads out the whole pack.
    AllCards,
    AnotherPack,
    /// Puts a card into the collection, or takes it out again.
    Save,
    Odds,
    /// Asks Scryfall once more for what it did not send.
    TryAgain,
}

/// A key, what it does, and how ready it is from 0 to 1.
pub type Choice<'a> = (Key<'a>, Action, f32);

/// Leads back to the shelf, from every screen and always on the left.
pub const OTHER_PACKS: Choice<'static> = (
    Key::quiet("Other packs", Icon::Packs),
    Action::OtherPacks,
    1.0,
);

/// What to do next, as keys along the bottom of the screen: the quiet ones, and then the main one.
/// That one always ends in the same place, whatever else there is, so that a thumb can stay there.
pub fn row(
    ui: &Ui,
    place: Rect,
    screen: Screen,
    quiet: &[Choice<'_>],
    main: Choice<'_>,
) -> Option<Action> {
    let widths = quiet.iter().map(|(key, ..)| key.width(ui, screen.key()));
    let (mut places, end) = lay_out(place, screen, &widths.collect::<Vec<_>>());
    places.push(end);
    let mut pressed = None;
    for (&(key, does, ready), place) in quiet.iter().chain([&main]).zip(places) {
        if key.show(ui, place, ready) {
            pressed = Some(does);
        }
    }
    pressed
}

/// Where keys of those widths go, and where the main one does.
fn lay_out(place: Rect, screen: Screen, widths: &[f32]) -> (Vec<Rect>, Rect) {
    const GAP: f32 = 8.0;
    let height = screen.key();
    let top = place.center().y - 0.5 * height;
    let key = |left: f32, width: f32| Rect::from_min_size(pos2(left, top), vec2(width, height));
    match screen {
        Screen::Upright | Screen::Low => {
            let width = (0.2 * place.width()).clamp(66.0, 86.0);
            let mut quiet = Vec::new();
            let mut left = place.left();
            for _ in widths {
                quiet.push(key(left, width));
                left += width + GAP;
            }
            // On its side, a phone is held with both hands, and the right one gets to press this.
            let width = match screen {
                Screen::Low => (place.right() - left).min(300.0),
                _ => place.right() - left,
            };
            (quiet, key(place.right() - width, width))
        }
        Screen::Wide => {
            let main = key(place.center().x - 120.0, 240.0);
            let quiet = widths.iter().enumerate().map(|(i, &width)| match i {
                0 => key(main.left() - GAP - width, width),
                _ => key(main.right() + GAP, width),
            });
            (quiet.collect(), main)
        }
    }
}

/// Which one of a few things that exclude each other. Returns the one that was pressed.
pub fn choice(ui: &Ui, place: Rect, names: &[String], current: usize) -> Option<usize> {
    let painter = ui.painter();
    let corners = CornerRadius::same((0.26 * place.height()).min(14.0) as u8);
    painter.rect_filled(place, corners, Color32::from_black_alpha(70));
    let line = Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(0.16));
    painter.rect_stroke(place, corners, line, StrokeKind::Inside);

    let inside = place.shrink(3.0);
    let width = inside.width() / names.len() as f32;
    let part = |i: f32| {
        let left = inside.left() + width * i;
        Rect::from_min_size(pos2(left, inside.top()), vec2(width, inside.height()))
    };
    let id = ui.scope_id().with("choice");
    let slide = ui
        .ctx()
        .animate_value_with_time(id.with("slide"), current as f32, 0.14);
    let mark = part(slide);
    let round = CornerRadius::same((0.24 * inside.height()).min(12.0) as u8);
    painter.rect_filled(mark, round, theme::KEY_EDGE);
    painter.rect_filled(mark.with_max_y(mark.bottom() - 2.0), round, theme::KEY);

    let mut pressed = None;
    for (i, name) in names.iter().enumerate() {
        let place = part(i as f32);
        let button = ui.interact(for_finger(place), id.with(i), Sense::click_and_drag());
        button.widget_info(|| {
            WidgetInfo::selected(Role::RadioButton, true, i == current, name.as_str())
        });
        let feel = Feel::of(ui, &button);
        let near = (1.0 - (slide - i as f32).abs()).clamp(0.0, 1.0);
        let colour = theme::INK_DIM
            .lerp_to_gamma(theme::INK, near.max(feel.lit))
            .lerp_to_gamma(theme::BLADE, feel.down);
        let font = theme::bold((0.3 * place.height()).clamp(14.0, 16.0));
        let font = fitting(ui, name, font, width - 8.0);
        let middle = button.rect.center() - vec2(0.0, 1.0);
        sign_words(painter, name, font, middle, colour);
        focus_ring(painter, &button, place.shrink(3.0));
        if is_pressed(ui, &button) {
            pressed = Some(i);
        }
        button.on_hover_cursor(CursorIcon::PointingHand);
    }
    pressed
}

/// A line that turns something on and off, with a few words `about` it. All of the line is a button,
/// and a switch at its end shows how things are. Returns whether it was pressed.
pub fn switch(ui: &mut Ui, name: &str, about: &str, on: bool, colour: Color32) -> bool {
    const SIZE: Vec2 = vec2(46.0, 26.0);
    let width = ui.available_width();
    let room = width - SIZE.x - 18.0;
    let painter = ui.painter();
    let title = painter.layout_no_wrap(name.to_owned(), theme::bold(16.0), theme::INK);
    let about = painter.layout(about.to_owned(), theme::body(14.0), theme::INK_DIM, room);
    let height = title.size().y + 1.0 + about.size().y;
    let (_, place) = ui.allocate_space(vec2(width, height.max(FINGER)));
    let button = ui.interact(place, ui.scope_id().with(name), Sense::click());
    button.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, name));

    let painter = ui.painter();
    let corner = pos2(place.left(), place.center().y - 0.5 * height);
    let below = corner + vec2(0.0, title.size().y + 1.0);
    painter.galley(corner, title, theme::INK);
    painter.galley(below, about, theme::INK_DIM);

    let feel = Feel::of(ui, &button);
    let way = ui
        .ctx()
        .animate_bool_with_time(button.id.with("way"), on, 0.14);
    let track = pos2(place.right() - 0.5 * SIZE.x, place.center().y);
    let track = Rect::from_center_size(track, SIZE);
    let round = CornerRadius::same((0.5 * SIZE.y) as u8);
    let off = theme::MAT.lerp_to_gamma(theme::KEY, 0.5 * feel.lit);
    painter.rect_filled(track, round, off.lerp_to_gamma(colour, way));
    let line = theme::MAT_LINE.gamma_multiply(0.45 * (1.0 - way));
    painter.rect_stroke(track, round, Stroke::new(1.0, line), StrokeKind::Inside);
    let inside = track.shrink(0.5 * SIZE.y);
    let knob = pos2(lerp(inside.x_range(), way), track.center().y);
    let ink = theme::INK_DIM.lerp_to_gamma(Color32::WHITE, way);
    painter.circle_filled(knob, 0.5 * SIZE.y - 4.0 + 0.8 * feel.down, ink);
    focus_ring(painter, &button, place.expand(4.0));
    button.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A sign that something is not as usual, which can be pressed. It is at the end of a `place`, with
/// the first of its `texts` that there is room for. Returns how wide it is, and whether it was
/// pressed.
pub fn badge(
    ui: &Ui,
    place: Rect,
    (icon, label, colour): (Icon, &str, Color32),
    texts: &[&str],
) -> (f32, bool) {
    const HEIGHT: f32 = 30.0;
    const SIDE: f32 = 9.0;
    const SIGN: f32 = 19.0;
    let font = theme::bold(14.0);
    let width = |text: &str| match text {
        "" => SIGN + 2.0 * SIDE,
        text => SIGN + 6.0 + width_of(ui, text, font.clone()) + 2.0 * SIDE + 3.0,
    };
    let mut texts = texts.iter().copied();
    let text = texts.find(|text| width(text) <= place.width());
    let text = text.unwrap_or_default();
    let right = place.right_center();
    let size = vec2(width(text), HEIGHT);
    let pill = Rect::from_min_size(right - vec2(size.x, 0.5 * size.y), size);

    let room = Rect::from_center_size(pill.center(), vec2(pill.width().max(FINGER), FINGER));
    let button = ui.interact(room, ui.scope_id().with(label), Sense::click_and_drag());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let feel = Feel::of(ui, &button);
    let fill = colour
        .lerp_to_gamma(Color32::WHITE, 0.14 * feel.lit)
        .lerp_to_gamma(Color32::BLACK, 0.18 * feel.down);
    let painter = ui.painter();
    let round = CornerRadius::same((0.5 * HEIGHT) as u8);
    painter.rect_filled(pill, round, fill);
    let line = Stroke::new(1.0, Color32::from_white_alpha(70));
    painter.rect_stroke(pill, round, line, StrokeKind::Inside);
    let middle = pill.left_center() + vec2(SIDE + 0.5 * SIGN, 0.0);
    icon.paint(painter, middle, SIGN, Color32::WHITE);
    let words = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let corner = pos2(middle.x + 0.5 * SIGN + 6.0, middle.y - 0.5 * words.size().y);
    painter.galley(corner, words, Color32::WHITE);
    focus_ring(painter, &button, pill.expand(2.0));
    let is_pressed = is_pressed(ui, &button);
    button.on_hover_cursor(CursorIcon::PointingHand);
    (pill.width(), is_pressed)
}

/// A button that is no more than an icon, with room for a finger around it. Returns it, and whether
/// it was pressed.
pub fn icon(ui: &Ui, icon: Icon, label: &str, place: Rect) -> (Response, bool) {
    let id = ui.scope_id().with(label);
    let button = ui.interact(place, id, Sense::click_and_drag());
    paint_icon(ui, icon, label, place.center(), &button);
    let is_pressed = is_pressed(ui, &button);
    (button.on_hover_cursor(CursorIcon::PointingHand), is_pressed)
}

/// The same next to one of the things in a list, the `i`th, with its `middle` anywhere in `place`.
/// A finger has to be able to scroll from there as well, so only a tap counts.
pub fn icon_in_list(
    ui: &Ui,
    i: usize,
    icon: Icon,
    label: &str,
    middle: Pos2,
    place: Rect,
) -> (Response, bool) {
    let id = ui.scope_id().with((label, i));
    let button = ui.interact(place, id, Sense::click());
    paint_icon(ui, icon, label, middle, &button);
    let button = button.on_hover_cursor(CursorIcon::PointingHand);
    let is_clicked = button.clicked();
    (button, is_clicked)
}

fn paint_icon(ui: &Ui, icon: Icon, label: &str, middle: Pos2, button: &Response) {
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let feel = Feel::of(ui, button);
    let painter = ui.painter();
    let shown = feel.lit.max(feel.down);
    if shown > 0.0 {
        let fill = theme::MAT_LINE.gamma_multiply(0.14 * shown + 0.14 * feel.down);
        painter.circle_filled(middle, 20.0, fill);
    }
    let colour = match icon {
        Icon::Saved => theme::BLADE,
        _ => theme::INK_DIM.lerp_to_gamma(theme::BLADE, shown),
    };
    icon.paint(painter, middle, ICON, colour);
}

/// How large an icon is that stands by itself.
pub const ICON: f32 = 22.0;

/// Shows where the keyboard is, for things egui does not draw itself.
pub fn focus_ring(painter: &Painter, response: &Response, rect: Rect) {
    if response.has_focus() {
        let line = Stroke::new(2.0, theme::BLADE);
        painter.rect_stroke(
            rect.expand(4.0),
            CornerRadius::same(10),
            line,
            StrokeKind::Outside,
        );
    }
}
