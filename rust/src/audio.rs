//! Procedural sound, no audio files. The engine is built like a real one:
//! its cylinders fire in their order (an uneven V8, a smooth six...), each
//! firing a pulse that rings in the exhaust's pipes and is softened by the
//! silencer; then the intake's roar, a turbo's whistle, a diesel's knock,
//! crackles off the throttle and the whine of straight-cut gears, each engine
//! with its own (`ENGINE_SOUNDS`). Also: tyre screech (band-passed noise),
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

/// How an engine sounds: when its cylinders fire, what its exhaust and
/// intake ring at, and what else it makes.
pub struct EngineSound {
    /// what it is, for the workshop
    pub label: &'static str,
    /// the firings over two turns of the crank: (angle in degrees, strength)
    pub firing: &'static [(f32, f32)],
    /// revs at idle and at the limiter (rpm)
    pub idle: f32,
    pub redline: f32,
    /// the exhaust pipe: a pulse's echo comes back after this long (ms), this
    /// much of it (negative: an open end turns it over)
    pub tube: (f32, f32),
    /// exhaust resonances: (Hz, level, sharpness)
    pub pipes: [(f32, f32, f32); 2],
    /// the silencer, a low-pass: its cutoff off and on the throttle (Hz)
    pub muffler: (f32, f32),
    /// noise in each pulse: a raspy note
    pub rasp: f32,
    /// how long a pulse rings, as a share of the gap to the next one
    pub ring: f32,
    /// intake roar: (Hz, level at full throttle)
    pub intake: (f32, f32),
    /// an uneven idle: the pulses vary this much at low revs
    pub lope: f32,
    /// a second cam profile from this share of the revs (0: none): more rasp and roar
    pub cam: f32,
    /// a diesel's knock at each firing
    pub clatter: f32,
    /// a turbo's whistle
    pub turbo: f32,
    /// pops off the throttle at high revs (anti-lag when strong)
    pub crackle: f32,
    /// straight-cut gears whining
    pub whine: f32,
    /// a supercharger's whine, driven by the crank
    pub blower: f32,
    pub gain: f32,
}

const INLINE4: &[(f32, f32)] = &[(0.0, 1.0), (180.0, 0.94), (360.0, 0.98), (540.0, 0.92)];
/// twin carburettors: a little more uneven
const INLINE4_CARBS: &[(f32, f32)] = &[(0.0, 1.0), (180.0, 0.88), (360.0, 0.97), (540.0, 0.85)];
const INLINE6: &[(f32, f32)] = &[(0.0, 1.0), (120.0, 0.97), (240.0, 1.0), (360.0, 0.96), (480.0, 1.0), (600.0, 0.97)];
/// a V6: its banks take turns, one heard louder than the other
const V6: &[(f32, f32)] = &[(0.0, 1.0), (120.0, 0.8), (240.0, 1.0), (360.0, 0.8), (480.0, 1.0), (600.0, 0.8)];
/// a cross-plane V8 (firing order 1-8-4-3-6-5-7-2): heard from one side,
/// its bank fires unevenly, the burble at half the firing rate
const V8_CROSS: &[(f32, f32)] = &[(0.0, 1.0), (90.0, 0.55), (180.0, 0.55), (270.0, 1.0), (360.0, 0.55), (450.0, 1.0), (540.0, 1.0), (630.0, 0.55)];
/// a V12: a firing every 60 degrees, a smooth wail
const V12: &[(f32, f32)] = &[(0.0, 1.0), (60.0, 0.95), (120.0, 1.0), (180.0, 0.95), (240.0, 1.0), (300.0, 0.95), (360.0, 1.0), (420.0, 0.95), (480.0, 1.0), (540.0, 0.95), (600.0, 1.0), (660.0, 0.95)];
/// two rotors, each firing once a turn of the shaft, with long exhaust pulses
const ROTARY: &[(f32, f32)] = &[(0.0, 1.0), (180.0, 0.9), (360.0, 1.0), (540.0, 0.9)];
/// an inline five: a firing every 144 degrees, two and a half a turn, each
/// cylinder a little different: its warble
const INLINE5: &[(f32, f32)] = &[(0.0, 1.0), (144.0, 0.86), (288.0, 0.97), (432.0, 0.82), (576.0, 0.93)];
/// a flat four with unequal headers: the pulses reach the pipe unevenly, a rumble
const BOXER4: &[(f32, f32)] = &[(0.0, 1.0), (196.0, 0.6), (360.0, 0.95), (556.0, 0.58)];
/// an inline three: a firing every 240 degrees, one and a half a turn: its off-beat thrum
const INLINE3: &[(f32, f32)] = &[(0.0, 1.0), (240.0, 0.88), (480.0, 0.95)];
/// a V10: a firing every 72 degrees, the banks taking turns, a howl
const V10: &[(f32, f32)] = &[(0.0, 1.0), (72.0, 0.9), (144.0, 1.0), (216.0, 0.9), (288.0, 1.0), (360.0, 0.9), (432.0, 1.0), (504.0, 0.9), (576.0, 1.0), (648.0, 0.9)];
/// a flat-plane V8: each bank fires evenly, a shriek
const V8_FLAT: &[(f32, f32)] = &[(0.0, 1.0), (90.0, 0.9), (180.0, 1.0), (270.0, 0.9), (360.0, 1.0), (450.0, 0.9), (540.0, 1.0), (630.0, 0.9)];

/// The engines: one for each car (`CarModel::voice`), then the swaps
/// (`cars::ENGINES` 1, 2, 3 are the last three).
pub const ENGINE_SOUNDS: [EngineSound; 16] = [
    EngineSound { label: "4 cylindres 2.0 atmosphérique, 8 500 tr/min", firing: INLINE4, idle: 900.0, redline: 8500.0, tube: (7.0, -0.45), pipes: [(330.0, 0.9, 3.0), (1200.0, 0.45, 4.0)], muffler: (1600.0, 5200.0), rasp: 0.22, ring: 0.35, intake: (950.0, 0.25), lope: 0.05, cam: 0.62, clatter: 0.0, turbo: 0.0, crackle: 0.15, whine: 0.0, blower: 0.0, gain: 1.0 },
    EngineSound { label: "V8 6.4 atmosphérique, vilebrequin en croix", firing: V8_CROSS, idle: 650.0, redline: 6600.0, tube: (11.0, -0.55), pipes: [(95.0, 1.0, 2.0), (260.0, 0.75, 2.6)], muffler: (900.0, 2600.0), rasp: 0.16, ring: 0.55, intake: (380.0, 0.15), lope: 0.4, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.35, whine: 0.0, blower: 0.0, gain: 1.0 },
    EngineSound { label: "6 cylindres en ligne turbo-diesel", firing: INLINE6, idle: 750.0, redline: 4600.0, tube: (9.0, -0.4), pipes: [(130.0, 0.8, 2.0), (480.0, 0.4, 3.0)], muffler: (550.0, 1500.0), rasp: 0.12, ring: 0.45, intake: (300.0, 0.1), lope: 0.08, cam: 0.0, clatter: 0.55, turbo: 0.6, crackle: 0.0, whine: 0.0, blower: 0.0, gain: 1.0 },
    EngineSound { label: "4 cylindres 2.0 turbo, anti-lag", firing: INLINE4, idle: 1000.0, redline: 7800.0, tube: (6.0, -0.5), pipes: [(240.0, 0.9, 2.5), (850.0, 0.5, 3.5)], muffler: (1300.0, 4500.0), rasp: 0.3, ring: 0.32, intake: (700.0, 0.12), lope: 0.1, cam: 0.0, clatter: 0.0, turbo: 1.0, crackle: 1.0, whine: 0.5, blower: 0.0, gain: 1.0 },
    EngineSound { label: "V6 2.5 turbo en position centrale", firing: V6, idle: 950.0, redline: 8200.0, tube: (4.5, -0.5), pipes: [(280.0, 0.85, 3.0), (1500.0, 0.5, 5.0)], muffler: (1900.0, 6200.0), rasp: 0.4, ring: 0.3, intake: (1100.0, 0.22), lope: 0.08, cam: 0.0, clatter: 0.0, turbo: 0.4, crackle: 0.5, whine: 0.35, blower: 0.0, gain: 1.0 },
    EngineSound { label: "4 cylindres 1.6 à double carburateur", firing: INLINE4_CARBS, idle: 850.0, redline: 7400.0, tube: (8.0, -0.45), pipes: [(190.0, 0.85, 2.2), (640.0, 0.45, 3.0)], muffler: (1000.0, 3200.0), rasp: 0.24, ring: 0.4, intake: (720.0, 0.55), lope: 0.18, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.3, whine: 0.0, blower: 0.0, gain: 0.93 },
    EngineSound { label: "V12 6.0 atmosphérique", firing: V12, idle: 800.0, redline: 8200.0, tube: (6.5, -0.45), pipes: [(520.0, 0.9, 2.4), (1500.0, 0.5, 4.0)], muffler: (1200.0, 6000.0), rasp: 0.18, ring: 0.2, intake: (1000.0, 0.3), lope: 0.03, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.35, whine: 0.0, blower: 0.0, gain: 1.0 },
    EngineSound { label: "Moteur rotatif à deux rotors", firing: ROTARY, idle: 950.0, redline: 9000.0, tube: (5.5, -0.5), pipes: [(270.0, 0.85, 2.2), (950.0, 0.55, 3.0)], muffler: (1500.0, 5500.0), rasp: 0.55, ring: 0.5, intake: (800.0, 0.3), lope: 0.45, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.7, whine: 0.0, blower: 0.0, gain: 0.95 },
    EngineSound { label: "V8 7.0 à compresseur", firing: V8_CROSS, idle: 750.0, redline: 6800.0, tube: (9.5, -0.5), pipes: [(110.0, 1.0, 2.0), (300.0, 0.7, 2.6)], muffler: (1100.0, 3200.0), rasp: 0.3, ring: 0.5, intake: (500.0, 0.2), lope: 0.25, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.45, whine: 0.0, blower: 1.0, gain: 1.0 },
    EngineSound { label: "5 cylindres 2.3 turbo", firing: INLINE5, idle: 850.0, redline: 6900.0, tube: (8.0, -0.45), pipes: [(210.0, 0.9, 2.3), (780.0, 0.5, 3.2)], muffler: (1300.0, 4200.0), rasp: 0.2, ring: 0.4, intake: (650.0, 0.18), lope: 0.06, cam: 0.0, clatter: 0.0, turbo: 0.8, crackle: 0.3, whine: 0.0, blower: 0.0, gain: 0.95 },
    EngineSound { label: "4 cylindres à plat 2.0 (boxer)", firing: BOXER4, idle: 850.0, redline: 7400.0, tube: (9.5, -0.5), pipes: [(140.0, 1.0, 2.0), (480.0, 0.6, 2.6)], muffler: (1000.0, 3300.0), rasp: 0.16, ring: 0.55, intake: (600.0, 0.25), lope: 0.2, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.3, whine: 0.0, blower: 0.0, gain: 0.95 },
    EngineSound { label: "3 cylindres 1.0 turbo", firing: INLINE3, idle: 900.0, redline: 6800.0, tube: (6.5, -0.4), pipes: [(250.0, 0.9, 2.6), (920.0, 0.5, 3.4)], muffler: (1400.0, 4800.0), rasp: 0.2, ring: 0.45, intake: (750.0, 0.2), lope: 0.1, cam: 0.0, clatter: 0.0, turbo: 0.7, crackle: 0.35, whine: 0.0, blower: 0.0, gain: 1.0 },
    EngineSound { label: "V10 5.2 atmosphérique", firing: V10, idle: 1000.0, redline: 8700.0, tube: (5.0, -0.5), pipes: [(600.0, 0.9, 2.8), (1800.0, 0.55, 4.5)], muffler: (1500.0, 7200.0), rasp: 0.26, ring: 0.26, intake: (950.0, 0.3), lope: 0.06, cam: 0.68, clatter: 0.0, turbo: 0.0, crackle: 0.55, whine: 0.0, blower: 0.0, gain: 0.95 },
    EngineSound { label: "4 cylindres à papillons, 9 800 tr/min", firing: INLINE4, idle: 1100.0, redline: 9800.0, tube: (5.5, -0.5), pipes: [(380.0, 0.9, 3.2), (1400.0, 0.55, 4.5)], muffler: (2200.0, 7000.0), rasp: 0.28, ring: 0.3, intake: (1300.0, 0.5), lope: 0.1, cam: 0.55, clatter: 0.0, turbo: 0.0, crackle: 0.25, whine: 0.0, blower: 0.0, gain: 1.0 },
    EngineSound { label: "6 cylindres en ligne biturbo", firing: INLINE6, idle: 800.0, redline: 7200.0, tube: (8.5, -0.45), pipes: [(200.0, 0.9, 2.5), (700.0, 0.5, 3.5)], muffler: (1200.0, 4000.0), rasp: 0.18, ring: 0.38, intake: (600.0, 0.15), lope: 0.05, cam: 0.0, clatter: 0.0, turbo: 1.2, crackle: 0.4, whine: 0.0, blower: 0.0, gain: 0.9 },
    EngineSound { label: "V8 de course à vilebrequin plat", firing: V8_FLAT, idle: 1200.0, redline: 9000.0, tube: (3.8, -0.55), pipes: [(420.0, 0.85, 3.0), (1700.0, 0.6, 4.5)], muffler: (2600.0, 8000.0), rasp: 0.36, ring: 0.28, intake: (1200.0, 0.3), lope: 0.15, cam: 0.0, clatter: 0.0, turbo: 0.0, crackle: 0.6, whine: 0.3, blower: 0.0, gain: 1.0 },
];

/// What an exhaust fitted in the workshop does to an engine's sound.
pub struct ExhaustTone {
    /// louder, after the silencer
    pub loud: f32,
    /// the silencer let open: its cutoff, times this
    pub open: f32,
    /// the pipes' notes, times this: short pipes ring higher, a big bore lower
    pub pitch: f32,
    /// more rasp in each pulse
    pub rasp: f32,
    /// more bangs off the throttle: the engine's own crackle, times this
    pub pops: f32,
    /// what comes out, coloured: the rumble below 350 Hz and the rasp above
    /// 2 kHz, times these
    pub bass: f32,
    pub treble: f32,
}

/// The exhausts of the workshop, in the order of `cars::EXHAUSTS`.
pub const EXHAUST_TONES: [ExhaustTone; crate::cars::EXHAUSTS.len()] = [
    // as the engine came
    ExhaustTone { loud: 1.0, open: 1.0, pitch: 1.0, rasp: 0.0, pops: 1.0, bass: 1.0, treble: 1.0 },
    // two freer silencers: a little louder and fuller
    ExhaustTone { loud: 1.12, open: 1.05, pitch: 0.94, rasp: 0.0, pops: 1.25, bass: 1.5, treble: 0.92 },
    // four tips, barely silenced: loud, a little higher
    ExhaustTone { loud: 1.2, open: 1.4, pitch: 1.06, rasp: 0.06, pops: 1.5, bass: 1.1, treble: 1.3 },
    // a big bore: deeper and louder
    ExhaustTone { loud: 1.05, open: 1.0, pitch: 0.8, rasp: 0.0, pops: 1.6, bass: 1.9, treble: 0.8 },
    // short pipes out of the sill, next to no silencer: raw and raspy, it bangs
    ExhaustTone { loud: 1.3, open: 1.8, pitch: 1.15, rasp: 0.14, pops: 2.0, bass: 0.9, treble: 1.7 },
];

/// A second-order filter (direct form I).
#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    /// A band-pass at `f` Hz (0 dB at the peak), sharpness `q`.
    fn band(rate: f32, f: f32, q: f32) -> Biquad {
        let w0 = std::f32::consts::TAU * f.min(rate * 0.45) / rate;
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad { b0: alpha / a0, b1: 0.0, b2: -alpha / a0, a1: -2.0 * w0.cos() / a0, a2: (1.0 - alpha) / a0, ..Default::default() }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        // no denormals in the silence
        let y = if y.abs() < 1e-20 { 0.0 } else { y };
        (self.x2, self.x1, self.y2, self.y1) = (self.x1, x, self.y1, y);
        y
    }
}

/// Room for the exhaust pipe's echo (samples).
const TUBE: usize = 2048;

/// What drives an engine at a moment.
#[derive(Clone, Copy)]
struct Drive {
    /// revs: 0.1 at idle, 1 at the red line
    rpm: f32,
    /// throttle 0..1, and running 0..1
    load: f32,
    on: f32,
    /// the driver holds it at the red line: the limiter cuts in and out
    held: bool,
    /// a turbo fitted in the parts shop: its whistle, on top of the engine's own
    turbo: f32,
    /// the pitch heard, against the pitch made (an engine going past)
    pitch: f32,
}

/// The running engine: where the crank is, what rings and what spins.
struct Motor {
    /// the engine (`ENGINE_SOUNDS`) and its exhaust (`EXHAUST_TONES`)
    voice: usize,
    exhaust: usize,
    rate: f32,
    /// its own noise, so two engines do not hiss as one
    noise: u32,
    /// where the limiter's cutting is
    limiter: f32,
    /// crank angle (degrees) and the next firing
    angle: f32,
    next: usize,
    /// the last firing's push, fading, and the pressure it builds (a quick rise)
    pulse: f32,
    push: f32,
    /// a crackle's bang, a diesel's knock
    bang: f32,
    knock: f32,
    /// the exhaust pipe's echoes: a delay line, where its length ends, its damping
    tube: [f32; TUBE],
    tube_at: usize,
    tube_len: usize,
    tube_low: f32,
    pipes: [Biquad; 2],
    intake: Biquad,
    clatter: Biquad,
    /// the silencer: two low-pass stages
    muffled: [f32; 2],
    /// the DC blocker and its pole
    dc: (f32, f32),
    dc_pole: f32,
    /// the exhaust's colour: what is below 350 Hz and below 2 kHz, and how fast each follows
    tone: (f32, f32),
    tone_k: (f32, f32),
    /// the turbo's boost and its whistle's phase, the gears' and the
    /// supercharger's phases, the idle's slow hunting
    boost: f32,
    whistle: f32,
    whine: f32,
    blower: f32,
    hunt: f32,
}

impl Motor {
    fn new(rate: f32, voice: usize, exhaust: usize, seed: u32) -> Motor {
        let e = &ENGINE_SOUNDS[voice.min(ENGINE_SOUNDS.len() - 1)];
        let pitch = EXHAUST_TONES[exhaust.min(EXHAUST_TONES.len() - 1)].pitch;
        Motor {
            voice,
            exhaust,
            rate,
            noise: seed | 1,
            limiter: 0.0,
            angle: 0.0,
            next: 0,
            pulse: 0.0,
            push: 0.0,
            bang: 0.0,
            knock: 0.0,
            tube: [0.0; TUBE],
            tube_at: 0,
            tube_len: ((e.tube.0 * 0.001 * rate) as usize).clamp(1, TUBE - 1),
            tube_low: 0.0,
            pipes: [Biquad::band(rate, e.pipes[0].0 * pitch, e.pipes[0].2), Biquad::band(rate, e.pipes[1].0 * pitch, e.pipes[1].2)],
            intake: Biquad::band(rate, e.intake.0, 1.4),
            clatter: Biquad::band(rate, 3300.0, 2.5),
            muffled: [0.0; 2],
            dc: (0.0, 0.0),
            // 35 Hz: below, speakers only shake and squash the rest
            dc_pole: (-std::f32::consts::TAU * 35.0 / rate).exp(),
            tone: (0.0, 0.0),
            tone_k: (1.0 - (-std::f32::consts::TAU * 350.0 / rate).exp(), 1.0 - (-std::f32::consts::TAU * 2000.0 / rate).exp()),
            boost: 0.0,
            whistle: 0.0,
            whine: 0.0,
            blower: 0.0,
            hunt: 0.0,
        }
    }

    fn white(&mut self) -> f32 {
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    /// One sample of the engine.
    fn run(&mut self, d: Drive) -> f32 {
        let dt = 1.0 / self.rate;
        let n = self.white();
        let e = &ENGINE_SOUNDS[self.voice.min(ENGINE_SOUNDS.len() - 1)];
        let ex = &EXHAUST_TONES[self.exhaust.min(EXHAUST_TONES.len() - 1)];
        let tau = std::f32::consts::TAU;
        // the game's revs go from 0.1 at idle to 1 at the red line
        let share = ((d.rpm - 0.1) / 0.9).clamp(0.0, 1.15);
        let load = d.load.clamp(0.0, 1.0);
        // a lumpy cam makes the idle hunt a little
        self.hunt = (self.hunt + dt * 1.3) % 1.0;
        let calm = (1.0 - share * 2.5).max(0.0);
        let rpm = (e.idle + (e.redline - e.idle) * share) * (1.0 + e.lope * 0.05 * calm * (self.hunt * tau).sin());
        // what is heard: a car coming sounds higher, going away lower
        let heard = rpm * d.pitch;
        // the second cam: more rasp and roar past its revs
        let cam = if e.cam > 0.0 { ((share - e.cam) / 0.04).clamp(0.0, 1.0) } else { 0.0 };
        // on the limiter the ignition cuts in and out
        self.limiter = (self.limiter + dt * 17.0) % 1.0;
        let cut = d.held && self.limiter > 0.55;
        // the crank turns; each cylinder fires as its angle comes
        self.angle += heard * 6.0 * dt;
        let events = e.firing;
        while self.angle >= events[self.next].0 {
            let strength = events[self.next].1;
            self.next += 1;
            if self.next == events.len() {
                self.next = 0;
                self.angle -= 720.0;
            }
            if cut || d.on < 0.01 {
                continue;
            }
            let (r1, r2) = (self.white(), self.white() * 0.5 + 0.5);
            // no two firings alike; an uneven idle, steadier up the revs
            let lope = 1.0 + (0.06 + e.lope * calm) * r1;
            self.pulse = self.pulse * 0.3 + strength * lope * (0.55 + 0.45 * load);
            // off the throttle at high revs, unburnt fuel goes bang in the pipes; more of it in a freer exhaust
            let crackle = (e.crackle * ex.pops).min(1.2);
            if load < 0.12 && share > 0.3 && r2 < crackle * 0.06 * share && self.bang < 0.15 {
                self.bang = (0.7 + 0.5 * r1.abs()) * (0.6 + 0.4 * crackle.min(1.0));
            }
            self.knock = e.clatter * (0.5 + 0.5 * (1.0 - load)) * (0.8 + 0.4 * r2);
        }
        // each push rings for a share of the gap to the next firing, after a quick rise
        let gap = 720.0 / events.len() as f32 / (heard * 6.0);
        self.pulse *= (-dt / (gap * e.ring).clamp(0.0006, 0.0035)).exp();
        self.push += (self.pulse - self.push) * (1.0 - (-dt / 0.00025).exp());
        let rasp = ((e.rasp + ex.rasp) * (1.0 + cam * 0.6) * (0.6 + 0.4 * load)).min(0.9);
        self.bang *= (-dt / 0.018).exp();
        let x = self.push * (1.0 - rasp + rasp * n * 1.7) + self.bang * (n * 1.4 + 0.6);
        // the pipe sends back an echo of each pulse, duller each time
        let back = self.tube[(self.tube_at + TUBE - self.tube_len) % TUBE];
        self.tube_low += (back - self.tube_low) * 0.45;
        let x = x + e.tube.1 * self.tube_low;
        self.tube[self.tube_at] = x;
        self.tube_at = (self.tube_at + 1) % TUBE;
        // the exhaust: its pipes ring, the silencer softens the rest
        let cutoff = (e.muffler.0 + (e.muffler.1 - e.muffler.0) * load) * ex.open + 3000.0 * self.bang;
        let k = 1.0 - (-tau * cutoff * dt).exp();
        self.muffled[0] += (x - self.muffled[0]) * k;
        self.muffled[1] += (self.muffled[0] - self.muffled[1]) * k;
        let ring = self.pipes[0].run(x) * e.pipes[0].1 + self.pipes[1].run(x) * e.pipes[1].1 * (1.0 + cam * 0.5);
        let raw = self.muffled[1] + ring * 2.0;
        // no DC: the pulses only push
        let out = raw - self.dc.0 + self.dc_pole * self.dc.1;
        self.dc = (raw, out);
        let mut sound = out;
        // the intake roars with the throttle open, in time with the pulses
        sound += self.intake.run(n) * e.intake.1 * (1.0 + cam) * load * (0.4 + 0.6 * self.push.min(1.0));
        // a diesel's knock
        self.knock *= (-dt / 0.004).exp();
        sound += self.clatter.run(n) * self.knock * 1.5;
        // the turbo spools up with revs and throttle and sings; a bigger one lags more
        let turbo = e.turbo + d.turbo;
        if turbo > 0.0 {
            let boost = (share * 1.3 - 0.2).clamp(0.0, 1.0) * load;
            let lag = 0.3 + 0.35 * turbo.min(1.5);
            self.boost += (boost - self.boost) * (1.0 - (-dt / if boost > self.boost { lag } else { 0.2 }).exp());
            self.whistle = (self.whistle + (1800.0 + 4200.0 * self.boost + 30.0 * n) * d.pitch * dt) % 1.0;
            sound += (self.whistle * tau).sin() * turbo.min(1.5) * self.boost * self.boost * 0.06;
        }
        // straight-cut gears
        if e.whine > 0.0 {
            self.whine = (self.whine + heard / 60.0 * 9.0 * dt) % 1.0;
            sound += (self.whine * tau).sin() * e.whine * 0.025 * (0.3 + 0.7 * load);
        }
        // a supercharger, driven by the crank: its whine rises with the revs and the throttle
        if e.blower > 0.0 {
            self.blower = (self.blower + heard / 60.0 * 22.0 * dt) % 1.0;
            let w = (self.blower * tau).sin() + 0.4 * (self.blower * 2.0 * tau).sin();
            sound += w * e.blower * 0.045 * (0.2 + 0.8 * load) * (0.3 + 0.7 * share.min(1.0));
        }
        // low revs louder than they are, so the idle is heard on small speakers
        let lift = 1.0 + (1.0 - share).max(0.0).powi(2);
        let y = (sound * lift * (1.8 + load * 1.4)).tanh();
        // the exhaust fitted colours it: more rumble below, more rasp above
        self.tone.0 += (y - self.tone.0) * self.tone_k.0;
        self.tone.1 += (y - self.tone.1) * self.tone_k.1;
        let y = y + (ex.bass - 1.0) * self.tone.0 + (ex.treble - 1.0) * (y - self.tone.1);
        y * (0.4 + 0.1 * load) * e.gain * ex.loud * d.on
    }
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
    turbo: AtomicF32,
    exhaust: AtomicF32,
    /// the other car heard: its engine and exhaust, revs, throttle, loudness and pitch
    other_voice: AtomicF32,
    other_exhaust: AtomicF32,
    other: [AtomicF32; 4],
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
            turbo: AtomicF32::new(0.0),
            exhaust: AtomicF32::new(0.0),
            other_voice: AtomicF32::new(0.0),
            other_exhaust: AtomicF32::new(0.0),
            other: [AtomicF32::new(0.1), AtomicF32::new(0.0), AtomicF32::new(0.0), AtomicF32::new(1.0)],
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

    /// The engine heard (`ENGINE_SOUNDS`), the whistle of a turbo fitted in
    /// the parts shop (0..1) on top of its own, and the exhaust fitted in the
    /// workshop (`EXHAUST_TONES`).
    pub fn set_voice(&self, voice: u8, turbo: f32, exhaust: usize) {
        self.shared.voice.set(voice as f32);
        self.shared.turbo.set(turbo);
        self.shared.exhaust.set(exhaust as f32);
    }

    /// The nearest other car: its engine and exhaust, revs and throttle as
    /// for `set_car`, how loud it is heard (0..1, 0 for none) and its pitch
    /// against what it makes (above 1 coming closer).
    pub fn set_other(&self, voice: u8, exhaust: usize, rpm: f32, load: f32, gain: f32, pitch: f32) {
        self.shared.other_voice.set(voice as f32);
        self.shared.other_exhaust.set(exhaust as f32);
        for (a, v) in self.shared.other.iter().zip([rpm, load, gain, pitch]) {
            a.set(v);
        }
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
    exhaust: u8,
    motor: Motor,
    /// the other car heard: its engine and exhaust, its revs, throttle,
    /// loudness and pitch (wanted and smoothed), and the air dulling it far away
    other: Motor,
    other_voice: u8,
    other_exhaust: u8,
    other_target: [f32; 4],
    other_now: [f32; 4],
    other_low: f32,
    /// a slow phase for the screech's wobble
    phase: f32,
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
    /// band-pass for the screech
    screech: Biquad,
    low: f32,
    /// a turbo fitted in the parts shop: its whistle, on top of the engine's own
    turbo: f32,
    voices: Vec<Voice>,
}

impl Synth {
    pub fn new(rate: f32) -> Synth {
        Synth {
            rate,
            voice: 0,
            exhaust: 0,
            motor: Motor::new(rate, 0, 0, 0x1234_5678),
            other: Motor::new(rate, 0, 0, 0x9e37_79b9),
            other_voice: 0,
            other_exhaust: 0,
            other_target: [0.1, 0.0, 0.0, 1.0],
            other_now: [0.1, 0.0, 0.0, 1.0],
            other_low: 0.0,
            phase: 0.0,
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
            screech: Biquad::band(rate, 1100.0, 5.0),
            low: 0.0,
            turbo: 0.0,
            voices: Vec::new(),
        }
    }

    fn read_params(&mut self, s: &Shared) {
        self.voice = s.voice.get() as u8;
        self.turbo = s.turbo.get();
        self.exhaust = s.exhaust.get() as u8;
        self.other_voice = s.other_voice.get() as u8;
        self.other_exhaust = s.other_exhaust.get() as u8;
        for (t, a) in self.other_target.iter_mut().zip(&s.other) {
            *t = a.get();
        }
        self.target_rpm = s.rpm.get();
        self.target_load = s.load.get();
        self.target_on = s.engine_on.get();
        self.target_skid = s.skid.get();
        self.master = s.master.get();
        self.engine_vol = s.engine_vol.get();
        self.effects_vol = s.effects_vol.get();
    }

    #[cfg(test)]
    pub fn set_voice(&mut self, voice: u8) {
        self.voice = voice;
    }

    #[cfg(test)]
    pub fn set_exhaust(&mut self, exhaust: u8) {
        self.exhaust = exhaust;
    }

    #[cfg(test)]
    pub fn set_other(&mut self, voice: u8, rpm: f32, load: f32, gain: f32, pitch: f32) {
        self.other_voice = voice;
        self.other_target = [rpm, load, gain, pitch];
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

        let n = self.white();
        if (self.motor.voice, self.motor.exhaust) != (self.voice as usize, self.exhaust as usize) {
            self.motor = Motor::new(self.rate, self.voice as usize, self.exhaust as usize, 0x1234_5678);
        }
        let held = self.target_rpm >= 0.985 && self.target_load > 0.5;
        let mut engine = self.motor.run(Drive { rpm: self.rpm, load: self.load, on: self.on, held, turbo: self.turbo, pitch: 1.0 });
        // the nearest other car, fading out before another engine takes its place
        let want = (self.other_voice as usize, self.other_exhaust as usize);
        let swap = (self.other.voice, self.other.exhaust) != want;
        for (i, (now, target)) in self.other_now.iter_mut().zip(self.other_target).enumerate() {
            let target = if i == 2 && swap { 0.0 } else { target };
            *now += (target - *now) * k;
        }
        if swap && self.other_now[2] < 0.01 {
            self.other = Motor::new(self.rate, want.0, want.1, 0x9e37_79b9);
        }
        let [rpm, load, gain, pitch] = self.other_now;
        if gain > 0.002 {
            let v = self.other.run(Drive { rpm, load, on: 1.0, held: rpm > 0.985 && load > 0.5, turbo: 0.0, pitch });
            // far away the air keeps only the low notes
            self.other_low += (v - self.other_low) * (1.0 - (-std::f32::consts::TAU * (1200.0 + 9000.0 * gain) * dt).exp());
            engine += self.other_low * gain;
        }
        self.phase = (self.phase + dt * 3.0) % 1000.0;

        // screech: band-passed noise with a slow wobble
        let screech = self.screech.run(n) * 1.6 * self.skid * (0.8 + 0.2 * (self.phase * 2.1).sin());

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

    /// `secs` seconds of engine `voice` held at revs `rpm` and throttle `load`
    /// (after a second to settle).
    fn hold(voice: u8, rpm: f32, load: f32, secs: f32) -> Vec<f32> {
        hold_with(voice, 0, rpm, load, secs)
    }

    /// The same through exhaust `exhaust` of the workshop.
    fn hold_with(voice: u8, exhaust: u8, rpm: f32, load: f32, secs: f32) -> Vec<f32> {
        let mut s = Synth::new(48_000.0);
        s.set_voice(voice);
        s.set_exhaust(exhaust);
        s.set(true, rpm, load, 0.0);
        for _ in 0..48_000 {
            s.sample();
        }
        (0..(secs * 48_000.0) as usize).map(|_| s.sample()).collect()
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    /// Every engine stays in range, idles quietly and roars on the throttle.
    #[test]
    fn every_engine_is_bounded_and_louder_on_the_throttle() {
        for (i, e) in ENGINE_SOUNDS.iter().enumerate() {
            let idle = hold(i as u8, 0.1, 0.0, 0.5);
            let pull = hold(i as u8, 0.7, 1.0, 0.5);
            let coast = hold(i as u8, 0.7, 0.0, 0.5);
            for v in idle.iter().chain(&pull).chain(&coast) {
                assert!(v.is_finite() && v.abs() <= 1.0, "{}: {v}", e.label);
            }
            let (a, b, c) = (rms(&idle), rms(&pull), rms(&coast));
            println!("{:48} idle {a:.3}  pull {b:.3}  coast {c:.3}", e.label);
            assert!(a > 0.01, "{} silent at idle: {a}", e.label);
            assert!(b > a * 1.5 && b > c * 1.3, "{}: idle {a}, pull {b}, coast {c}", e.label);
            assert!(b < 0.45, "{} too loud: {b}", e.label);
        }
    }

    /// The period that repeats most in `v` (s), searched between `lo` and `hi`.
    fn period(v: &[f32], lo: f32, hi: f32) -> f32 {
        let (a, b) = ((lo * 48_000.0) as usize, (hi * 48_000.0) as usize);
        let best = (a..b)
            .map(|lag| (lag, v.iter().zip(&v[lag..]).map(|(x, y)| x * y).sum::<f32>() / (v.len() - lag) as f32))
            .fold((a, f32::MIN), |m, (lag, c)| if c > m.1 { (lag, c) } else { m });
        best.0 as f32 / 48_000.0
    }

    /// An engine's note is its firings: a four fires twice a turn, the
    /// cross-plane V8's beat comes once every two turns.
    #[test]
    fn the_note_follows_the_firings() {
        // the four at 4 000 rpm fires 133 times a second
        let e = &ENGINE_SOUNDS[0];
        let share = (4000.0 - e.idle) / (e.redline - e.idle);
        let four = hold(0, 0.1 + 0.9 * share, 1.0, 0.4);
        let t = period(&four, 1.0 / 200.0, 1.0 / 100.0);
        assert!((t * 133.3 - 1.0).abs() < 0.04, "four at 4000 rpm: {:.1} Hz", 1.0 / t);
        // the V8's uneven banks repeat every two turns: 25 Hz at 3 000 rpm
        let e = &ENGINE_SOUNDS[1];
        let share = (3000.0 - e.idle) / (e.redline - e.idle);
        let v8 = hold(1, 0.1 + 0.9 * share, 1.0, 0.5);
        let t = period(&v8, 1.0 / 60.0, 1.0 / 18.0);
        assert!((t * 25.0 - 1.0).abs() < 0.05, "V8 at 3000 rpm: {:.1} Hz", 1.0 / t);
    }

    /// On the limiter the ignition cuts: there are silent gaps.
    #[test]
    fn the_limiter_cuts_the_firings() {
        let v = hold(0, 1.0, 1.0, 1.0);
        let block = 240;
        let levels: Vec<f32> = v.chunks(block).map(rms).collect();
        let top = levels.iter().cloned().fold(0.0, f32::max);
        let quiet = levels.iter().filter(|l| **l < top * 0.25).count();
        assert!(quiet > levels.len() / 8, "no gaps on the limiter: {quiet} of {}", levels.len());
        // below it, no gaps
        let v = hold(0, 0.9, 1.0, 1.0);
        let levels: Vec<f32> = v.chunks(block).map(rms).collect();
        let top = levels.iter().cloned().fold(0.0, f32::max);
        assert_eq!(levels.iter().filter(|l| **l < top * 0.25).count(), 0);
    }

    /// How loud `v` is heard (dB, as LUFS): its mean square through the ear's
    /// K-weighting of ITU-R BS.1770 (at 48 kHz), which counts the bass less.
    fn loudness(v: &[f32]) -> f32 {
        let mut shelf = Biquad { b0: 1.535_124_9, b1: -2.691_696_2, b2: 1.198_392_8, a1: -1.690_659_3, a2: 0.732_480_8, ..Default::default() };
        let mut high = Biquad { b0: 1.0, b1: -2.0, b2: 1.0, a1: -1.990_047_5, a2: 0.990_072_25, ..Default::default() };
        let ms = v.iter().map(|x| high.run(shelf.run(*x)).powi(2)).sum::<f32>() / v.len() as f32;
        -0.691 + 10.0 * ms.max(1e-12).log10()
    }

    /// The energy of `v` in octave bands from 31 Hz to 8 kHz: (band's centre in Hz, energy).
    fn octaves(v: &[f32]) -> Vec<(f32, f32)> {
        let mut out = Vec::new();
        let mut f = 31.25f32;
        while f < 8000.0 {
            let mut b = Biquad::band(48_000.0, f * 1.414, 1.4);
            out.push((f * 1.414, v.iter().map(|x| b.run(*x).powi(2)).sum::<f32>()));
            f *= 2.0;
        }
        out
    }

    /// The shape of a spectrum: its octave bands in log10, less their mean.
    fn bands(v: &[f32]) -> Vec<f32> {
        let out: Vec<f32> = octaves(v).iter().map(|(_, e)| e.max(1e-12).log10()).collect();
        let mean = out.iter().sum::<f32>() / out.len() as f32;
        out.iter().map(|x| x - mean).collect()
    }

    /// How bright a sound is: its mean frequency (Hz), from the energy of its
    /// slope against its own (a sine of f Hz gives f).
    fn brightness(v: &[f32]) -> f32 {
        let slope: f32 = v.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        let level: f32 = v.iter().map(|x| x * x).sum();
        let s = (slope / level.max(1e-12)).sqrt();
        2.0 * (s / 2.0).min(1.0).asin() * 48_000.0 / std::f32::consts::TAU
    }

    /// The engines are not one sound in different pitches: their spectra differ.
    #[test]
    fn engines_sound_different() {
        // energy in octave bands from 31 Hz to 8 kHz, at the same revs share and full throttle
        let spectra: Vec<Vec<f32>> = (0..ENGINE_SOUNDS.len()).map(|i| bands(&hold(i as u8, 0.6, 1.0, 0.3))).collect();
        let apart = |i: usize, j: usize| spectra[i].iter().zip(&spectra[j]).map(|(a, b)| (a - b).abs()).sum::<f32>() / spectra[i].len() as f32;
        for i in 0..spectra.len() {
            let (j, d) = (0..spectra.len()).filter(|j| *j != i).map(|j| (j, apart(i, j))).fold((0, f32::MAX), |m, (j, d)| if d < m.1 { (j, d) } else { m });
            println!("{:48} closest: {:48} {d:.3}", ENGINE_SOUNDS[i].label, ENGINE_SOUNDS[j].label);
        }
        for i in 0..spectra.len() {
            for j in 0..i {
                let d = apart(i, j);
                assert!(d > 0.08, "{} and {} sound alike: {d:.3}", ENGINE_SOUNDS[i].label, ENGINE_SOUNDS[j].label);
            }
        }
    }

    /// The exhausts of the workshop are heard, on every engine: each one
    /// louder than the stock silencer (to the ear), the double fuller, the
    /// quadruple brighter, the big bore deeper and the side pipes raw.
    #[test]
    fn the_exhaust_changes_the_sound() {
        // brighter (+1) or deeper (-1) than the stock silencer, by at least 4 %
        let sense = [0.0, -1.0, 1.0, -1.0, 1.0];
        let mut wrong = Vec::new();
        for (i, e) in ENGINE_SOUNDS.iter().enumerate() {
            let stock = hold(i as u8, 0.6, 1.0, 0.3);
            let (loud, bright) = (loudness(&stock), brightness(&stock));
            let mut line = format!("{:44} {loud:5.1} dB {bright:4.0} Hz", e.label);
            for k in 1..EXHAUST_TONES.len() {
                let v = hold_with(i as u8, k as u8, 0.6, 1.0, 0.3);
                assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{} with exhaust {k}", e.label);
                let (l, b) = (loudness(&v) - loud, brightness(&v) / bright - 1.0);
                line += &format!(" | {l:+.1} dB {:+3.0} %", b * 100.0);
                if l < 0.5 || rms(&v) > 0.45 {
                    wrong.push(format!("{} with exhaust {k}: {l:+.1} dB, rms {:.3}", e.label, rms(&v)));
                }
                if b * sense[k] < 0.04 {
                    wrong.push(format!("{} with exhaust {k}: {:+.0} % brighter", e.label, b * 100.0));
                }
            }
            println!("{line}");
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A car going past is heard: louder close by, higher coming closer, and
    /// gone when it is gone.
    #[test]
    fn the_other_car_is_heard_going_past() {
        let other = |gain: f32, pitch: f32| {
            let mut s = Synth::new(48_000.0);
            s.set(false, 0.1, 0.0, 0.0);
            s.set_other(3, 0.5, 1.0, gain, pitch);
            for _ in 0..48_000 {
                s.sample();
            }
            (0..24_000).map(|_| s.sample()).collect::<Vec<f32>>()
        };
        let (near, far, none) = (rms(&other(0.8, 1.0)), rms(&other(0.1, 1.0)), rms(&other(0.0, 1.0)));
        assert!(near > far * 3.0 && far > 0.002 && none < 1e-4, "near {near}, far {far}, none {none}");
        // the four's firings, 15 % higher coming closer
        let e = &ENGINE_SOUNDS[3];
        let hz = (e.idle + (e.redline - e.idle) * 0.4 / 0.9) / 30.0;
        let t = period(&other(0.8, 1.15), 0.6 / hz, 1.4 / hz);
        assert!((t * hz * 1.15 - 1.0).abs() < 0.05, "heard {:.1} Hz for {:.1}", 1.0 / t, hz * 1.15);
    }

    /// Writes each engine through a run (idle, blip, pull to the limiter,
    /// lift off) to TORQUE_WAVS/<n>.wav, to listen to them:
    /// `TORQUE_WAVS=dir cargo test --release write_engine_sounds -- --ignored`
    /// (`TORQUE_WAVS_EXHAUST=k` for exhaust `k` of the workshop).
    #[test]
    #[ignore]
    fn write_engine_sounds() {
        let Ok(dir) = std::env::var("TORQUE_WAVS") else { return };
        // through an exhaust of the workshop: TORQUE_WAVS_EXHAUST=1..4
        let exhaust = std::env::var("TORQUE_WAVS_EXHAUST").ok().and_then(|k| k.parse().ok()).unwrap_or(0);
        let rate = 48_000u32;
        for i in 0..ENGINE_SOUNDS.len() {
            let mut s = Synth::new(rate as f32);
            s.set_voice(i as u8);
            s.set_exhaust(exhaust);
            let mut out: Vec<i16> = Vec::new();
            let len = 9.0;
            for k in 0..(len * rate as f32) as usize {
                let t = k as f32 / rate as f32;
                let (rpm, load) = if t < 1.5 {
                    (0.1, 0.0)
                } else if t < 2.1 {
                    let u = (t - 1.5) / 0.6;
                    (0.1 + 0.5 * (u * std::f32::consts::PI).sin(), if u < 0.45 { 1.0 } else { 0.0 })
                } else if t < 3.0 {
                    (0.1, 0.0)
                } else if t < 6.0 {
                    (0.12 + 0.9 * ((t - 3.0) / 2.6).min(1.0).powf(1.2), 1.0)
                } else {
                    (1.0 - 0.9 * ((t - 6.0) / 2.2).min(1.0).sqrt(), 0.0)
                };
                s.set(true, rpm.min(1.0), load, 0.0);
                out.push((s.sample() * 32000.0) as i16);
            }
            let mut wav = Vec::new();
            let data = out.len() as u32 * 2;
            for chunk in [&b"RIFF"[..], &(36 + data).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &rate.to_le_bytes(), &(rate * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &data.to_le_bytes()] {
                wav.extend_from_slice(chunk);
            }
            for v in out {
                wav.extend_from_slice(&v.to_le_bytes());
            }
            std::fs::write(format!("{dir}/{i}.wav"), wav).unwrap();
        }
    }
}
