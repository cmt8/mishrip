//! Tilting the phone to make a card shine. That only works while a finger holds the card, so
//! nothing on the screen moves by itself, and the sensor is off for most of the time.

use eframe::egui::{Vec2, vec2};

use crate::keep;

/// Whether the player wants this, as it is remembered.
const SETTING: &str = "tilt";

/// Which way a screen faces in the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attitude {
    /// Where its right side, its upper side and its front point. Each has a length of 1. Which axes
    /// the room has does not matter, as long as they stay the same.
    right: [f32; 3],
    up: [f32; 3],
    front: [f32; 3],
}

impl Attitude {
    /// From the rotation that leads from the axes of a phone to those of the room, a quaternion
    /// with its real part at the end. What is on the screen may be turned by some `quarters`
    /// against the phone, clockwise.
    pub fn from_rotation([x, y, z, w]: [f32; 4], quarters: i32) -> Self {
        let turned = |v: [f32; 3]| {
            let axis = [x, y, z];
            let once = cross(axis, v);
            let twice = cross(axis, once);
            [0, 1, 2].map(|i| v[i] + 2.0 * (w * once[i] + twice[i]))
        };
        let (right, up) = match quarters.rem_euclid(4) {
            0 => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            1 => ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            2 => ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            _ => ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
        };
        Self {
            right: turned(right),
            up: turned(up),
            front: turned([0.0, 0.0, 1.0]),
        }
    }

    /// From nothing but the direction away from the ground, in the axes of the phone. That is all
    /// that the simplest phones know.
    pub fn from_up(up: [f32; 3], quarters: i32) -> Self {
        let length = dot(up, up).sqrt().max(1e-6);
        let [x, y, z] = up.map(|part| part / length);
        // The shortest way that brings it to the third axis of the room. There is none for a phone
        // that lies on its face, and then any will do.
        let rotation = [y, -x, 0.0, (1.0 + z).max(1e-6)];
        let length = rotation.iter().map(|part| part * part).sum::<f32>().sqrt();
        Self::from_rotation(rotation.map(|part| part / length), quarters)
    }

    /// From the three angles that a browser tells, in degrees.
    #[cfg(any(target_arch = "wasm32", test))]
    fn from_angles(alpha: f32, beta: f32, gamma: f32, quarters: i32) -> Self {
        let half = |angle: f32| (0.5 * angle.to_radians()).sin_cos();
        let ((sa, ca), (sb, cb), (sc, cc)) = (half(alpha), half(beta), half(gamma));
        // They are turns about the third axis, then the first, then the second.
        let rotation = [
            ca * sb * cc - sa * cb * sc,
            ca * cb * sc + sa * sb * cc,
            ca * sb * sc + sa * cb * cc,
            ca * cb * cc - sa * sb * sc,
        ];
        Self::from_rotation(rotation, quarters)
    }

    /// How far it has turned its face to the right and upwards since a `start`, in radians.
    fn turned_since(self, start: Self) -> Vec2 {
        let towards = |side| dot(self.front, side).clamp(-1.0, 1.0).asin();
        vec2(towards(start.right), towards(start.up))
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Whether the player lets the game use a sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Nobody has to be asked.
    Given,
    /// The player has to be asked again after each start, as browsers that want to be asked forget
    /// the answer when they are closed. They do not tell what it was.
    Forgotten,
    /// The player has not allowed it, or not yet. The phone remembers the answer.
    Missing,
}

/// Something in the phone that feels how it is turned.
pub trait Sensor {
    /// It uses the battery, so it is only on while it is needed.
    fn turn_on(&mut self, on: bool);
    /// The latest that it has to say since it was turned on.
    fn read(&self) -> Option<Attitude>;
    /// Asks the player for the permission. Browsers only listen to this right after a press.
    fn ask(&self) {}
    fn permission(&self) -> Permission {
        Permission::Given
    }
}

/// How the phone is turned while a finger holds a card.
pub struct Tilt {
    /// Nothing on a computer.
    sensor: Option<Box<dyn Sensor>>,
    permission: Permission,
    is_wanted: bool,
    has_asked: bool,
    /// The sensor would have been of use, but was not allowed.
    is_missed: bool,
    is_paused: bool,
    is_on: bool,
    /// How the phone was held when it began.
    start: Option<Attitude>,
    turned: Vec2,
}

impl Tilt {
    pub fn new(sensor: Option<Box<dyn Sensor>>) -> Self {
        let mut tilt = Self {
            sensor: None,
            permission: Permission::Given,
            is_wanted: false,
            has_asked: false,
            is_missed: false,
            is_paused: false,
            is_on: false,
            start: None,
            turned: Vec2::ZERO,
        };
        if let Some(sensor) = sensor {
            tilt.feel_with(sensor);
        }
        tilt
    }

    pub fn feel_with(&mut self, sensor: Box<dyn Sensor>) {
        self.permission = sensor.permission();
        self.is_wanted = match keep::setting(SETTING).as_deref() {
            Some(choice) => choice == "on",
            // Nobody shall be asked for something before there is a card to try it on.
            None => self.permission != Permission::Forgotten,
        };
        self.sensor = Some(sensor);
    }

    /// Whether there is anything to switch on. If so, whether the player wants it.
    pub fn choice(&self) -> Option<bool> {
        self.sensor.as_ref().map(|_| self.is_wanted)
    }

    /// Whether the phone will ask the player before the switch can be on.
    pub fn is_missing(&self) -> bool {
        self.permission == Permission::Missing
    }

    /// The player has pressed the switch.
    pub fn choose(&mut self, wanted: bool) {
        self.is_wanted = wanted;
        self.has_asked = false;
        self.is_missed = true;
        self.ask();
        keep::set(SETTING, if wanted { "on" } else { "off" });
    }

    /// Call it whenever a finger lifts. A browser is asked right after the start, as the switch
    /// stays on when it forgets the answer. A phone is asked once a card has been held.
    pub fn ask(&mut self) {
        let is_due = match self.permission {
            Permission::Given => false,
            Permission::Forgotten => true,
            Permission::Missing => self.is_missed,
        };
        if is_due
            && self.is_wanted
            && !self.has_asked
            && let Some(sensor) = &self.sensor
        {
            sensor.ask();
            self.has_asked = true;
        }
    }

    /// While the game is not in front, the sensor rests as well. A phone also puts its question in
    /// front of the game, so the answer is there afterwards.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pause(&mut self, paused: bool) {
        let is_back = self.is_paused && !paused;
        self.is_paused = paused;
        if let Some(sensor) = self.sensor.as_ref().filter(|_| is_back) {
            self.permission = sensor.permission();
            if self.is_missing() && self.has_asked && self.is_wanted {
                // That was a no. The switch asks again.
                self.is_wanted = false;
                keep::set(SETTING, "off");
            }
        }
    }

    /// Call it in every frame with whether a finger holds a card.
    pub fn update(&mut self, held: bool, seconds: f32) {
        let Some(sensor) = &mut self.sensor else {
            return;
        };
        let on = held && self.is_wanted && !self.is_paused;
        if on && self.permission == Permission::Missing {
            self.is_missed = true;
            return;
        }
        if on != self.is_on {
            self.is_on = on;
            sensor.turn_on(on);
            (self.start, self.turned) = (None, Vec2::ZERO);
        }
        if let Some(now) = sensor.read().filter(|_| on) {
            let start = *self.start.get_or_insert(now);
            // Hands are never quite still.
            let share = 1.0 - (-22.0 * seconds).exp();
            self.turned += (shown(now.turned_since(start)) - self.turned) * share;
        }
    }

    /// How far a held card turns with the phone, or nothing if it does not.
    pub fn turned(&self) -> Option<Vec2> {
        (self.choice() == Some(true)).then_some(self.turned)
    }
}

/// How far a card turns with a phone that has turned that far. Nobody can see much of a phone that
/// faces away, so a card turns further, but never so far that it cannot be read.
fn shown(turned: Vec2) -> Vec2 {
    const MORE: f32 = 1.6;
    const MOST: f32 = 0.75;
    let length = turned.length();
    if length < 1e-6 {
        return Vec2::ZERO;
    }
    turned * (MOST * (MORE * length / MOST).tanh() / length)
}

/// The sensor of a phone that runs the game in its browser.
#[cfg(target_arch = "wasm32")]
pub use browser::sensor;

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::Cell;
    use std::rc::Rc;

    use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
    use web_sys::{DeviceOrientationEvent, Window, js_sys};

    use super::{Attitude, Permission, Sensor};

    const EVENT: &str = "deviceorientation";

    struct Browser {
        window: Window,
        latest: Rc<Cell<Option<Attitude>>>,
        listener: Closure<dyn FnMut(DeviceOrientationEvent)>,
    }

    /// Only for devices with a touch screen. Nobody tilts a computer.
    pub fn sensor() -> Option<Box<dyn Sensor>> {
        let window = web_sys::window()?;
        let has_touch_screen = window.navigator().max_touch_points() > 0;
        // Browsers only have it for pages that came over a safe connection.
        let has_events = js_sys::Reflect::has(&window, &"DeviceOrientationEvent".into());
        if !has_touch_screen || !window.is_secure_context() || !has_events.unwrap_or(false) {
            return None;
        }
        let latest = Rc::new(Cell::new(None));
        let (screen, heard) = (window.screen().ok()?.orientation(), latest.clone());
        let listener = Closure::new(move |event: DeviceOrientationEvent| {
            let angles = (event.alpha(), event.beta(), event.gamma());
            if let (Some(alpha), Some(beta), Some(gamma)) = angles {
                let quarters = i32::from(screen.angle().unwrap_or(0)) / 90;
                let (alpha, beta, gamma) = (alpha as f32, beta as f32, gamma as f32);
                heard.set(Some(Attitude::from_angles(alpha, beta, gamma, quarters)));
            }
        });
        Some(Box::new(Browser {
            window,
            latest,
            listener,
        }))
    }

    /// What has to be called to ask the player, on an iPhone or iPad.
    fn question() -> Option<(JsValue, js_sys::Function)> {
        let events = js_sys::Reflect::get(&js_sys::global(), &"DeviceOrientationEvent".into());
        let events = events.ok()?;
        let ask = js_sys::Reflect::get(&events, &"requestPermission".into()).ok()?;
        Some((events, ask.dyn_into().ok()?))
    }

    impl Sensor for Browser {
        fn turn_on(&mut self, on: bool) {
            let (window, listener) = (&self.window, self.listener.as_ref().unchecked_ref());
            let done = match on {
                true => window.add_event_listener_with_callback(EVENT, listener),
                false => window.remove_event_listener_with_callback(EVENT, listener),
            };
            if let Err(error) = done {
                log::warn!("the sensor does not work: {error:?}");
            }
            self.latest.set(None);
        }

        fn read(&self) -> Option<Attitude> {
            self.latest.get()
        }

        fn ask(&self) {
            if let Some((events, ask)) = question()
                && let Err(error) = ask.call0(&events)
            {
                log::warn!("could not ask for the sensor: {error:?}");
            }
        }

        fn permission(&self) -> Permission {
            match question() {
                Some(_) => Permission::Forgotten,
                None => Permission::Given,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::f32::consts::FRAC_PI_4;
    use std::rc::Rc;

    use super::*;

    /// The turn about an axis.
    fn about(axis: [f32; 3], angle: f32) -> [f32; 4] {
        let (sin, cos) = (0.5 * angle).sin_cos();
        [axis[0] * sin, axis[1] * sin, axis[2] * sin, cos]
    }

    /// First `b`, then `a`.
    fn after(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
        [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ]
    }

    fn assert_near(found: Vec2, expected: Vec2, off: f32) {
        assert!(
            (found - expected).length() < off,
            "{found:?}, not {expected:?}"
        );
    }

    const X: [f32; 3] = [1.0, 0.0, 0.0];
    const Y: [f32; 3] = [0.0, 1.0, 0.0];
    const Z: [f32; 3] = [0.0, 0.0, 1.0];

    /// Somebody holds the phone in front of them, half upright, and looks to the north-east.
    fn in_hand() -> [f32; 4] {
        after(about(Z, -0.8), about(X, FRAC_PI_4))
    }

    #[test]
    fn it_feels_where_the_face_of_the_phone_turns() {
        let start = Attitude::from_rotation(in_hand(), 0);
        for (axis, angle, expected) in [
            (Y, 0.2, vec2(0.2, 0.0)),
            (Y, -0.3, vec2(-0.3, 0.0)),
            (X, -0.2, vec2(0.0, 0.2)),
            // Turning it like a wheel shows no other side of a card.
            (Z, 0.4, Vec2::ZERO),
        ] {
            let now = Attitude::from_rotation(after(in_hand(), about(axis, angle)), 0);
            assert_near(now.turned_since(start), expected, 1e-3);
        }
    }

    #[test]
    fn a_phone_on_its_side_does_the_same() {
        // What was its right side is up now, or the other way round, or it stands on its head.
        for (quarters, right_side_goes_back) in [(1, about(X, 0.2)), (3, about(X, -0.2))] {
            let start = Attitude::from_rotation(in_hand(), quarters);
            let now = Attitude::from_rotation(after(in_hand(), right_side_goes_back), quarters);
            assert_near(now.turned_since(start), vec2(0.2, 0.0), 1e-3);
        }
        let start = Attitude::from_rotation(in_hand(), 2);
        let now = Attitude::from_rotation(after(in_hand(), about(Y, 0.2)), 2);
        assert_near(now.turned_since(start), vec2(-0.2, 0.0), 1e-3);
    }

    #[test]
    fn the_ground_alone_is_enough_for_a_simple_phone() {
        let up = |angle_back: f32, angle_right: f32| {
            // Where the ground is not, for a phone that leans back and to the right.
            let (sin, cos) = angle_right.sin_cos();
            let (up, front) = angle_back.sin_cos();
            [-sin * front, up, cos * front]
        };
        let start = Attitude::from_up(up(FRAC_PI_4, 0.0), 0);
        let now = Attitude::from_up(up(FRAC_PI_4 - 0.2, 0.0), 0);
        assert_near(now.turned_since(start), vec2(0.0, 0.2), 1e-3);
        let now = Attitude::from_up(up(FRAC_PI_4, 0.3), 0).turned_since(start);
        assert!(now.x > 0.15 && now.y.abs() < 0.1, "{now:?}");
        // This one has no shortest way.
        let on_its_face = Attitude::from_up([0.0, 0.0, -9.8], 0);
        assert!(on_its_face.front.iter().all(|part| part.is_finite()));
    }

    #[test]
    fn the_angles_of_a_browser_mean_the_same() {
        let flat = Attitude::from_angles(0.0, 0.0, 0.0, 0);
        assert_eq!((flat.right, flat.up, flat.front), (X, Y, Z));
        let rotation = |a: f32, b: f32, c: f32| {
            let [a, b, c] = [a, b, c].map(f32::to_radians);
            after(about(Z, a), after(about(X, b), about(Y, c)))
        };
        for (a, b, c) in [
            (30.0, 50.0, -20.0),
            (300.0, -70.0, 80.0),
            (190.0, 170.0, 5.0),
        ] {
            let found = Attitude::from_angles(a, b, c, 1);
            let expected = Attitude::from_rotation(rotation(a, b, c), 1);
            let off = |a: [f32; 3], b: [f32; 3]| 1.0 - dot(a, b);
            assert!(off(found.right, expected.right) < 1e-5);
            assert!(off(found.up, expected.up) < 1e-5);
            assert!(off(found.front, expected.front) < 1e-5);
        }
    }

    /// A browser that wants to be asked, and how often it was.
    struct Browser(Rc<Cell<u32>>);

    impl Sensor for Browser {
        fn turn_on(&mut self, _: bool) {}

        fn read(&self) -> Option<Attitude> {
            None
        }

        fn ask(&self) {
            self.0.set(self.0.get() + 1);
        }

        fn permission(&self) -> Permission {
            Permission::Forgotten
        }
    }

    #[test]
    fn a_browser_is_asked_once_each_time_it_starts() {
        let asked = Rc::new(Cell::new(0));
        let start = || Tilt::new(Some(Box::new(Browser(asked.clone()))));
        let mut tilt = start();
        tilt.ask();
        assert_eq!((tilt.choice(), asked.get()), (Some(false), 0));
        tilt.choose(true);
        tilt.ask();
        assert_eq!((tilt.choice(), asked.get()), (Some(true), 1));
        // It was closed, and has forgotten the answer.
        let mut tilt = start();
        assert_eq!((tilt.choice(), asked.get()), (Some(true), 1));
        tilt.ask();
        tilt.ask();
        assert_eq!(asked.get(), 2);
        tilt.choose(false);
        assert_eq!((tilt.choice(), asked.get()), (Some(false), 2));
    }

    /// A phone that wants to be asked, what it answers, and how often it was asked.
    #[derive(Clone)]
    struct Phone(Rc<Cell<(Permission, u32)>>);

    impl Phone {
        fn new(permission: Permission) -> Self {
            Self(Rc::new(Cell::new((permission, 0))))
        }

        fn tilt(&self) -> Tilt {
            Tilt::new(Some(Box::new(self.clone())))
        }

        fn asked(&self) -> u32 {
            self.0.get().1
        }

        /// The question comes to the front, and the player answers it.
        fn answers(&self, tilt: &mut Tilt, permission: Permission) {
            tilt.pause(true);
            self.0.set((permission, self.asked()));
            tilt.pause(false);
        }
    }

    impl Sensor for Phone {
        fn turn_on(&mut self, on: bool) {
            assert!(!on || self.permission() == Permission::Given);
        }

        fn read(&self) -> Option<Attitude> {
            Some(Attitude::from_rotation(in_hand(), 0))
        }

        fn ask(&self) {
            self.0.set((self.permission(), self.asked() + 1));
        }

        fn permission(&self) -> Permission {
            self.0.get().0
        }
    }

    /// A finger holds a card for a moment.
    fn hold(tilt: &mut Tilt) {
        tilt.update(true, 0.1);
        let felt = tilt.start.is_some();
        assert_eq!(felt, tilt.choice() == Some(true) && !tilt.is_missing());
        tilt.ask();
        tilt.update(false, 0.1);
    }

    #[test]
    fn a_phone_is_asked_once_there_is_a_card_to_tilt() {
        let phone = Phone::new(Permission::Missing);
        let mut tilt = phone.tilt();
        // Fingers lift from other things first.
        tilt.ask();
        assert_eq!((tilt.choice(), phone.asked()), (Some(true), 0));
        hold(&mut tilt);
        assert_eq!(phone.asked(), 1);
        phone.answers(&mut tilt, Permission::Given);
        hold(&mut tilt);
        assert_eq!((tilt.choice(), phone.asked()), (Some(true), 1));
        // It remembers the answer.
        let mut tilt = phone.tilt();
        hold(&mut tilt);
        assert_eq!(phone.asked(), 1);
        // The player takes it back in the settings of the phone.
        phone.answers(&mut tilt, Permission::Missing);
        hold(&mut tilt);
        assert_eq!((tilt.choice(), phone.asked()), (Some(true), 2));
    }

    #[test]
    fn after_a_no_only_the_switch_asks_a_phone_again() {
        let phone = Phone::new(Permission::Missing);
        let mut tilt = phone.tilt();
        // Something else came to the front, which is no answer.
        phone.answers(&mut tilt, Permission::Missing);
        assert_eq!(tilt.choice(), Some(true));
        hold(&mut tilt);
        phone.answers(&mut tilt, Permission::Missing);
        for mut tilt in [tilt, phone.tilt()] {
            hold(&mut tilt);
            assert_eq!((tilt.choice(), tilt.is_missing()), (Some(false), true));
        }
        assert_eq!(phone.asked(), 1);
        let mut tilt = phone.tilt();
        tilt.choose(true);
        assert_eq!((tilt.choice(), phone.asked()), (Some(true), 2));
        phone.answers(&mut tilt, Permission::Given);
        hold(&mut tilt);
        assert_eq!((tilt.choice(), tilt.is_missing()), (Some(true), false));
        assert_eq!((phone.asked(), phone.tilt().choice()), (2, Some(true)));
    }

    #[test]
    fn nobody_is_asked_where_no_permission_is_needed() {
        let phone = Phone::new(Permission::Given);
        let mut tilt = phone.tilt();
        hold(&mut tilt);
        tilt.choose(false);
        tilt.choose(true);
        hold(&mut tilt);
        assert_eq!((tilt.choice(), phone.asked()), (Some(true), 0));
    }

    #[test]
    fn a_card_can_always_be_read() {
        assert_eq!(shown(Vec2::ZERO), Vec2::ZERO);
        // A small turn shows more than it would on a real card.
        assert_near(shown(vec2(0.1, 0.0)), vec2(0.16, 0.0), 5e-3);
        let far = shown(vec2(0.9, -1.2));
        assert!(far.length() < 0.7501);
        assert_near(far / far.length(), vec2(0.6, -0.8), 1e-3);
    }
}
