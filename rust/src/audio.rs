//! Procedural sound, no audio files: engine (harmonics + noise, pitch from
//! the revs, the limiter's stutter), tyre screech (band-passed noise),
//! countdown beeps, impacts (thump, crumpling metal, breaking glass), the
//! gearbox (clunk, turbo blow-off, grinding), exhaust bangs and menu clicks.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// One-shot sounds.
#[derive(Clone, Copy, Debug)]
pub enum Sfx {
    /// countdown light (low) or GO (high)
    Beep { high: bool },
    Hit(f32),
    Click,
    /// buying an upgrade, finishing a race
    Cash,
    /// a gear going in
    Clunk,
    /// a turbo letting its pressure go on an upshift
    BlowOff,
    /// a downshift refused: the gears grind
    Grind,
    /// a bang in the exhaust, with its strength 0..1
    Pop(f32),
    /// a medal won on a stage: a rising arpeggio, longer for a better medal (0..1)
    Chime(f32),
    /// a penalty: the car put back on the road
    Fail,
    /// a split time of a stage
    Tick,
}

/// f32 stored in an atomic, shared with the audio thread.
struct AtomicF32(AtomicU32);

impl AtomicF32 {
    fn new(v: f32) -> Self {
        AtomicF32(AtomicU32::new(v.to_bits()))
    }
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

struct Shared {
    voice: AtomicF32,
    rpm: AtomicF32,
    load: AtomicF32,
    engine_on: AtomicF32,
    skid: AtomicF32,
    master: AtomicF32,
    engine_vol: AtomicF32,
    effects_vol: AtomicF32,
}

pub struct Audio {
    shared: Arc<Shared>,
    tx: Option<Sender<Sfx>>,
    _stream: Option<cpal::Stream>,
}

impl Audio {
    /// Opens the default output; without a sound card the game stays silent.
    pub fn new() -> Audio {
        let shared = Arc::new(Shared {
            voice: AtomicF32::new(0.0),
            rpm: AtomicF32::new(0.0),
            load: AtomicF32::new(0.0),
            engine_on: AtomicF32::new(0.0),
            skid: AtomicF32::new(0.0),
            master: AtomicF32::new(0.8),
            engine_vol: AtomicF32::new(0.7),
            effects_vol: AtomicF32::new(0.8),
        });
        let (tx, rx) = channel();
        let stream = open_stream(shared.clone(), rx);
        Audio { shared, tx: stream.as_ref().map(|_| tx), _stream: stream }
    }

    pub fn set_volumes(&self, master: f32, engine: f32, effects: f32) {
        self.shared.master.set(master);
        self.shared.engine_vol.set(engine);
        self.shared.effects_vol.set(effects);
    }

    /// Engine state of the player's car: revs 0..1, throttle 0..1, tyre slide 0..1.
    pub fn set_car(&self, on: bool, rpm: f32, load: f32, skid: f32) {
        self.shared.engine_on.set(if on { 1.0 } else { 0.0 });
        self.shared.rpm.set(rpm);
        self.shared.load.set(load);
        self.shared.skid.set(skid);
    }

    /// The engine's voice: 0 plain, 1 high-revving, 2 turbo, 3 V8.
    pub fn set_voice(&self, voice: u8) {
        self.shared.voice.set(voice as f32);
    }

    pub fn play(&self, sfx: Sfx) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(sfx);
        }
    }
}

fn open_stream(shared: Arc<Shared>, rx: Receiver<Sfx>) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let config = supported.config();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build::<f32>(&device, config, shared, rx),
        cpal::SampleFormat::I16 => build::<i16>(&device, config, shared, rx),
        cpal::SampleFormat::U16 => build::<u16>(&device, config, shared, rx),
        cpal::SampleFormat::I32 => build::<i32>(&device, config, shared, rx),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

fn build<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: cpal::StreamConfig, shared: Arc<Shared>, rx: Receiver<Sfx>) -> Option<cpal::Stream> {
    let channels = config.channels as usize;
    let mut synth = Synth::new(config.sample_rate as f32);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                while let Ok(s) = rx.try_recv() {
                    synth.trigger(s);
                }
                synth.read_params(&shared);
                for frame in data.chunks_mut(channels) {
                    let v = synth.sample();
                    for out in frame.iter_mut() {
                        *out = T::from_sample(v);
                    }
                }
            },
            |e| eprintln!("audio: {e}"),
            None,
        )
        .ok()
}

/// A sound playing once.
struct Voice {
    kind: Sfx,
    t: f32,
    /// 0..1, varies each sound a little
    seed: f32,
}

/// The synthesizer; it has no state outside this struct.
pub struct Synth {
    rate: f32,
    voice: u8,
    phase: f32,
    /// the turbo's whistle
    whistle: f32,
    rpm: f32,
    load: f32,
    on: f32,
    skid: f32,
    target_rpm: f32,
    target_load: f32,
    target_on: f32,
    target_skid: f32,
    master: f32,
    engine_vol: f32,
    effects_vol: f32,
    noise: u32,
    // band-pass for the screech (biquad, direct form I)
    bp: [f32; 4],
    bp_coef: [f32; 5],
    low: f32,
    limiter: f32,
    voices: Vec<Voice>,
}

impl Synth {
    pub fn new(rate: f32) -> Synth {
        // RBJ band-pass, 1100 Hz, Q 5
        let w0 = std::f32::consts::TAU * 1100.0 / rate;
        let alpha = w0.sin() / (2.0 * 5.0);
        let a0 = 1.0 + alpha;
        let bp_coef = [alpha / a0, 0.0, -alpha / a0, -2.0 * w0.cos() / a0, (1.0 - alpha) / a0];
        Synth {
            rate,
            voice: 0,
            phase: 0.0,
            whistle: 0.0,
            rpm: 0.0,
            load: 0.0,
            on: 0.0,
            skid: 0.0,
            target_rpm: 0.0,
            target_load: 0.0,
            target_on: 0.0,
            target_skid: 0.0,
            master: 0.8,
            engine_vol: 0.7,
            effects_vol: 0.8,
            noise: 0x1234_5678,
            bp: [0.0; 4],
            bp_coef,
            low: 0.0,
            limiter: 0.0,
            voices: Vec::new(),
        }
    }

    fn read_params(&mut self, s: &Shared) {
        self.voice = s.voice.get() as u8;
        self.target_rpm = s.rpm.get();
        self.target_load = s.load.get();
        self.target_on = s.engine_on.get();
        self.target_skid = s.skid.get();
        self.master = s.master.get();
        self.engine_vol = s.engine_vol.get();
        self.effects_vol = s.effects_vol.get();
    }

    #[cfg(test)]
    pub fn set(&mut self, on: bool, rpm: f32, load: f32, skid: f32) {
        self.target_on = if on { 1.0 } else { 0.0 };
        self.target_rpm = rpm;
        self.target_load = load;
        self.target_skid = skid;
    }

    pub fn trigger(&mut self, s: Sfx) {
        if self.voices.len() < 16 {
            let seed = self.white() * 0.5 + 0.5;
            self.voices.push(Voice { kind: s, t: 0.0, seed });
        }
    }

    fn white(&mut self) -> f32 {
        // xorshift32
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    pub fn sample(&mut self) -> f32 {
        let dt = 1.0 / self.rate;
        // smooth the parameters so the sound never clicks
        let k = 1.0 - (-dt * 12.0f32).exp();
        self.rpm += (self.target_rpm - self.rpm) * k;
        self.load += (self.target_load - self.load) * k;
        self.on += (self.target_on - self.on) * k * 0.5;
        self.skid += (self.target_skid - self.skid) * k;

        // engine: firing frequency follows the revs, a few harmonics, some noise;
        // each voice has its own range and colour
        let (base, range) = match self.voice {
            1 => (34.0, 215.0),
            3 => (22.0, 128.0),
            _ => (28.0, 170.0),
        };
        let f0 = base + self.rpm * range;
        // the phase runs over two turns so that the V8's half-order rumble stays smooth
        self.phase = (self.phase + f0 * dt) % 2.0;
        let p = self.phase * std::f32::consts::TAU;
        let n = self.white();
        let tone = match self.voice {
            // high-revving: brighter, little rumble
            1 => p.sin() * 0.5 + (2.0 * p).sin() * 0.32 + (3.0 * p).sin() * 0.22 + (4.0 * p).sin() * 0.12 + (0.5 * p).sin() * 0.1,
            // V8: a deep, uneven burble
            3 => (p.sin() * 0.5 + (2.0 * p).sin() * 0.22 + (0.5 * p).sin() * 0.5) * (1.0 + 0.35 * (0.5 * p + 0.3 * (0.25 * p).sin()).sin()),
            _ => p.sin() * 0.55 + (2.0 * p).sin() * 0.3 + (3.0 * p).sin() * 0.18 + (0.5 * p).sin() * 0.25,
        };
        let burble = if self.voice == 3 { 1.0 + (1.0 - self.load) * 1.5 } else { 1.0 };
        let rough = n * (0.10 + 0.25 * self.load) * burble;
        let mut engine = ((tone + rough) * (1.2 + self.load * 1.3)).tanh() * (0.22 + 0.2 * self.load) * self.on;
        if self.voice == 2 {
            // the turbo spools up with the revs and the throttle
            self.whistle = (self.whistle + (2200.0 + 2600.0 * self.rpm) * dt) % 1.0;
            engine = engine * 0.9 + (self.whistle * std::f32::consts::TAU).sin() * 0.035 * self.load * self.rpm * self.on;
        }
        // on the limiter the ignition cuts in and out
        self.limiter = (self.limiter + dt * 17.0) % 1.0;
        if self.target_rpm >= 0.985 && self.target_load > 0.5 && self.limiter > 0.55 {
            engine *= 0.35;
        }

        // screech: band-passed noise with a slow wobble
        let c = self.bp_coef;
        let x = n;
        let y = c[0] * x + c[1] * self.bp[0] + c[2] * self.bp[1] - c[3] * self.bp[2] - c[4] * self.bp[3];
        self.bp = [x, self.bp[0], y, self.bp[2]];
        let screech = y * 1.6 * self.skid * (0.8 + 0.2 * (p * 0.07).sin());

        // one-shots
        let mut fx = 0.0;
        self.low += (n - self.low) * 0.08;
        let low = self.low;
        let tau = std::f32::consts::TAU;
        for v in &mut self.voices {
            v.t += dt;
            let t = v.t;
            let seed = v.seed;
            fx += match v.kind {
                Sfx::Beep { high } => {
                    let f = if high { 1320.0 } else { 660.0 };
                    let len = if high { 0.5 } else { 0.22 };
                    let env = if t < len { (1.0 - t / len).powf(0.3) } else { 0.0 };
                    (std::f32::consts::TAU * f * t).sin() * 0.3 * env
                }
                Sfx::Hit(s) => {
                    let mut out = low * 3.0 * s * (-t * 14.0).exp();
                    if s > 0.3 {
                        // crumpling metal: clashing partials, rough with noise
                        let k = 1.0 + seed * 0.2;
                        for (i, f) in [190.0f32, 287.0, 431.0, 612.0, 893.0].iter().enumerate() {
                            out += (tau * f * k * t).sin() * (n * 0.5 + 0.5) * (-t * (9.0 + i as f32 * 3.0)).exp() * 0.12 * s;
                        }
                    }
                    if s > 0.55 {
                        // glass: little pings falling one after the other
                        for i in 0..6 {
                            let t0 = i as f32 * 0.03 * (1.0 + seed);
                            if t > t0 {
                                let f = 2600.0 + ((i as f32 * 1373.0 + seed * 900.0) % 3400.0);
                                out += (tau * f * (t - t0)).sin() * (-(t - t0) * 38.0).exp() * 0.07 * s;
                            }
                        }
                    }
                    out
                }
                Sfx::Clunk => (tau * 95.0 * t).sin() * 0.3 * (-t * 55.0).exp() + n * 0.08 * (-t * 90.0).exp(),
                Sfx::BlowOff => {
                    let env = (t / 0.02).min(1.0) * (-t * 7.0).exp();
                    (n - low) * 0.3 * env * (0.7 + 0.3 * (tau * 23.0 * t).sin())
                }
                Sfx::Grind => {
                    let f = 900.0 + 400.0 * (tau * 31.0 * t).sin();
                    (n * 0.5 + (tau * f * t).sin() * 0.5) * 0.22 * (-t * 6.0).exp() * if t < 0.35 { 1.0 } else { 0.0 }
                }
                Sfx::Pop(s) => (low * 4.0 + (tau * (60.0 + seed * 30.0) * t).sin() * 0.6) * s * 0.5 * (-t * 32.0).exp(),
                Sfx::Click => (std::f32::consts::TAU * 1400.0 * t).sin() * 0.18 * (-t * 90.0).exp(),
                Sfx::Chime(level) => {
                    let notes = [784.0f32, 988.0, 1175.0, 1568.0];
                    let count = 2 + (level.clamp(0.0, 1.0) * 2.0).round() as usize;
                    let k = ((t / 0.09) as usize).min(count - 1);
                    let f = notes[k];
                    let env = (-(t - k as f32 * 0.09) * 9.0).exp() * if t < 0.55 { 1.0 } else { 0.0 };
                    ((tau * f * t).sin() + 0.35 * (tau * f * 2.0 * t).sin()) * 0.15 * env
                }
                Sfx::Fail => {
                    let f = 200.0 * (1.0 - t * 1.2).max(0.4);
                    (2.0 * (f * t).fract() - 1.0) * 0.12 * (1.0 - t / 0.5).max(0.0)
                }
                Sfx::Tick => (tau * 2100.0 * t).sin() * 0.1 * (-t * 60.0).exp(),
                Sfx::Cash => {
                    let f = if t < 0.08 { 1046.0 } else { 1568.0 };
                    (std::f32::consts::TAU * f * t).sin() * 0.2 * (-(t % 0.08) * 20.0).exp() * if t < 0.4 { 1.0 } else { 0.0 }
                }
            };
        }
        self.voices.retain(|v| v.t < 0.6);

        let mix = engine * self.engine_vol + (screech + fx) * self.effects_vol;
        (mix * self.master).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The synth makes sound when the engine runs, stays in range and goes quiet when off.
    #[test]
    fn synth_is_bounded_and_reacts() {
        let mut s = Synth::new(48_000.0);
        s.set(true, 0.8, 1.0, 0.7);
        s.trigger(Sfx::Hit(1.0));
        let mut peak = 0.0f32;
        let mut energy = 0.0;
        for _ in 0..48_000 {
            let v = s.sample();
            assert!(v.is_finite() && v.abs() <= 1.0);
            peak = peak.max(v.abs());
            energy += v * v;
        }
        assert!(peak > 0.1, "too quiet: {peak}");
        s.set(false, 0.0, 0.0, 0.0);
        for _ in 0..96_000 {
            s.sample();
        }
        let quiet: f32 = (0..4800).map(|_| s.sample().abs()).fold(0.0, f32::max);
        assert!(quiet < 0.02, "still loud when off: {quiet}");
        println!("synth peak {peak:.2}, rms {:.3}", (energy / 48_000.0f32).sqrt());
    }
}
