//! Starts the game on Android, and looks after what is different on a phone: the edges of the
//! screen, the back gesture, and touches that Android takes for itself.
#![cfg(target_os = "android")]

mod java;

use eframe::egui::{
    Context, Event, Key, Modifiers, PointerButton, RawInput, SafeAreaInsets, TouchPhase, Ui,
    UiBuilder, vec2,
};
use eframe::epaint::MarginF32;
use mishrip::Mishrip;
use std::ffi::c_void;
use std::sync::OnceLock;
use winit::platform::android::activity::AndroidApp;
use winit::platform::android::activity::ndk_sys::{
    ANativeActivity, ANativeActivity_onCreate, ARect,
};

/// The game, to draw it again when Android has moved something.
static SCREEN: OnceLock<Context> = OnceLock::new();

/// What learns first of a change of the free area.
static MEASURE: OnceLock<unsafe extern "C" fn(*mut ANativeActivity, *const ARect)> =
    OnceLock::new();

/// Android calls this first, as the manifest tells it to.
///
/// # Safety
///
/// Only Android can call this, with an activity that it has just made.
#[unsafe(no_mangle)]
unsafe extern "C" fn mishrip_on_create(
    activity: *mut ANativeActivity,
    state: *mut c_void,
    size: usize,
) {
    unsafe {
        java::frame((*activity).vm.cast(), (*activity).clazz.cast());
        ANativeActivity_onCreate(activity, state, size);
        let callbacks = &mut *(*activity).callbacks;
        if let Some(measure) = callbacks.onContentRectChanged.replace(on_measured) {
            MEASURE.set(measure).ok();
        }
        callbacks.onDestroy = Some(on_destroy);
    }
}

/// The bars or the camera have moved, for example as the phone was turned upside down. Nobody else
/// would draw the game anew for that.
unsafe extern "C" fn on_measured(activity: *mut ANativeActivity, free: *const ARect) {
    if let Some(measure) = MEASURE.get() {
        unsafe { measure(activity, free) };
    }
    if let Some(screen) = SCREEN.get() {
        screen.request_repaint();
    }
}

/// Ends the whole process along with the activity. The game could not start a second time in it,
/// and Android would wait forever for the first one to end.
unsafe extern "C" fn on_destroy(_activity: *mut ANativeActivity) {
    unsafe { libc::_exit(0) }
}

/// The game itself starts here, on a thread of its own.
#[unsafe(no_mangle)]
fn android_main(android: AndroidApp) {
    let log = android_logger::Config::default().with_tag("mishrip");
    android_logger::init_once(log.with_max_level(log::LevelFilter::Warn));

    // Android calls the folder in here "files", and the one next to it "cache".
    if let Some(files) = android.internal_data_path()
        && let Some(folder) = files.parent()
    {
        mishrip::keep::keep_in(folder.to_owned());
    }
    let options = eframe::NativeOptions {
        android_app: Some(android.clone()),
        ..Default::default()
    };
    let start: eframe::AppCreator<'_> = Box::new(|cc| {
        SCREEN.set(cc.egui_ctx.clone()).ok();
        let game = Mishrip::new(cc, None);
        Ok(Box::new(Phone { game, android }))
    });
    if let Err(error) = eframe::run_native("mishrip", options, start) {
        log::error!("could not start: {error}");
    }
}

/// The game with a phone around it.
struct Phone {
    game: Mishrip,
    android: AndroidApp,
}

impl eframe::App for Phone {
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        input.safe_area_insets = covered(&self.android, ctx, input);
        let_go(input);
        if self.game.is_on_shelf() && goes_back(ctx, input) {
            java::leave(&self.android);
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let free = UiBuilder::new().max_rect(ui.ctx().content_rect());
        self.game.ui(&mut ui.new_child(free), frame);
    }
}

/// How much of each edge lies below the bars of Android and the camera.
fn covered(android: &AndroidApp, ctx: &Context, input: &RawInput) -> Option<SafeAreaInsets> {
    let screen = input.screen_rect?;
    let free = android.content_rect();
    // Android has not measured anything yet when the game starts.
    if free.right <= free.left || free.bottom <= free.top {
        return None;
    }
    let points = |pixels: i32| pixels as f32 / ctx.pixels_per_point();
    Some(SafeAreaInsets(MarginF32 {
        left: points(free.left).max(0.0),
        right: (screen.right() - points(free.right)).max(0.0),
        top: points(free.top).max(0.0),
        bottom: (screen.bottom() - points(free.bottom)).max(0.0),
    }))
}

/// Lifts the finger off when Android takes over a touch, for example to go back. The game would
/// hold on to a half torn pack until the next touch otherwise.
fn let_go(input: &mut RawInput) {
    let taken = input.events.iter().enumerate().find_map(|(i, event)| {
        let Event::Touch { phase, pos, .. } = event else {
            return None;
        };
        (*phase == TouchPhase::Cancel).then_some((i, *pos))
    });
    let Some((i, pos)) = taken else {
        return;
    };
    let lift = Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    };
    // The detour keeps this from being a tap.
    let away = Event::PointerMoved(pos + vec2(100.0, 0.0));
    let back = Event::PointerMoved(pos);
    input.events.splice(i..i, [away, back, lift]);
}

/// Whether the back key goes down, or the player swipes in from the side. The game has its own use
/// for it unless it is on the shelf.
fn goes_back(ctx: &Context, input: &RawInput) -> bool {
    let is_press = |event: &Event| {
        matches!(
            event,
            Event::Key {
                key: Key::BrowserBack,
                pressed: true,
                ..
            }
        )
    };
    // A key that is held down is pressed over and over.
    let held = ctx.input(|input| input.key_down(Key::BrowserBack));
    !held && input.events.iter().any(is_press)
}
