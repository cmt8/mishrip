//! What lies on top of the game until the player puts it away: a window in the middle of the
//! screen, or on a phone a sheet that comes up from the bottom.

use eframe::egui::{
    Area, Color32, Context, CornerRadius, Frame, Id, LayerId, Order, Rect, ScrollArea, Sense,
    Shadow, Stroke, StrokeKind, Ui, UiBuilder, UiKind, UiStackInfo, WidgetInfo, accesskit::Role,
    lerp, pos2, scroll_area::ScrollSource, vec2,
};

use crate::buttons::{self, FINGER, Icon, Key};
use crate::glide::{self, Pull};
use crate::layout::Screen;
use crate::theme;

/// How long it takes to come up, and to go away again.
const COMES: f64 = 0.24;
const GOES: f64 = 0.17;

pub struct Sheet<T> {
    pub topic: T,
    /// When it began to come up, and to go away.
    came: f64,
    left: Option<f64>,
    /// How far a finger has pulled it down.
    pull: f32,
    /// How high all that it says would be.
    height: f32,
}

/// The parts of a sheet from the top down.
struct Parts {
    head: Rect,
    list: Rect,
    /// The key to put it away, where the thumb is. Elsewhere there is a cross in the corner.
    key: Option<Rect>,
    whole: Rect,
}

impl<T> Sheet<T> {
    pub fn new(topic: T, time: f64) -> Self {
        Self {
            topic,
            came: time,
            left: None,
            pull: 0.0,
            height: f32::INFINITY,
        }
    }

    pub fn is_leaving(&self) -> bool {
        self.left.is_some()
    }

    pub fn leave(&mut self, time: f64) {
        self.left.get_or_insert(time);
    }

    /// Shows it, and all that it has to say. Returns false once it is gone.
    pub fn show(
        &mut self,
        ctx: &Context,
        screen: Screen,
        title: &str,
        time: f64,
        contents: impl FnOnce(&mut Ui),
    ) -> bool {
        let seconds = ctx.input(|input| input.stable_dt.min(0.05));
        let mut up = 1.0 - (1.0 - theme::progress(time, self.came, COMES)).powi(3);
        if let Some(left) = self.left {
            up *= 1.0 - theme::progress(time, left, GOES);
            if up == 0.0 {
                return false;
            }
        }
        let id = Id::unique("sheet");
        let layer = LayerId::new(Order::Foreground, id);
        ctx.memory_mut(|memory| memory.set_modal_layer(layer));
        let window = ctx.viewport_rect();
        let parts = self.lay_out(ctx, screen, up);
        let before = (up, self.pull);

        let area = Area::new(id)
            .kind(UiKind::Modal)
            .order(Order::Foreground)
            .fixed_pos(window.min)
            .constrain(false)
            .fade_in(false);
        area.show(ctx, |ui| {
            ui.set_clip_rect(window);
            let behind = ui.interact(window, id.with("behind"), Sense::click_and_drag());
            let dark = Color32::from_black_alpha((130.0 * up) as u8);
            ui.painter().rect_filled(window, 0.0, dark);
            if behind.clicked() {
                self.leave(time);
            }
            if screen == Screen::Wide {
                ui.set_opacity(up);
            }
            self.paint(ui, screen, &parts);
            // Nothing falls through to what is behind.
            ui.interact(parts.whole, id.with("sheet"), Sense::click_and_drag());
            self.head(ui, screen, title, &parts, time);
            self.list(ui, screen, &parts, time, contents);
            if let Some(place) = parts.key
                && Key::plain("Close").show(ui, place, 1.0)
            {
                self.leave(time);
            }
        });
        if !self.is_leaving() && !ctx.input(|input| input.pointer.any_down()) {
            // It springs back up when the finger lets go early.
            self.pull *= (-16.0 * seconds).exp();
            if self.pull < 0.5 {
                self.pull = 0.0;
            }
        }
        if before.0 < 1.0 || self.is_leaving() || before.1 != self.pull {
            ctx.request_repaint();
        }
        true
    }

    /// Where it is while it is `up` that far, from 0 to 1.
    fn lay_out(&self, ctx: &Context, screen: Screen, up: f32) -> Parts {
        const MARGIN: f32 = 20.0;
        let free = ctx.content_rect();
        let (width, head, foot, most) = match screen {
            Screen::Upright => (free.width(), 74.0, FINGER + 24.0, 0.93 * free.height()),
            Screen::Low => (free.width().min(640.0), 60.0, 8.0, free.height() - 8.0),
            Screen::Wide => (600.0, 68.0, 20.0, free.height() - 60.0),
        };
        let list = self.height.min(most - head - foot);
        let height = head + list + foot;
        let left = free.center().x - 0.5 * width;
        let top = match screen {
            Screen::Wide => free.center().y - 0.5 * height + 14.0 * (1.0 - up),
            _ => free.bottom() - height + lerp(height..=self.pull, up),
        };
        let whole = Rect::from_min_size(pos2(left, top), vec2(width, height));
        let (head, rest) = whole.split_top_bottom_at_y(top + head);
        let (list, foot) = rest.split_top_bottom_at_y(rest.top() + list);
        let key = (screen == Screen::Upright).then(|| {
            let key = Rect::from_min_size(foot.min + vec2(0.0, 12.0), vec2(width, FINGER));
            key.shrink2(vec2(MARGIN - 4.0, 0.0))
        });
        Parts {
            head: head.shrink2(vec2(MARGIN, 0.0)),
            list: list.shrink2(vec2(MARGIN, 0.0)),
            key,
            whole,
        }
    }

    fn paint(&self, ui: &Ui, screen: Screen, parts: &Parts) {
        let mut sheet = parts.whole;
        let mut corners = CornerRadius::same(18);
        if screen.is_small() {
            // It goes on below the bar of a phone.
            sheet.max.y = ui.clip_rect().bottom().max(sheet.bottom()) + 1.0;
            (corners.sw, corners.se) = (0, 0);
        }
        let shadow = Shadow {
            offset: [0, 4],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(110),
        };
        let painter = ui.painter();
        painter.add(shadow.as_shape(sheet, corners));
        painter.rect_filled(sheet, corners, theme::RAISED);
        let line = Stroke::new(1.0, theme::MAT_LINE.gamma_multiply(0.22));
        painter.rect_stroke(sheet, corners, line, StrokeKind::Inside);
    }

    /// The title, which can also be pulled down on a phone.
    fn head(&mut self, ui: &Ui, screen: Screen, title: &str, parts: &Parts, time: f64) {
        let head = parts.head;
        let mut line = head;
        if screen.is_small() {
            let grip = ui.interact(head, ui.scope_id().with("grip"), Sense::drag());
            if grip.dragged() {
                self.pull = (self.pull + grip.drag_delta().y).max(0.0);
            } else if grip.drag_stopped() {
                let speed = ui.input(|input| input.pointer.velocity().y);
                self.let_go(speed, parts, time);
            }
        }
        if screen == Screen::Upright {
            let handle = pos2(head.center().x, head.top() + 11.0);
            let handle = Rect::from_center_size(handle, vec2(38.0, 4.0));
            let colour = theme::MAT_LINE.gamma_multiply(0.45);
            ui.painter().rect_filled(handle, 2.0, colour);
            line.min.y += 14.0;
        }
        let font = theme::serif(23.0);
        let room = line.width() - FINGER;
        let font = buttons::fitting(ui, title, font, room);
        let title = ui
            .painter()
            .layout_no_wrap(title.to_owned(), font, theme::INK);
        let corner = pos2(line.left(), line.center().y - 0.5 * title.size().y);
        let place = Rect::from_min_size(corner, title.size());
        let label = ui.interact(place, ui.scope_id().with("title"), Sense::hover());
        label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title.text()));
        ui.painter().galley(corner, title, theme::INK);
        if parts.key.is_none() {
            let middle = pos2(line.right() - 0.5 * FINGER + 14.0, line.center().y);
            let place = Rect::from_center_size(middle, vec2(FINGER, FINGER));
            if buttons::icon(ui, Icon::Close, "Close", place).1 {
                self.leave(time);
            }
        }
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        screen: Screen,
        parts: &Parts,
        time: f64,
        contents: impl FnOnce(&mut Ui),
    ) {
        // What scrolls out of view fades into the sheet, which egui has to know about.
        let frame = Frame::NONE.fill(theme::RAISED);
        let sheet = UiStackInfo::new(UiKind::Modal).with_frame(frame);
        // The bar for scrolling goes next to the text.
        let place = parts.list.with_max_x(parts.list.right() + 12.0);
        // Each sheet begins at the top, wherever the last one was.
        let builder = UiBuilder::new().id_salt(self.came.to_bits());
        let builder = builder.max_rect(place).ui_stack_info(sheet);
        let mut ui = ui.new_child(builder);
        ui.set_clip_rect(
            parts
                .list
                .expand2(vec2(14.0, 0.0))
                .intersect(ui.clip_rect()),
        );
        // egui only learns of a touch screen from the first touch, and would miss that swipe.
        let list = ScrollArea::vertical().scroll_source(ScrollSource::ALL);
        let list = list.max_height(parts.list.height()).auto_shrink(false);
        let shown = glide::show_on(&mut ui, list, screen.is_small(), |ui| {
            ui.set_max_width(parts.list.width());
            contents(ui);
        });
        self.height = shown.height;
        match shown.pull {
            Pull::None => {}
            Pull::By(points) => self.pull = points,
            Pull::LetGo(speed) => self.let_go(speed, parts, time),
        }
    }

    /// The finger that has pulled it down lets go of it, going down that fast.
    fn let_go(&mut self, speed: f32, parts: &Parts, time: f64) {
        let is_flick = speed > 500.0 && self.pull > 6.0;
        if is_flick || self.pull > 0.3 * parts.whole.height() {
            self.leave(time);
        }
    }
}
