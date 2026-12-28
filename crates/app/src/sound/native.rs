//! Plays sounds natively, through whatever the system has for that.
//!
//! A thread of its own makes the clips, talks to the system, and passes on what is to be heard.
//! The game never waits for it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{
    BufferSize, Device, DeviceId, Error, ErrorKind, FromSample, Host, I24, SampleFormat,
    SizedSample, Stream, StreamConfig,
};

use super::clips::{self, Clip, RATE};
use super::clock::Clock;
use super::mixer::Mixer;
use super::score::Cue;

/// What could not be played for this long does not belong to the picture any more.
const LATE: Duration = Duration::from_millis(250);
/// The sound card may sleep when nothing has been heard for this long.
const IDLE: Duration = Duration::from_secs(30);
/// This long after `hush`, the last of it has come out of the loudspeakers.
const FADED: Duration = Duration::from_millis(200);
/// Where there is no way to play, it is tried again after this long.
const PATIENCE: Duration = Duration::from_secs(5);

/// Something to do for the thread that plays.
#[derive(Debug)]
pub enum Order {
    /// Play these, which were wanted at that time.
    Play(Vec<Cue>, Instant),
    Hush,
    Sleep,
}

/// Something to do where the sound is mixed.
enum Step {
    /// Start this clip, which was wanted at that time.
    Add(Cue, Instant),
    Hush,
}

pub struct Player {
    /// To the thread, once there is one. It ends together with this.
    orders: Option<Sender<Order>>,
}

impl Player {
    /// Makes the clips at once if `awake`, and otherwise not before they are needed.
    pub fn new(awake: bool) -> Self {
        let mut player = Self { orders: None };
        if awake {
            player.wake();
        }
        player
    }

    /// Lets the test see what would be played.
    #[cfg(test)]
    pub fn told(orders: Sender<Order>) -> Self {
        Self {
            orders: Some(orders),
        }
    }

    /// Gets ready to play.
    pub fn wake(&mut self) {
        if self.orders.is_some() {
            return;
        }
        let (sender, orders) = mpsc::channel();
        let thread = thread::Builder::new().name("sound".to_owned());
        match thread.spawn(move || run(&orders)) {
            Ok(_) => self.orders = Some(sender),
            Err(error) => log::warn!("there is no sound: {error}"),
        }
    }

    pub fn play(&mut self, cues: Vec<Cue>) {
        if let Some(orders) = &self.orders {
            orders.send(Order::Play(cues, Instant::now())).ok();
        }
    }

    /// Lets everything fade away at once.
    pub fn hush(&mut self) {
        if let Some(orders) = &self.orders {
            orders.send(Order::Hush).ok();
        }
    }

    /// Lets everything fade away, and the sound card sleep right after that.
    pub fn sleep(&mut self) {
        if let Some(orders) = &self.orders {
            orders.send(Order::Sleep).ok();
        }
    }
}

fn run(orders: &Receiver<Order>) {
    let clips = clips::all().map(|(kind, variant)| clips::make(kind, variant));
    let mut stage = Stage::new(clips.collect());
    loop {
        match orders.recv_timeout(stage.rest()) {
            Ok(Order::Play(cues, wanted)) => stage.play(&cues, wanted),
            Ok(Order::Hush) => stage.hush(),
            Ok(Order::Sleep) => stage.sleep(),
            Err(RecvTimeoutError::Timeout) => stage.speaker = None,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

struct Stage {
    clips: Arc<[Clip]>,
    /// The part of the system that plays sound. Only asked for when there is something to play.
    host: Option<Host>,
    /// Only while something is heard, and for a while after that.
    speaker: Option<Speaker>,
    /// When the last sound will have ended.
    quiet: Instant,
    /// Not before this is it worth another try.
    again: Instant,
    /// The log has been told that nothing can be heard.
    told: bool,
}

/// An open way to the loudspeakers.
struct Speaker {
    /// It plays for as long as this is there.
    _stream: Stream,
    since: Instant,
    steps: SyncSender<Step>,
    device: DeviceId,
    /// The system has taken it away.
    lost: Arc<AtomicBool>,
}

impl Stage {
    fn new(clips: Arc<[Clip]>) -> Self {
        let now = Instant::now();
        Self {
            clips,
            host: None,
            speaker: None,
            quiet: now,
            again: now,
            told: false,
        }
    }

    /// How long to wait for an order until the sound card may sleep.
    fn rest(&self) -> Duration {
        match self.speaker {
            Some(_) => (self.quiet + IDLE).saturating_duration_since(Instant::now()),
            // It sleeps already.
            None => Duration::from_secs(3600),
        }
    }

    fn play(&mut self, cues: &[Cue], wanted: Instant) {
        self.reach();
        let Some(speaker) = &self.speaker else { return };
        if wanted.elapsed() > LATE {
            return;
        }
        // What had to wait for the loudspeakers is late, but whole.
        let wanted = wanted.max(speaker.since);
        for &cue in cues {
            // If it is full, enough can be heard already.
            speaker.steps.try_send(Step::Add(cue, wanted)).ok();
            let long = self.clips[cue.clip].len() as f32 / RATE / cue.rate;
            let end = Instant::now() + Duration::from_secs_f32(cue.delay + long);
            self.quiet = self.quiet.max(end);
        }
    }

    fn hush(&mut self) {
        if let Some(speaker) = &self.speaker {
            speaker.steps.try_send(Step::Hush).ok();
        }
        self.quiet = Instant::now();
    }

    fn sleep(&mut self) {
        if self.speaker.is_some() {
            self.hush();
            thread::sleep(FADED);
            self.speaker = None;
        }
    }

    /// Makes sure that there is a way to play, if there can be one.
    fn reach(&mut self) {
        let now = Instant::now();
        if let Some(speaker) = &self.speaker {
            if speaker.lost.load(Ordering::Relaxed) {
                // What it was opened with may be gone as well.
                self.host = None;
            } else if now < self.quiet || self.is_default(&speaker.device) {
                return;
            }
            // Or somebody has plugged in headphones. Asking for that takes a moment, so it is only
            // done when nothing is playing.
            self.speaker = None;
        }
        if now < self.again {
            return;
        }
        match self.open() {
            Ok(speaker) => {
                self.speaker = Some(speaker);
                self.told = false;
            }
            Err(error) => {
                // Whatever plays sound here may be started anew by then.
                self.host = None;
                self.again = Instant::now() + PATIENCE;
                if !std::mem::replace(&mut self.told, true) {
                    log::warn!("there is no sound: {error}");
                }
            }
        }
    }

    /// Whether this is where the system plays everything else.
    fn is_default(&self, device: &DeviceId) -> bool {
        let default = self.host.as_ref().and_then(Host::default_output_device);
        default.is_some_and(|default| default.id().is_ok_and(|id| id == *device))
    }

    fn open(&mut self) -> Result<Speaker, Error> {
        let host = self.host.get_or_insert_with(cpal::default_host);
        let device = host
            .default_output_device()
            .ok_or(ErrorKind::DeviceNotAvailable)?;
        let config = device.default_output_config()?;
        let open = match config.sample_format() {
            SampleFormat::F32 => speaker::<f32>,
            SampleFormat::I32 => speaker::<i32>,
            SampleFormat::I24 => speaker::<I24>,
            SampleFormat::I16 => speaker::<i16>,
            SampleFormat::U8 => speaker::<u8>,
            _ => return Err(ErrorKind::UnsupportedConfig.into()),
        };
        let mut config = config.config();
        // By itself, this one would be two seconds late. With less than this, the sound breaks off
        // when the computer is busy.
        if host.id().name() == "PulseAudio" {
            config.buffer_size = BufferSize::Fixed(config.sample_rate / 75);
        }
        let mixer = Mixer::new(self.clips.clone(), config.sample_rate as f32);
        open(&device, config, mixer)
    }
}

/// Opens the way to a device whose samples are of type `T`.
fn speaker<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut mixer: Mixer,
) -> Result<Speaker, Error> {
    let (sender, steps) = mpsc::sync_channel(512);
    let lost = Arc::new(AtomicBool::new(false));
    let gone = lost.clone();
    let channels = usize::from(config.channels);
    let rate = f64::from(config.sample_rate);
    let since = Instant::now();
    let mut clock = Clock::default();
    let mut played = 0.0;
    let stream = device.build_output_stream(
        config,
        move |samples: &mut [T], _| {
            clock.compare(since.elapsed().as_secs_f64(), played);
            let long = (samples.len() / channels) as f64 / rate;
            for step in steps.try_iter() {
                match step {
                    Step::Add(mut cue, wanted) => {
                        // All of them wait for as long as the last ones have to.
                        let wanted = wanted.saturating_duration_since(since).as_secs_f64();
                        let wait = clock.sound(wanted) + long - played;
                        cue.delay += wait.max(0.0) as f32;
                        mixer.add(cue);
                    }
                    Step::Hush => mixer.hush(),
                }
            }
            for frame in samples.chunks_mut(channels) {
                spread(mixer.next(), frame);
            }
            played += long;
        },
        move |error: Error| match error.kind() {
            // These mend themselves.
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
            _ => {
                if !gone.swap(true, Ordering::Relaxed) {
                    log::info!("the way to the loudspeakers is gone: {error}");
                }
            }
        },
        Some(Duration::from_secs(2)),
    )?;
    stream.play()?;
    Ok(Speaker {
        _stream: stream,
        since: Instant::now(),
        steps: sender,
        device: device.id()?,
        lost,
    })
}

/// Gives the sound for two ears to as many loudspeakers as there are.
fn spread<T: SizedSample + FromSample<f32>>(sides: [f32; 2], frame: &mut [T]) {
    match frame {
        [single] => *single = T::from_sample(0.5 * (sides[0] + sides[1])),
        [left, right, others @ ..] => {
            *left = T::from_sample(sides[0]);
            *right = T::from_sample(sides[1]);
            others.fill(T::EQUILIBRIUM);
        }
        [] => {}
    }
}
