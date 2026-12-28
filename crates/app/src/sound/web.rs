//! Plays sounds in the browser, which mixes them by itself.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use eframe::wasm_bindgen::closure::Closure;
use eframe::wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::js_sys::{Promise, Reflect};
use web_sys::{
    AddEventListenerOptions, AudioBuffer, AudioBufferOptions, AudioContext, AudioContextState,
    ChannelCountMode, GainNode, UserActivation, window,
};

use super::clips::{self, RATE};
use super::clock::Clock;
use super::room::{Room, soft};
use super::score::Cue;

/// The sound card may sleep when nothing has been heard for this many seconds.
const IDLE: f64 = 30.0;
/// So much later than wanted is everything heard, in seconds. The clock of the browser jumps by
/// about twice as much.
const LATER: f64 = 0.01;

/// Browsers allow no sound before one of these. Which of them count depends on the browser, and
/// on whether it is a mouse or a finger.
const TOUCHES: [&str; 4] = ["pointerdown", "pointerup", "touchend", "keydown"];

pub struct Player(Rc<Stage>);

#[derive(Default)]
struct Stage {
    /// Whether there may be something to play.
    awake: Cell<bool>,
    /// Those that have been made so far.
    clips: RefCell<Vec<AudioBuffer>>,
    /// Somebody is making them, or has done so.
    started: Cell<bool>,
    /// The part of the browser that plays sound. There is none before the first click.
    context: RefCell<Option<AudioContext>>,
    /// Everything that is heard goes through here.
    desk: RefCell<Option<Desk>>,
    clock: RefCell<Clock>,
    /// When the last sound will have ended.
    quiet: Cell<f64>,
    /// Somebody is waiting for that.
    watched: Cell<bool>,
}

impl Player {
    /// Makes the clips at once if `awake`, and otherwise not before they are needed.
    pub fn new(awake: bool) -> Self {
        let mut player = Self(Rc::default());
        if let Err(error) = player.0.clone().listen() {
            log::warn!("there is no sound: {error:?}");
        }
        if awake {
            player.wake();
        }
        player
    }

    /// Gets ready to play.
    pub fn wake(&mut self) {
        let stage = &self.0;
        stage.awake.set(true);
        if !stage.started.replace(true) {
            spawn_local(stage.clone().make());
        }
        // Whoever turns the sound on has just clicked on something.
        stage.resume();
    }

    pub fn play(&mut self, cues: Vec<Cue>) {
        self.0.play(&cues).ok();
        self.0.clone().watch();
    }

    /// Lets everything fade away at once.
    pub fn hush(&mut self) {
        self.0.awake.set(false);
        if let Some(desk) = self.0.desk.take() {
            desk.fade().ok();
        }
    }
}

impl Stage {
    /// egui hears of a click only when it draws the next frame, which is too late for browsers.
    fn listen(self: Rc<Self>) -> Result<(), JsValue> {
        let window = window().ok_or("there is no window")?;
        let touched = Closure::<dyn Fn()>::new(move || {
            if self.awake.get() {
                self.resume();
                self.clone().watch();
            }
        });
        let options = AddEventListenerOptions::new();
        // Before anything on the page can keep the event for itself.
        options.set_capture(true);
        options.set_passive(true);
        for touch in TOUCHES {
            window.add_event_listener_with_callback_and_add_event_listener_options(
                touch,
                touched.as_ref().unchecked_ref(),
                &options,
            )?;
        }
        // It listens for as long as the page is open.
        touched.forget();
        Ok(())
    }

    /// Makes the clips, with a pause after each so that the picture does not stop.
    async fn make(self: Rc<Self>) {
        for (kind, variant) in clips::all() {
            match buffer(&[&clips::make(kind, variant)], RATE) {
                Ok(clip) => self.clips.borrow_mut().push(clip),
                Err(error) => return log::warn!("there is no sound: {error:?}"),
            }
            sleep(0).await;
        }
    }

    /// Lets the browser play, if it does so already or may start now.
    fn resume(&self) {
        let mut context = self.context.borrow_mut();
        if context.is_none() && may_start() {
            match AudioContext::new() {
                Ok(new) => *context = Some(new),
                Err(error) => {
                    log::warn!("there is no sound: {error:?}");
                    // It would not work the next time either.
                    self.awake.set(false);
                }
            }
        }
        if let Some(context) = &*context
            && context.state() != AudioContextState::Running
        {
            forget(context.resume());
        }
    }

    fn play(&self, cues: &[Cue]) -> Result<(), JsValue> {
        let context = self.context.borrow();
        let Some(context) = &*context else {
            return Ok(());
        };
        if context.state() != AudioContextState::Running {
            // It was asleep, and has been told to wake up.
            forget(context.resume());
        }
        let mut desk = self.desk.borrow_mut();
        let desk = match &mut *desk {
            Some(desk) => desk,
            none => none.insert(Desk::new(context)?),
        };
        let now = window().and_then(|window| window.performance());
        let now = now.map_or(0.0, |clock| clock.now() / 1000.0);
        let mut clock = self.clock.borrow_mut();
        clock.compare(now, context.current_time());
        let now = (clock.sound(now) + LATER).max(0.0);
        let clips = self.clips.borrow();
        for cue in cues {
            // In the first moments, some have not been made yet.
            let Some(clip) = clips.get(cue.clip) else {
                continue;
            };
            let start = now + f64::from(cue.delay);
            desk.add(context, clip, cue, start)?;
            let end = start + clip.duration() / f64::from(cue.rate);
            self.quiet.set(self.quiet.get().max(end));
        }
        Ok(())
    }

    /// Lets the sound card sleep once nothing has been heard for a while.
    fn watch(self: Rc<Self>) {
        if self.watched.replace(true) {
            return;
        }
        spawn_local(async move {
            loop {
                sleep(5000).await;
                let context = self.context.borrow();
                let Some(context) = &*context else { break };
                if context.current_time() > self.quiet.get() + IDLE {
                    forget(context.suspend());
                    break;
                }
            }
            self.watched.set(false);
        });
    }
}

/// Where all sounds come together. It does the same as the mixer of the native version.
struct Desk {
    context: AudioContext,
    /// Takes in every clip.
    all: GainNode,
    /// The last thing on the way to the loudspeakers.
    end: GainNode,
}

impl Desk {
    /// The browser cuts off what is louder than 1 before it is made softer.
    const LOUDEST: f32 = 4.0;

    fn new(context: &AudioContext) -> Result<Self, JsValue> {
        let all = context.create_gain()?;
        let scale = context.create_gain()?;
        scale.gain().set_value(1.0 / Self::LOUDEST);
        let shaper = context.create_wave_shaper()?;
        shaper.set_curve_opt_f32_slice(Some(&mut curve()));
        let end = context.create_gain()?;
        all.connect_with_audio_node(&scale)?;
        scale.connect_with_audio_node(&shaper)?;
        shaper.connect_with_audio_node(&end)?;
        end.connect_with_audio_node(&context.destination())?;

        // The room hears both sides together. Browsers take half of each.
        let both = context.create_gain()?;
        both.set_channel_count(1);
        both.set_channel_count_mode(ChannelCountMode::Explicit);
        both.gain().set_value(2.0);
        let room = context.create_convolver()?;
        room.set_normalize(false);
        room.set_buffer(Some(&echoes(context.sample_rate())?));
        all.connect_with_audio_node(&both)?;
        both.connect_with_audio_node(&room)?;
        room.connect_with_audio_node(&scale)?;
        Ok(Self {
            context: context.clone(),
            all,
            end,
        })
    }

    /// Starts a clip at that time.
    fn add(
        &self,
        context: &AudioContext,
        clip: &AudioBuffer,
        cue: &Cue,
        start: f64,
    ) -> Result<(), JsValue> {
        let source = context.create_buffer_source()?;
        source.set_buffer(Some(clip));
        source.playback_rate().set_value(cue.rate);
        let gain = context.create_gain()?;
        gain.gain().set_value(cue.gain);
        let place = context.create_stereo_panner()?;
        place.pan().set_value(cue.pan);
        source.connect_with_audio_node(&gain)?;
        gain.connect_with_audio_node(&place)?;
        place.connect_with_audio_node(&self.all)?;
        source.start_with_when(start)
    }

    fn fade(&self) -> Result<(), JsValue> {
        let now = self.context.current_time();
        self.end.gain().set_value_at_time(1.0, now)?;
        self.end
            .gain()
            .linear_ramp_to_value_at_time(0.0, now + 0.01)?;
        Ok(())
    }
}

/// What `soft` does to all samples from the lowest to the highest.
fn curve() -> Vec<f32> {
    const HALF: i32 = 2048;
    (-HALF..=HALF)
        .map(|i| soft(Desk::LOUDEST * i as f32 / HALF as f32))
        .collect()
}

/// What is heard in the room after a single click.
fn echoes(rate: f32) -> Result<AudioBuffer, JsValue> {
    let mut room = Room::new(rate);
    let long = (Room::LONG * rate) as usize;
    let (left, right): (Vec<f32>, Vec<f32>) = (0..long)
        .map(|i| room.next(if i == 0 { 1.0 } else { 0.0 }).into())
        .unzip();
    buffer(&[&left, &right], rate)
}

fn buffer(sides: &[&[f32]], rate: f32) -> Result<AudioBuffer, JsValue> {
    let options = AudioBufferOptions::new(sides[0].len() as u32, rate);
    options.set_number_of_channels(sides.len() as u32);
    let buffer = AudioBuffer::new(&options)?;
    for (i, side) in sides.iter().enumerate() {
        buffer.copy_to_channel(side, i as i32)?;
    }
    Ok(buffer)
}

/// Whether there has been a click or a key press. Browsers complain about whoever starts too
/// early.
fn may_start() -> bool {
    let Some(window) = window() else { return false };
    match Reflect::get(&window.navigator(), &"userActivation".into()) {
        Ok(activation) if !activation.is_undefined() => activation
            .unchecked_into::<UserActivation>()
            .has_been_active(),
        // Older ones do not tell.
        _ => true,
    }
}

/// Lets something go on by itself, whatever comes of it.
fn forget(promise: Result<Promise, JsValue>) {
    if let Ok(promise) = promise {
        spawn_local(async {
            JsFuture::from(promise).await.ok();
        });
    }
}

async fn sleep(milliseconds: i32) {
    let promise = Promise::new(&mut |resolve, _| {
        if let Some(window) = window() {
            window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds)
                .ok();
        }
    });
    JsFuture::from(promise).await.ok();
}
