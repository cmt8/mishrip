//! Lists that glide on after a swipe, as far as they do in other apps on a phone.
//!
//! egui has something like this, but goes by the average speed of the last tenth of a second. A
//! quick finger is a lot faster than that when it lifts. If it was there for less than three
//! frames, nothing happens at all, and many swipes in a row get no faster than a single one.

use eframe::egui::{
    Event, Frame, IdSalt, ScrollArea, Sense, TouchPhase, Ui, UiBuilder, UiKind, UiStackInfo,
    scroll_area::ScrollSource, style::KineticScrollStyle,
};

use crate::theme;

/// Slower than this, a list just stays where the finger leaves it. In points per second.
const SLOWEST: f32 = 50.0;
/// No single swipe is taken for a faster one.
const FASTEST: f32 = 8000.0;
/// A finger gets faster until it lifts. This is how fast it is then, next to the moment before.
const LAST_PUSH: f32 = 1.2;
/// This fast, swipes that follow each other add up, if the finger is back up after that many
/// seconds.
const QUICK: f32 = 1000.0;
const BRIEF: f64 = 0.25;

/// How Android slows lists down, in its `OverScroller`: with the friction and gravity of
/// something that lies on a screen with 160 points per inch, ...
const FRICTION: f32 = 0.015 * 0.84 * 9.80665 * 39.37 * 160.0;
/// ... and by this power of the time that is left. It is ln 0.78 / ln 0.9.
const FADING: f32 = 2.3582;

/// How long it takes to swing back from beyond an end, as in egui, and the fastest that a list
/// can hit one.
const SPRING: f32 = 0.1;
const HARDEST: f32 = 1500.0;

/// How a list moves. Everything is measured along the list, further down is more.
#[derive(Clone, Default)]
struct Glide {
    /// When the finger was where on the screen, in the last few frames.
    trail: Vec<(f64, f32)>,
    /// When it came down on the list, and how fast that was going.
    caught: (f64, f32),
    /// How fast the list is going by itself, in points per second.
    speed: f32,
    place: f32,
    /// The furthest place there is.
    end: f32,
    /// The end that it has hit, and swings back to.
    hit: Option<f32>,
    /// How far down the finger has pulled the sheet that the list is on.
    pull: f32,
}

/// What came of showing a list.
pub struct Shown<R> {
    pub inner: R,
    /// How much further down it is going to come to rest.
    pub ahead: f32,
    /// How high all of it is.
    pub height: f32,
    pub pull: Pull,
}

/// How a finger pulls something down that a list lies on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pull {
    /// It does not.
    #[default]
    None,
    /// By so many points in all.
    By(f32),
    /// It has just let go, going down at so many points per second.
    LetGo(f32),
}

/// Shows a list, which can also be scrolled with a finger.
pub fn show<R>(ui: &mut Ui, list: ScrollArea, contents: impl FnOnce(&mut Ui) -> R) -> Shown<R> {
    show_on(ui, list, false, contents)
}

/// Shows a list that lies right on the mat, and fills all of the room there is.
pub fn show_on_mat<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> Shown<R> {
    // What scrolls out of view fades into the mat, which egui does not know about.
    let mat = Frame::NONE.fill(theme::MAT);
    let mat = UiStackInfo::new(UiKind::CentralPanel).with_frame(mat);
    let mat = UiBuilder::new().ui_stack_info(mat);
    // egui only learns of a touch screen from the first touch, and would miss that swipe.
    let list = ScrollArea::vertical().scroll_source(ScrollSource::ALL);
    let list = list.auto_shrink(false);
    ui.scope_builder(mat, |ui| show(ui, list, contents)).inner
}

/// Shows a list that may lie on a sheet. When it is at its top, a finger that goes on down pulls
/// the sheet along.
pub fn show_on<R>(
    ui: &mut Ui,
    list: ScrollArea,
    on_sheet: bool,
    contents: impl FnOnce(&mut Ui) -> R,
) -> Shown<R> {
    const NAME: &str = "list";
    let id = ui.make_persistent_id(IdSalt::new(NAME));
    let memory = id.with("glide");
    let glide = ui.data_mut(|data| data.remove_temp::<Glide>(memory));
    let mut glide = glide.unwrap_or_default();

    // What egui lets a finger hold on to.
    let hold = id.with("area");
    let is_held = ui.ctx().is_being_dragged(hold);
    let is_let_go = ui.ctx().drag_stopped_id() == Some(hold);
    let (time, seconds) = ui.input(|input| (input.time, input.stable_dt.min(0.1)));
    let pulled = glide.pull;
    if (is_held || is_let_go)
        && let Some(finger) = ui.input(|input| input.pointer.interact_pos())
    {
        if on_sheet {
            glide.pull_down(finger.y);
        }
        glide.follow(time, finger.y);
    }
    let mut pull = Pull::None;
    if is_held && pulled.max(glide.pull) > 0.0 {
        pull = Pull::By(glide.pull);
    } else if std::mem::take(&mut glide.pull) > 0.0 {
        pull = Pull::LetGo(speed_at_end(&glide.trail));
        glide.trail.clear();
    }
    if is_let_go {
        // The phone takes a finger away that goes home from the edge of the screen, for example.
        let is_taken = |event: &Event| {
            let phase = TouchPhase::Cancel;
            matches!(event, Event::Touch { phase: found, .. } if *found == phase)
        };
        let lifts = !ui.input(|input| input.events.iter().any(is_taken));
        glide.let_go(lifts);
    }
    let glides = glide.speed != 0.0;
    let mut list = list.id_salt(NAME);
    if glides {
        glide.go_on(seconds);
        list = list.vertical_scroll_offset(glide.place);
    } else if glide.hit.take().is_some() {
        // The finger has caught it beyond an end, where egui does not know it to be.
        list = list.vertical_scroll_offset(glide.place);
    } else if let Pull::By(points) = pull {
        // egui moves the list as far as the finger. That is too far by what the sheet moves.
        list = list.vertical_scroll_offset(glide.place.max(0.0) + points - pulled);
    }

    // egui still pulls the list back if the finger has left it beyond an end.
    let ours = KineticScrollStyle {
        decay_time: 0.0,
        rubber_band: !glides && pull == Pull::None,
        ..ui.spacing().scroll.kinetic
    };
    let theirs = std::mem::replace(&mut ui.spacing_mut().scroll.kinetic, ours);
    let shown = list.show(ui, |ui| {
        let result = contents(ui);
        if glides {
            // Whoever taps on it now means to stop it, and not what happens to be there.
            ui.interact(ui.clip_rect(), id.with("stop"), Sense::click());
        }
        result
    });
    ui.spacing_mut().scroll.kinetic = theirs;
    debug_assert_eq!(shown.id, id, "fingers have no hold on it");

    glide.end = (shown.content_size.y - shown.inner_rect.height()).max(0.0);
    let place = shown.state.unclamped_offset().y;
    if !glides {
        glide.place = place;
    } else if (place - glide.place.clamp(0.0, glide.end)).abs() > 1.0 {
        // Something else moves it as well, like a mouse wheel or one of the buttons.
        glide.speed = 0.0;
    }
    if is_held || glide.speed != 0.0 {
        // A finger that rests has to be told from one that has moved on.
        ui.ctx().request_repaint();
    }
    let ahead = glide.ahead();
    ui.data_mut(|data| data.insert_temp(memory, glide));
    Shown {
        inner: shown.inner,
        ahead,
        height: shown.content_size.y,
        pull,
    }
}

impl Glide {
    /// The finger is on the list, and stops it from going on by itself.
    fn follow(&mut self, time: f64, finger: f32) {
        if self.trail.is_empty() {
            self.caught = (time, self.speed);
            self.speed = 0.0;
        }
        self.trail.push((time, finger));
        let long_ago = self.trail.len().saturating_sub(8);
        self.trail.drain(..long_ago);
    }

    /// Pulls the sheet below the list down as soon as the list cannot go on. The finger has to push
    /// it back up before the list moves again.
    fn pull_down(&mut self, finger: f32) {
        if let Some((_, before)) = self.trail.last() {
            let left = finger - before - self.place.max(0.0);
            self.pull = (self.pull + left).max(0.0);
        }
    }

    /// The finger is gone. If it has lifted, the list goes on as fast as it was.
    fn let_go(&mut self, lifts: bool) {
        let trail = std::mem::take(&mut self.trail);
        // The list follows the finger, so a finger that goes up gets further down.
        let speed = -(LAST_PUSH * speed_at_end(&trail)).clamp(-FASTEST, FASTEST);
        let is_beyond = self.place != self.place.clamp(0.0, self.end);
        if !lifts || is_beyond || speed.abs() < SLOWEST {
            return;
        }
        let (since, before) = self.caught;
        let held = trail.last().map_or(0.0, |(time, _)| time - since);
        let adds_up = held < BRIEF && speed.abs() > QUICK && speed * before > 0.0;
        let before = if adds_up { before.abs() } else { 0.0 };
        self.speed = speed + later(before, held as f32).copysign(speed);
    }

    /// How far it still goes by itself.
    fn ahead(&self) -> f32 {
        let way = reach(self.speed.abs()).copysign(self.speed);
        (self.place + way).clamp(0.0, self.end) - self.place
    }

    /// One frame of going on by itself.
    fn go_on(&mut self, seconds: f32) {
        let Some(end) = self.hit else {
            let (before, way) = (self.speed.abs(), self.speed.signum());
            let after = later(before, seconds);
            self.place += way * (reach(before) - reach(after));
            self.speed = way * after;
            let end = self.place.clamp(0.0, self.end);
            if self.place != end {
                self.place = end;
                self.speed = self.speed.clamp(-HARDEST, HARDEST);
                self.hit = Some(end);
            }
            return;
        };
        let beyond = self.place - end;
        let pull = self.speed + beyond / SPRING;
        let left = (-seconds / SPRING).exp();
        self.place = end + (beyond + pull * seconds) * left;
        self.speed = (self.speed - pull * seconds / SPRING) * left;
        if (self.place - end).abs().max(self.speed.abs() * SPRING) < 0.5 {
            (self.place, self.speed, self.hit) = (end, 0.0, None);
        }
    }
}

/// How fast the finger was when it lifted, in points per second.
fn speed_at_end(trail: &[(f64, f32)]) -> f32 {
    // It mostly lifts somewhere in the middle of a frame, which makes its last way look too short.
    let all = last_stretch(trail);
    let before = last_stretch(&trail[..trail.len().saturating_sub(1)]);
    if before.abs() > all.abs() {
        before
    } else {
        all
    }
}

/// The average speed over the last frames. Touch screens and frames are not in step, so a single
/// one can be far off.
fn last_stretch(trail: &[(f64, f32)]) -> f32 {
    const LONG_ENOUGH: f64 = 0.025;
    let Some(((end, to), earlier)) = trail.split_last() else {
        return 0.0;
    };
    let is_long_enough = |(start, _): &&(f64, f32)| end - start >= LONG_ENOUGH;
    let start = earlier.iter().rev().find(is_long_enough);
    match start.or(earlier.first()) {
        Some((start, from)) => (to - from) / ((end - start) as f32).max(1e-3),
        None => 0.0,
    }
}

/// How far a list goes on by itself at that speed.
fn reach(speed: f32) -> f32 {
    FRICTION * (0.35 * speed / FRICTION).powf(FADING / (FADING - 1.0))
}

/// How fast it still is some time later.
fn later(speed: f32, seconds: f32) -> f32 {
    if speed < 1.0 {
        return 0.0;
    }
    let left = 1.0 - seconds * speed / (FADING * reach(speed));
    speed * left.max(0.0).powf(FADING - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [f32; 4] = [120.0, 90.0, 60.0, 30.0];
    /// How long the list is, in points.
    const LONG: f32 = 50_000.0;

    fn in_the_middle(speed: f32) -> Glide {
        Glide {
            speed,
            place: 0.5 * LONG,
            end: LONG,
            ..Glide::default()
        }
    }

    /// Lets it go on until it rests. Returns all places on the way.
    fn come_to_rest(glide: &mut Glide, rate: f32) -> Vec<f32> {
        let mut places = Vec::new();
        while glide.speed != 0.0 {
            glide.go_on(1.0 / rate);
            places.push(glide.place);
            assert!(places.len() < 10 * rate as usize, "it goes on forever");
        }
        places
    }

    /// A finger that gets faster until it lifts, up the screen. It comes down some time after a
    /// frame has begun, as a share of the frame.
    fn swipe(glide: &mut Glide, now: &mut f64, (way, seconds): (f32, f64), rate: f32, late: f64) {
        let frame = 1.0 / f64::from(rate);
        let down = *now + late * frame;
        let mut is_up = false;
        while !is_up {
            *now += frame;
            is_up = *now >= down + seconds;
            let share = ((*now - down) / seconds).min(1.0) as f32;
            glide.follow(*now, 600.0 - way * share * (0.35 + 0.65 * share));
        }
        glide.let_go(true);
    }

    #[test]
    fn a_list_goes_as_far_as_in_other_apps() {
        // The ways come from Android's own formula.
        for (speed, way) in [
            (990.0, 191.0),
            (2062.0, 683.0),
            (4125.0, 2275.0),
            (6600.0, 5146.0),
        ] {
            for rate in RATES {
                for speed in [speed, -speed] {
                    let mut glide = in_the_middle(speed);
                    let ahead = glide.ahead();
                    come_to_rest(&mut glide, rate);
                    let gone = glide.place - 0.5 * LONG;
                    assert!((gone.abs() - way).abs() < 0.01 * way, "{speed}: {gone}");
                    assert!((gone - ahead).abs() < 1.0, "it said {ahead}, not {gone}");
                }
            }
        }
    }

    #[test]
    fn a_quick_finger_is_taken_for_a_quick_one() {
        for swipe_ in [(120.0, 0.2), (150.0, 0.12), (200.0, 0.08), (200.0, 0.05)] {
            let (way, seconds) = swipe_;
            let real = 1.65 * way / seconds as f32;
            for rate in RATES {
                for late in 0..10 {
                    let mut glide = in_the_middle(0.0);
                    swipe(&mut glide, &mut 1.0, swipe_, rate, 0.1 * f64::from(late));
                    let share = glide.speed / real;
                    // A swipe can be over after two frames as long as that.
                    let least = if rate < 60.0 { 0.5 } else { 0.7 };
                    assert!(
                        (least..1.3).contains(&share),
                        "{way} points in {seconds} s at {rate} Hz: {share}"
                    );
                }
            }
        }
    }

    #[test]
    fn swipes_in_a_row_add_up() {
        let (mut glide, mut now) = (in_the_middle(0.0), 1.0);
        let mut speeds = Vec::new();
        for _ in 0..3 {
            swipe(&mut glide, &mut now, (200.0, 0.08), 60.0, 0.5);
            speeds.push(glide.speed);
            for _ in 0..9 {
                glide.go_on(1.0 / 60.0);
            }
            now += 0.15;
        }
        assert!(speeds[1] > 1.6 * speeds[0], "{speeds:?}");
        assert!(speeds[2] > 2.0 * speeds[0], "{speeds:?}");
        // The other way it has to turn round first, ...
        let mut back = glide.clone();
        swipe(&mut back, &mut now, (-200.0, 0.08), 60.0, 0.5);
        assert!((back.speed + speeds[0]).abs() < 0.1 * speeds[0]);
        // ... and a slow finger gets it to go slowly.
        swipe(&mut glide, &mut now, (60.0, 0.2), 60.0, 0.5);
        assert!((0.0..600.0).contains(&glide.speed), "{}", glide.speed);
    }

    #[test]
    fn it_stays_where_a_finger_has_rested() {
        for rate in RATES {
            let mut glide = in_the_middle(0.0);
            for i in 0..rate as usize {
                let time = i as f32 / rate;
                glide.follow(f64::from(time), 600.0 - 1000.0 * time.min(0.2));
            }
            glide.let_go(true);
            assert_eq!(glide.speed, 0.0, "at {rate} Hz");
        }
    }

    #[test]
    fn it_swings_back_from_beyond_an_end() {
        for rate in RATES {
            for (speed, end) in [(6000.0, LONG), (300.0, LONG), (-6000.0, 0.0)] {
                let mut glide = in_the_middle(speed);
                glide.place = end - 10.0 * speed.signum();
                let places = come_to_rest(&mut glide, rate);
                let beyond = places.iter().map(|place| (place - end) * speed.signum());
                let furthest = beyond.fold(0.0, f32::max);
                assert!((1.0..80.0).contains(&furthest), "{furthest} at {rate} Hz");
                assert_eq!(glide.place, end);
            }
        }
    }
}
