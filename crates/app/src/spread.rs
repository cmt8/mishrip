//! The cards of an opened pack: looked at one by one, then spread out on the mat.

use eframe::egui::{
    Align, Align2, Button, Color32, CornerRadius, CursorIcon, Event, Grid, Key, Layout, Painter,
    Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo,
    accesskit::Role,
    epaint::RectShape,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use mishrip_core::{Card, Finish, Product, Pull, Rarity};

use crate::card::{ASPECT, CardView, Pose, outline};
use crate::images::{Images, Picture};
use crate::odds::{one_in, percent};
use crate::theme;

pub struct Spread {
    pulls: Vec<Pull>,
    poses: Vec<Pose>,
    /// How many cards have been revealed.
    seen: usize,
    /// The card held up for a close look. Without one, all cards are spread out.
    focus: Option<usize>,
    /// The card being put down, which passes over the others.
    leaving: Option<usize>,
    hovered: Option<usize>,
    /// The whole pack has been spread out at least once.
    finished: bool,
    drag: Vec2,
    opened_at: f64,
    /// When the latest card was revealed.
    revealed_at: f64,
    /// When the pack was last spread out.
    put_down_at: f64,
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
    pub area: Rect,
    pub time: f64,
}

impl Spread {
    /// Starts with the cards still stacked at `pose`, inside the pack.
    pub fn new(pulls: Vec<Pull>, pose: Pose, time: f64) -> Self {
        let poses = (0..pulls.len()).map(|i| stacked(pose, i)).collect();
        Self {
            pulls,
            poses,
            seen: 1,
            focus: Some(0),
            leaving: None,
            hovered: None,
            finished: false,
            drag: Vec2::ZERO,
            opened_at: time,
            revealed_at: time,
            put_down_at: time,
        }
    }

    /// On to the next card, or to the spread after the last one.
    fn next(&mut self, time: f64) {
        let Some(i) = self.focus else { return };
        if i + 1 == self.pulls.len() {
            return self.put_down(time);
        }
        self.look_at(i + 1);
        if i + 1 == self.seen {
            self.seen += 1;
            self.revealed_at = time;
        }
    }

    fn back(&mut self) {
        if let Some(i) = self.focus.filter(|&i| i > 0) {
            self.look_at(i - 1);
        }
    }

    fn look_at(&mut self, i: usize) {
        self.drag = Vec2::ZERO;
        self.leaving = self.focus;
        self.focus = Some(i);
    }

    /// Spreads out the whole pack.
    fn put_down(&mut self, time: f64) {
        self.drag = Vec2::ZERO;
        self.seen = self.pulls.len();
        self.leaving = self.focus.take();
        self.finished = true;
        self.put_down_at = time;
    }

    /// Moves the cards towards where they belong. Returns whether any is still moving.
    pub fn glide(&mut self, area: Rect, seconds: f32) -> bool {
        let places = Places::new(area, self.pulls.len());
        let mut moving = false;
        for (i, pose) in self.poses.iter_mut().enumerate() {
            let target = match self.focus {
                None => {
                    let mut pose = Pose::new(places.grid[i].center(), places.grid[i].height());
                    if self.hovered == Some(i) {
                        pose.height *= 1.045;
                    }
                    pose
                }
                Some(focus) if i == focus => {
                    let mut pose = Pose::new(places.hero.center(), places.hero.height());
                    pose.center += self.drag;
                    pose.angle = self.drag.x * 0.0005;
                    pose
                }
                Some(_) if i < self.seen => {
                    Pose::new(places.strip[i].center(), places.strip[i].height())
                }
                Some(_) => stacked(Pose::new(places.hero.center(), places.hero.height()), i),
            };
            if self.drag != Vec2::ZERO && self.focus == Some(i) {
                // A card in the hand follows it exactly.
                *pose = target;
            } else if pose.approach(target, seconds) {
                moving = true;
            } else if self.leaving == Some(i) {
                self.leaving = None;
            }
        }
        moving
    }

    pub fn paint(&self, painter: &Painter, table: Table<'_>) {
        let places = Places::new(table.area, self.pulls.len());
        let paint = |i: usize| {
            let pull = &self.pulls[i];
            let card = &table.product.cards[pull.card];
            CardView {
                card,
                finish: pull.finish,
                picture: table.images.get(&card.image),
                time: table.time,
            }
            .paint(painter, self.poses[i]);
        };

        if self.focus.is_some() {
            let faint = 0.22 * theme::progress(table.time, self.opened_at + 0.6, 0.4);
            for slot in &places.strip {
                let line = Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(faint));
                let corners = CornerRadius::same(4);
                painter.rect_stroke(*slot, corners, line, StrokeKind::Inside);
            }
        }
        // Only the top few cards of the stack can peek out.
        for i in (self.seen..self.pulls.len().min(self.seen + 4)).rev() {
            paint(i);
        }
        let on_top = [self.focus, self.leaving, self.hovered];
        for i in (0..self.seen).filter(|&i| !on_top.contains(&Some(i))) {
            paint(i);
        }
        if let Some(i) = self.focus {
            self.paint_glow(painter, table, i);
            paint(i);
        }
        for i in [self.hovered, self.leaving].into_iter().flatten() {
            if self.focus != Some(i) {
                paint(i);
            }
        }
        if self.focus.is_none() {
            for (i, pull) in self.pulls.iter().enumerate() {
                let card = &table.product.cards[pull.card];
                let below = self.poses[i].rect().center_bottom() + vec2(0.0, 7.0);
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

    /// Light from under a good card, and sparks when it is a really scarce one. All of it
    /// stays beneath the card, so the picture is never covered.
    fn paint_glow(&self, painter: &Painter, table: Table<'_>, i: usize) {
        let pull = &self.pulls[i];
        let card = &table.product.cards[pull.card];
        let scarce = is_scarce(table.product, pull);
        if card.rarity < Rarity::Rare && !scarce {
            return;
        }
        let colour = match pull.finish {
            Finish::SilverScroll => Color32::from_rgb(0xdc, 0xe9, 0xf2),
            Finish::GoldStamped => theme::rarity(Rarity::Rare),
            _ => theme::rarity(card.rarity),
        };
        let pose = self.poses[i];
        let rect = pose.rect();
        let fresh = i + 1 == self.seen && !self.finished;
        let age = if fresh {
            theme::progress(table.time, self.revealed_at, GLOW_SECONDS)
        } else {
            1.0
        };
        let burst = (1.0 - age).powi(2);
        let reach = pose.height * (0.05 + 0.16 * (1.0 - burst) * (1.0 - age) + 0.05 * burst);
        painter.add(
            RectShape::filled(
                rect.expand(reach * 0.5),
                CornerRadius::same(24),
                colour.gamma_multiply(0.22 + 0.55 * burst),
            )
            .with_blur_width(reach * 2.0 + 10.0)
            .with_angle(pose.angle),
        );
        if !scarce || age >= 1.0 {
            return;
        }
        let edge = outline(rect, rect.width() * 0.05);
        for spark in 0..46 {
            let (start, out) = edge[(spark * 17) % edge.len()];
            let drift = theme::scatter(spark);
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

        self.hovered = None;
        let Some(focus) = self.focus else {
            for (i, cell) in places.grid.iter().enumerate() {
                let response = ui.interact(*cell, id.with(i), Sense::click());
                self.describe(ui, &response, table.product, i);
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                if response.hovered() || response.has_focus() {
                    self.hovered = Some(i);
                }
                if response.clicked() {
                    self.look_at(i);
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

        let hero = ui.interact(places.hero, id.with("hero"), Sense::click_and_drag());
        self.describe(ui, &hero, table.product, focus);
        let hero = hero.on_hover_and_drag_cursor(CursorIcon::Grab);
        if let Some(drag) = dragged_by(ui, &hero) {
            self.drag = drag;
        }
        let let_go = hero.drag_stopped();
        let far = self.drag.length() > places.hero.width() * 0.28;
        for i in (0..self.seen).filter(|&i| i != focus) {
            let thumbnail = ui.interact(places.strip[i], id.with(i), Sense::click());
            self.describe(ui, &thumbnail, table.product, i);
            if thumbnail
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.look_at(i);
            }
        }

        let action = self.details_ui(ui, table, &places, focus, retry);
        let put_down = escape
            || action == Some(Action::PutDown)
            || (self.finished && (hero.clicked() || forward > 0));
        let by_hand = hero.clicked() || (let_go && far) || action.is_some();
        // A slow frame can bring several presses at once.
        let steps = forward + right + usize::from(by_hand);
        if put_down {
            self.put_down(table.time);
        } else if steps > 0 {
            (0..steps).for_each(|_| self.next(table.time));
        } else if left > 0 {
            (0..left).for_each(|_| self.back());
        } else if let_go {
            self.drag = Vec2::ZERO;
        }
        None
    }

    /// Tells screen readers which card this is, and shows it is selected by keyboard.
    fn describe(&self, ui: &Ui, response: &Response, product: &Product, i: usize) {
        focus_ring(ui.painter(), response, self.poses[i].rect());
        let pull = &self.pulls[i];
        let card = &product.cards[pull.card];
        response.widget_info(|| {
            let label = format!("{}, {}", card.name, kind(card, pull.finish));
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
                let mut printing = format!("{} {}", card.set, card.number);
                if !card.language.is_empty() {
                    printing += &format!(" in {}", card.language);
                }
                let credit = format!("{printing}, art by {}", card.artist);
                ui.label(RichText::new(credit).color(theme::INK_DIM));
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

            if matches!(table.images.get(&card.image), Picture::Failed) {
                ui.label(
                    RichText::new("Scryfall did not send this picture.").color(theme::INK_DIM),
                );
                *retry |= ui.button("Try again").clicked();
                ui.add_space(6.0);
            }
            let last = i + 1 == self.pulls.len();
            let buttons = |ui: &mut Ui| {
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
        });
        action
    }

    /// The line above the spread and the buttons below it.
    fn spread_ui(&self, ui: &mut Ui, table: Table<'_>, places: &Places) -> Option<Wish> {
        let product = table.product;
        let painter = ui.painter();
        let title = painter.layout_no_wrap(product.set.clone(), theme::serif(20.0), theme::INK);
        let (first, second) = places
            .title
            .split_top_bottom_at_y(places.title.top() + 34.0);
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
            let font = theme::body(14.0);
            let text = format!("Scarcest pull: {front}, {odds}");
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

    /// Whether a good card was revealed a moment ago.
    pub fn is_glowing(&self, time: f64) -> bool {
        self.focus.is_some() && time - self.revealed_at < GLOW_SECONDS
    }

    pub fn has_foils(&self) -> bool {
        let visible = &self.pulls[..self.seen];
        visible.iter().any(|pull| pull.finish != Finish::Nonfoil)
    }

    #[cfg(test)]
    pub fn progress(&self) -> (usize, Option<usize>) {
        (self.seen, self.focus)
    }
}

/// How long a good card glows brightly after it is revealed.
const GLOW_SECONDS: f64 = 1.5;
/// Hurrying through the cards should not throw away the pack before it has been seen whole.
const PAUSE_SECONDS: f64 = 0.7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Next,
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

        let strip_height = (area.height() * 0.15).clamp(48.0, 116.0);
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
            let height = (upper.height() - 8.0).min(room / ASPECT).min(760.0);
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

/// Cards in a stack never line up perfectly.
fn stacked(pose: Pose, i: usize) -> Pose {
    Pose {
        center: pose.center + theme::scatter(i + 7) * pose.height * 0.006,
        height: pose.height,
        angle: theme::jitter(i + 31) * 0.012,
    }
}

fn is_scarce(product: &Product, pull: &Pull) -> bool {
    let plain_extra =
        product.cards[pull.card].rarity == Rarity::Extra && pull.finish == Finish::Nonfoil;
    !plain_extra && product.copies_per_pack(pull.card, pull.finish) < 0.01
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
