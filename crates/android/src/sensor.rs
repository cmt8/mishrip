//! Feels how the phone is turned.
//!
//! Android only hands out readings to a thread that waits for them. The game's own thread waits for
//! touches in a way that leaves no room for anything else, so this has another one, which only
//! lives while a card is held.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use mishrip::keep;
use mishrip::tilt::{Attitude, Permission, Sensor};
use winit::platform::android::activity::AndroidApp;
use winit::platform::android::activity::ndk_sys::{
    ALooper_pollOnce, ALooper_prepare, ASENSOR_TYPE_ACCELEROMETER,
    ASENSOR_TYPE_GAME_ROTATION_VECTOR, ASensor, ASensorEvent, ASensorEventQueue,
    ASensorEventQueue_disableSensor, ASensorEventQueue_enableSensor, ASensorEventQueue_getEvents,
    ASensorEventQueue_setEventRate, ASensorManager, ASensorManager_createEventQueue,
    ASensorManager_destroyEventQueue, ASensorManager_getDefaultSensor,
    ASensorManager_getInstanceForPackage,
};

use crate::java;

/// How long to wait from one reading to the next, in microseconds.
const PAUSE: i32 = 10_000;

/// What there is in the phone, the better one first.
#[derive(Clone, Copy)]
enum Kind {
    /// Works out how the phone is turned from all that it feels.
    Rotation,
    /// Only feels the pull of the ground. Every phone has it.
    Ground,
}

impl Kind {
    fn number(self) -> i32 {
        match self {
            Self::Rotation => ASENSOR_TYPE_GAME_ROTATION_VECTOR,
            Self::Ground => ASENSOR_TYPE_ACCELEROMETER,
        }
    }
}

pub struct Phone {
    android: AndroidApp,
    reading: Option<Arc<Reading>>,
}

/// What the thread shares with the game.
#[derive(Default)]
struct Reading {
    is_over: AtomicBool,
    latest: Mutex<Option<Attitude>>,
}

/// The sensor of this phone, if it has any that is good for this.
pub fn find(android: &AndroidApp) -> Option<Box<dyn Sensor>> {
    best(manager()?)?;
    Some(Box::new(Phone {
        android: android.clone(),
        reading: None,
    }))
}

impl Sensor for Phone {
    fn turn_on(&mut self, on: bool) {
        if let Some(reading) = self.reading.take() {
            reading.is_over.store(true, Ordering::Relaxed);
        }
        if on {
            let reading = Arc::new(Reading::default());
            self.reading = Some(reading.clone());
            let quarters = java::quarters(&self.android);
            thread::spawn(move || read(&reading, quarters));
        }
    }

    fn read(&self) -> Option<Attitude> {
        let latest = self.reading.as_ref()?.latest.lock();
        *latest.unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(&self) {
        /// Android does not tell whether it has asked before.
        const SETTING: &str = "asked-for-sensors";
        java::ask_for_sensors(&self.android, keep::setting(SETTING).is_some());
        keep::set(SETTING, "yes");
    }

    fn permission(&self) -> Permission {
        match java::lacks_sensors(&self.android) {
            true => Permission::Missing,
            false => Permission::Given,
        }
    }
}

fn manager() -> Option<*mut ASensorManager> {
    let manager = unsafe { ASensorManager_getInstanceForPackage(c"app.mishrip".as_ptr()) };
    (!manager.is_null()).then_some(manager)
}

fn best(manager: *mut ASensorManager) -> Option<(Kind, *const ASensor)> {
    [Kind::Rotation, Kind::Ground].into_iter().find_map(|kind| {
        let sensor = unsafe { ASensorManager_getDefaultSensor(manager, kind.number()) };
        (!sensor.is_null()).then_some((kind, sensor))
    })
}

/// Keeps the latest reading up to date until that is over.
fn read(reading: &Reading, quarters: i32) -> Option<()> {
    /// Any number, to tell readings from other things that a thread can wait for.
    const READINGS: i32 = 1;
    /// In milliseconds. It has to look from time to time whether this is over.
    const PATIENCE: i32 = 50;
    let manager = manager()?;
    let (kind, sensor) = best(manager)?;
    unsafe {
        let looper = ALooper_prepare(0);
        let queue = ASensorManager_createEventQueue(manager, looper, READINGS, None, null_mut());
        if queue.is_null() {
            return None;
        }
        if ASensorEventQueue_enableSensor(queue, sensor) < 0 {
            log::warn!("the sensor does not turn on");
        }
        ASensorEventQueue_setEventRate(queue, sensor, PAUSE);
        while !reading.is_over.load(Ordering::Relaxed) {
            ALooper_pollOnce(PATIENCE, null_mut(), null_mut(), null_mut());
            if let Some(event) = latest(queue) {
                let attitude = attitude(kind, event, quarters);
                let mut latest = reading.latest.lock();
                **latest.as_mut().ok()? = Some(attitude);
            }
        }
        ASensorEventQueue_disableSensor(queue, sensor);
        ASensorManager_destroyEventQueue(manager, queue);
    }
    Some(())
}

/// The last one of all readings that are there. The others are out of date.
fn latest(queue: *mut ASensorEventQueue) -> Option<[f32; 16]> {
    let mut last = None;
    loop {
        let mut event = std::mem::MaybeUninit::<ASensorEvent>::zeroed();
        let count = unsafe { ASensorEventQueue_getEvents(queue, event.as_mut_ptr(), 1) };
        if count <= 0 {
            return last;
        }
        last = Some(unsafe { event.assume_init().__bindgen_anon_1.__bindgen_anon_1.data });
    }
}

fn attitude(kind: Kind, [x, y, z, w, ..]: [f32; 16], quarters: i32) -> Attitude {
    match kind {
        Kind::Rotation => Attitude::from_rotation([x, y, z, w], quarters),
        Kind::Ground => Attitude::from_up([x, y, z], quarters),
    }
}
