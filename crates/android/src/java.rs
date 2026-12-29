//! What only the Java side of Android can do. There is no Java in this app: it calls the classes
//! that every phone has.

use jni::errors::Result;
use jni::objects::JObject;
use jni::{Env, JValue, JavaVM, jni_sig, jni_str, sys};
use winit::platform::android::activity::AndroidApp;

/// `android.R.id.content`, which holds what an app shows.
const CONTENT: i32 = 0x0102_0002;

/// Puts a frame around the view that Android measures for games. The game is drawn on the whole
/// screen, and the frame keeps clear of the bars and the camera, so the measures of the view tell
/// where there is room for text and buttons. Call it while the activity is being made.
pub fn frame(vm: *mut sys::JavaVM, activity: sys::jobject) {
    let vm = unsafe { JavaVM::from_raw(vm) };
    let framed = vm.attach_current_thread(|env| {
        let activity = unsafe { env.as_cast_raw::<JObject>(&activity)? };
        put_in_frame(env, &activity)
    });
    if let Err(error) = framed {
        log::warn!("the edges of the screen are unknown: {error}");
    }
}

fn put_in_frame(env: &mut Env, activity: &JObject) -> Result<()> {
    let find = jni_sig!((id: jint) -> android.view.View);
    let content = [JValue::Int(CONTENT)];
    let content = env.call_method(activity, jni_str!("findViewById"), find, &content)?;
    let content = content.l()?;
    let first = [JValue::Int(0)];
    let child = jni_sig!((index: jint) -> android.view.View);
    let view = env.call_method(&content, jni_str!("getChildAt"), child, &first)?;
    let remove = jni_sig!((index: jint));
    env.call_method(&content, jni_str!("removeViewAt"), remove, &first)?;

    let new = jni_sig!((context: android.content.Context));
    let class = jni_str!("android/widget/FrameLayout");
    let frame = env.new_object(class, new, &[JValue::Object(activity)])?;
    let fits = jni_str!("setFitsSystemWindows");
    env.call_method(
        &frame,
        fits,
        jni_sig!((fits: jboolean)),
        &[JValue::Bool(true)],
    )?;
    let add = jni_sig!((view: android.view.View));
    env.call_method(
        &frame,
        jni_str!("addView"),
        &add,
        &[JValue::Object(&view.l()?)],
    )?;
    let show = jni_str!("setContentView");
    env.call_method(activity, show, &add, &[JValue::Object(&frame)])?;
    Ok(())
}

/// Goes back to where the player came from, and keeps the game as it is for the next time.
pub fn leave(android: &AndroidApp) {
    ask(android, |env, activity| {
        let from_anywhere = [JValue::Bool(true)];
        let leave = jni_sig!((from_anywhere: jboolean) -> jboolean);
        env.call_method(activity, jni_str!("moveTaskToBack"), leave, &from_anywhere)?;
        Ok(())
    });
}

/// The left, top, right and bottom side of an area in pixels.
pub type Area = [i32; 4];

/// Has Android leave the swipes that start in an area to the game. It would take those at the edge
/// of the screen for going back.
pub fn reserve(android: &AndroidApp, area: Option<Area>) {
    /// Android 10, the first one that goes back like that.
    const FIRST: i32 = 29;
    if AndroidApp::sdk_version() < FIRST {
        return;
    }
    ask(android, move |env, activity| {
        let list = env.new_object(jni_str!("java/util/ArrayList"), jni_sig!(()), &[])?;
        if let Some(sides) = area {
            let new = jni_sig!((left: jint, top: jint, right: jint, bottom: jint));
            let sides = sides.map(JValue::Int);
            let area = env.new_object(jni_str!("android/graphics/Rect"), new, &sides)?;
            let add = jni_sig!((area: java.lang.Object) -> jboolean);
            env.call_method(&list, jni_str!("add"), add, &[JValue::Object(&area)])?;
        }
        let window = jni_sig!(() -> android.view.Window);
        let window = env.call_method(activity, jni_str!("getWindow"), window, &[])?;
        let reserve = jni_str!("setSystemGestureExclusionRects");
        let areas = jni_sig!((areas: java.util.List));
        env.call_method(&window.l()?, reserve, areas, &[JValue::Object(&list)])?;
        Ok(())
    });
}

/// By how many quarters of a turn the picture on the screen is turned against the phone, clockwise.
pub fn quarters(android: &AndroidApp) -> i32 {
    let answer = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| {
            let activity = android.activity_as_ptr() as sys::jobject;
            let activity = unsafe { env.as_cast_raw::<JObject>(&activity)? };
            let windows = jni_sig!(() -> android.view.WindowManager);
            let windows = env.call_method(&activity, jni_str!("getWindowManager"), windows, &[])?;
            // There is a newer way, but not on phones before Android 11.
            let display = jni_sig!(() -> android.view.Display);
            let get = jni_str!("getDefaultDisplay");
            let display = env.call_method(&windows.l()?, get, display, &[])?;
            let rotation = jni_str!("getRotation");
            env.call_method(&display.l()?, rotation, jni_sig!(() -> jint), &[])?
                .i()
        })
    });
    answer.unwrap_or_else(|error| {
        log::warn!("Android does not tell how the screen is turned: {error}");
        0
    })
}

/// Asks something of the activity, on the thread where Android wants to be asked.
fn ask(
    android: &AndroidApp,
    question: impl FnOnce(&mut Env, &JObject) -> Result<()> + Send + 'static,
) {
    let app = android.clone();
    android.run_on_java_main_thread(Box::new(move || {
        let answer = JavaVM::singleton().and_then(|vm| {
            vm.attach_current_thread(|env| {
                let activity = app.activity_as_ptr() as sys::jobject;
                let activity = unsafe { env.as_cast_raw::<JObject>(&activity)? };
                question(env, &activity)
            })
        });
        if let Err(error) = answer {
            log::warn!("Android did not do it: {error}");
        }
    }));
}
