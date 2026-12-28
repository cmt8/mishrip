//! What Android calls, on a thread of its own. The library `android-activity` answers and passes
//! most of it on to the game. This adds what it leaves out.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use eframe::egui::Context;
use winit::platform::android::activity::ndk_sys::{
    ANativeActivity, ANativeActivity_onCreate, ANativeActivityCallbacks, ANativeWindow, ARect,
};

use crate::java;

/// How the library answers.
static ANSWERS: OnceLock<ANativeActivityCallbacks> = OnceLock::new();

/// To draw the game again when Android has moved something.
static GAME: OnceLock<Context> = OnceLock::new();

/// How many frames the game has begun.
static FRAMES: Mutex<u64> = Mutex::new(0);
static NEXT_FRAME: Condvar = Condvar::new();

/// Whether Android is waiting for a frame.
static AWAITED: AtomicBool = AtomicBool::new(false);

/// Whether the game is in front. It does not draw otherwise.
static IN_FRONT: AtomicBool = AtomicBool::new(false);

/// Android calls this first, because the manifest tells it to.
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
        ANSWERS.set(*callbacks).ok();
        callbacks.onResume = Some(on_resume);
        callbacks.onPause = Some(on_pause);
        callbacks.onNativeWindowRedrawNeeded = Some(on_redraw_needed);
        callbacks.onContentRectChanged = Some(on_measured);
        callbacks.onDestroy = Some(on_destroy);
    }
}

/// The game has started, and draws itself with this.
pub fn starts(game: &Context) {
    GAME.set(game.clone()).ok();
}

/// Whether nothing else is in front of the game.
pub fn is_in_front() -> bool {
    IN_FRONT.load(Ordering::Relaxed)
}

/// The game begins a frame, so the one before it is on the screen.
pub fn begins_frame(game: &Context) {
    *FRAMES.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    NEXT_FRAME.notify_all();
    if AWAITED.load(Ordering::Relaxed) {
        game.request_repaint();
    }
}

/// Makes the game draw by means of `ask`, and waits until it has begun so many more frames.
fn wait_for_frames(more: u64, patience: Duration, ask: impl FnOnce()) {
    AWAITED.store(true, Ordering::Relaxed);
    let begun = FRAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let enough = *begun + more;
    drop(begun);
    ask();
    let begun = FRAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let wait = NEXT_FRAME.wait_timeout_while(begun, patience, |begun| *begun < enough);
    drop(wait);
    AWAITED.store(false, Ordering::Relaxed);
}

fn draw_again() {
    if let Some(game) = GAME.get() {
        game.request_repaint();
    }
}

unsafe extern "C" fn on_resume(activity: *mut ANativeActivity) {
    IN_FRONT.store(true, Ordering::Relaxed);
    if let Some(answer) = ANSWERS.get().and_then(|answers| answers.onResume) {
        unsafe { answer(activity) };
    }
}

/// Something else comes to the front. The game can still draw one frame, in which it lets go of the
/// loudspeakers.
unsafe extern "C" fn on_pause(activity: *mut ANativeActivity) {
    /// Whatever comes to the front has to wait for this.
    const PATIENCE: Duration = Duration::from_millis(200);
    IN_FRONT.store(false, Ordering::Relaxed);
    wait_for_frames(1, PATIENCE, draw_again);
    if let Some(answer) = ANSWERS.get().and_then(|answers| answers.onPause) {
        unsafe { answer(activity) };
    }
}

/// Android shows the window as soon as this returns, whatever is in it. So this waits until the
/// game has drawn itself. The wallpaper would shine through at the start otherwise.
unsafe extern "C" fn on_redraw_needed(activity: *mut ANativeActivity, window: *mut ANativeWindow) {
    /// Android calls an app dead when it does not answer for five.
    const PATIENCE: Duration = Duration::from_secs(2);
    let answer = || {
        if let Some(answer) = ANSWERS
            .get()
            .and_then(|answers| answers.onNativeWindowRedrawNeeded)
        {
            unsafe { answer(activity, window) };
        }
    };
    if is_in_front() {
        // The game may be in the middle of a frame that is out of date.
        wait_for_frames(2, PATIENCE, answer);
    } else {
        answer();
    }
}

/// The bars have moved, for example as the taskbar of a tablet was pinned. Android does not ask for
/// a new picture then, and the game would stay below them.
unsafe extern "C" fn on_measured(activity: *mut ANativeActivity, free: *const ARect) {
    if let Some(answer) = ANSWERS
        .get()
        .and_then(|answers| answers.onContentRectChanged)
    {
        unsafe { answer(activity, free) };
    }
    draw_again();
}

/// Ends the whole process along with the activity. The game could not start a second time in it,
/// and Android would wait forever for the first one to end.
unsafe extern "C" fn on_destroy(_activity: *mut ANativeActivity) {
    unsafe { libc::_exit(0) }
}
