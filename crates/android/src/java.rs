//! What only the Java side of Android can do. There is no Java in this app: it calls the classes
//! that every phone has.

use jni::errors::Result;
use jni::objects::JObject;
use jni::{Env, JValue, JavaVM, jni_sig, jni_str, sys};
use winit::platform::android::activity::AndroidApp;

/// `android.R.id.content`, which holds what an app shows.
const CONTENT: i32 = 0x0102_0002;

/// What an app needs on GrapheneOS to feel how the phone is tilted. No other Android has it.
const SENSORS: &str = "android.permission.OTHER_SENSORS";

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
    let answer = tell(android, |env, activity| {
        let windows = jni_sig!(() -> android.view.WindowManager);
        let windows = env.call_method(activity, jni_str!("getWindowManager"), windows, &[])?;
        // There is a newer way, but not on phones before Android 11.
        let display = jni_sig!(() -> android.view.Display);
        let get = jni_str!("getDefaultDisplay");
        let display = env.call_method(&windows.l()?, get, display, &[])?;
        let rotation = jni_str!("getRotation");
        env.call_method(&display.l()?, rotation, jni_sig!(() -> jint), &[])?
            .i()
    });
    answer.unwrap_or_else(|error| {
        log::warn!("Android does not tell how the screen is turned: {error}");
        0
    })
}

/// Whether the player would have to allow the game to use the sensors first.
pub fn lacks_sensors(android: &AndroidApp) -> bool {
    /// `PackageManager.PERMISSION_GRANTED`
    const GRANTED: i32 = 0;
    let answer = tell(android, |env, activity| {
        let name = env.new_string(SENSORS)?;
        let manager = jni_sig!(() -> android.content.pm.PackageManager);
        let manager = env.call_method(activity, jni_str!("getPackageManager"), manager, &[])?;
        let about = [JValue::Object(&name), JValue::Int(0)];
        let info =
            jni_sig!((name: java.lang.String, flags: jint) -> android.content.pm.PermissionInfo);
        env.call_method(&manager.l()?, jni_str!("getPermissionInfo"), info, &about)?;
        let check = jni_sig!((name: java.lang.String) -> jint);
        let found = env.call_method(
            activity,
            jni_str!("checkSelfPermission"),
            check,
            &about[..1],
        )?;
        Ok(found.i()? != GRANTED)
    });
    // Everywhere else Android has never heard of it, which is an error, and nothing is lacking.
    answer.unwrap_or(false)
}

/// Has Android ask the player whether the game may use the sensors. After two noes it does not ask
/// any more, so then this opens the page of its settings where the player can still allow it.
pub fn ask_for_sensors(android: &AndroidApp, has_asked_before: bool) {
    ask(android, move |env, activity| {
        let name = env.new_string(SENSORS)?;
        // Android would have the game explain itself after the first no, but not after the second.
        let explain = jni_str!("shouldShowRequestPermissionRationale");
        let asks = jni_sig!((name: java.lang.String) -> jboolean);
        let asks = env.call_method(activity, explain, asks, &[JValue::Object(&name)])?;
        if has_asked_before && !asks.z()? {
            return open_settings(env, activity);
        }
        let names = env.new_object_array(1, jni_str!("java/lang/String"), &name)?;
        let request = jni_sig!((names: [java.lang.String], code: jint));
        let what = [JValue::Object(&names), JValue::Int(0)];
        env.call_method(activity, jni_str!("requestPermissions"), request, &what)?;
        Ok(())
    });
}

/// Opens the page on which Android shows what this game may do.
fn open_settings(env: &mut Env, activity: &JObject) -> Result<()> {
    let package = jni_sig!(() -> java.lang.String);
    let package = env.call_method(activity, jni_str!("getPackageName"), package, &[])?;
    let (scheme, package) = (env.new_string("package")?, package.l()?);
    let nothing = JObject::null();
    let parts = [&scheme, &package, &nothing].map(JValue::Object);
    let join = jni_sig!(
        (scheme: java.lang.String, part: java.lang.String, fragment: java.lang.String)
            -> android.net.Uri
    );
    let class = jni_str!("android/net/Uri");
    let game = env.call_static_method(class, jni_str!("fromParts"), join, &parts)?;
    let (page, game) = (
        env.new_string("android.settings.APPLICATION_DETAILS_SETTINGS")?,
        game.l()?,
    );
    let new = jni_sig!((action: java.lang.String, data: android.net.Uri));
    let class = jni_str!("android/content/Intent");
    let intent = env.new_object(class, new, &[JValue::Object(&page), JValue::Object(&game)])?;
    let start = jni_sig!((intent: android.content.Intent));
    let intent = [JValue::Object(&intent)];
    env.call_method(activity, jni_str!("startActivity"), start, &intent)?;
    Ok(())
}

/// Has the activity answer a question right away.
fn tell<T>(
    android: &AndroidApp,
    question: impl FnOnce(&mut Env, &JObject) -> Result<T>,
) -> Result<T> {
    JavaVM::singleton()?.attach_current_thread(|env| {
        let activity = android.activity_as_ptr() as sys::jobject;
        let activity = unsafe { env.as_cast_raw::<JObject>(&activity)? };
        question(env, &activity)
    })
}

/// Asks something of the activity, on the thread where Android wants to be asked.
fn ask(
    android: &AndroidApp,
    question: impl FnOnce(&mut Env, &JObject) -> Result<()> + Send + 'static,
) {
    let app = android.clone();
    android.run_on_java_main_thread(Box::new(move || {
        if let Err(error) = tell(&app, question) {
            log::warn!("Android did not do it: {error}");
        }
    }));
}
