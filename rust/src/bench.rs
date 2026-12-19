//! TORQUE_BENCH=seconds: a race on every circuit and a rally stage on every
//! road with the AI driving the player's car, then the garage turntable with
//! every car; prints the frame times of each part (vsync off, to see how
//! fast a frame really is).

use crate::app::App;
use crate::maps::{all_maps, ALL_MAPS};
use crate::cars::CAR_COUNT;
use std::cell::RefCell;
use std::time::{Duration, Instant};

thread_local! {
    /// time spent in each named step of the frame, while the benchmark runs
    static STEPS: RefCell<Option<Vec<(&'static str, f32)>>> = const { RefCell::new(None) };
}

/// Measures one step of the frame until it is dropped (nothing outside the benchmark).
pub struct Step(Option<(&'static str, Instant)>);

pub fn step(label: &'static str) -> Step {
    let on = STEPS.with(|s| s.borrow().is_some());
    Step(on.then(|| (label, Instant::now())))
}

impl Drop for Step {
    fn drop(&mut self) {
        if let Some((label, start)) = self.0 {
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            STEPS.with(|s| {
                if let Some(list) = s.borrow_mut().as_mut() {
                    match list.iter_mut().find(|(l, _)| *l == label) {
                        Some(entry) => entry.1 += ms,
                        None => list.push((label, ms)),
                    }
                }
            });
        }
    }
}

/// The steps measured since the last call, in ms per frame, and a fresh start.
fn take_steps(frames: usize) -> String {
    STEPS.with(|s| {
        let mut slot = s.borrow_mut();
        let list = slot.replace(Vec::new()).unwrap_or_default();
        list.iter().map(|(l, ms)| format!("{l} {:.2}", ms / frames.max(1) as f32)).collect::<Vec<_>>().join(" · ")
    })
}

/// Seconds skipped after a race starts (the countdown and the first corner).
const WARM_UP: f32 = 4.0;

pub struct Bench {
    secs: f32,
    /// part being measured: circuits then roads 0..ALL_MAPS, then the garage
    part: usize,
    started: Instant,
    /// whole frames, and the time spent building them (before the GPU work)
    frames: Vec<f32>,
    builds: Vec<f32>,
    last: Instant,
    report: Vec<String>,
    /// size of the scenery of the circuit being measured
    scene: (usize, usize),
}

impl Bench {
    pub fn new(secs: f32) -> Bench {
        STEPS.with(|s| *s.borrow_mut() = Some(Vec::new()));
        Bench { secs: secs.max(2.0), part: usize::MAX, started: Instant::now(), frames: Vec::new(), builds: Vec::new(), last: Instant::now(), report: Vec::new(), scene: (0, 0) }
    }

    /// Called once a frame, after the frame is built; returns true when done.
    pub fn tick(&mut self, app: &mut App, build: Duration) -> bool {
        let now = Instant::now();
        let frame = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        if self.part == usize::MAX {
            self.next(app, 0);
            return false;
        }
        let age = now.duration_since(self.started).as_secs_f32();
        let warm = if self.part < ALL_MAPS { WARM_UP } else { 1.0 };
        if age > warm {
            self.frames.push(frame * 1000.0);
            self.builds.push(build.as_secs_f32() * 1000.0);
        } else {
            take_steps(1);
        }
        if age > warm + self.secs {
            let name = if self.part < ALL_MAPS { all_maps()[self.part].name } else { "Garage" };
            self.report.push(summary(name, &mut self.frames, &mut self.builds));
            self.report.push(format!("{:16} {}", "", take_steps(self.frames.len())));
            if self.part < ALL_MAPS {
                self.report.push(format!("{:16} décor : {} sommets, {} triangles", "", self.scene.0, self.scene.1));
            }
            if self.part >= ALL_MAPS {
                println!("Torque Circuit, banc d'essai ({} s par partie)", self.secs);
                for line in &self.report {
                    println!("{line}");
                }
                return true;
            }
            self.next(app, self.part + 1);
        } else if self.part >= ALL_MAPS {
            // every car in turn on the turntable
            let car = ((age / (warm + self.secs)) * CAR_COUNT as f32) as usize;
            app.bench_garage(car.min(CAR_COUNT - 1));
        }
        false
    }

    fn next(&mut self, app: &mut App, part: usize) {
        self.part = part;
        self.frames.clear();
        self.builds.clear();
        self.started = Instant::now();
        if part < ALL_MAPS {
            self.scene = app.bench_race(part);
        } else {
            app.bench_garage(0);
        }
    }
}

fn summary(name: &str, frames: &mut [f32], builds: &mut [f32]) -> String {
    if frames.is_empty() {
        return format!("{name:16} pas d'image");
    }
    let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    frames.sort_by(f32::total_cmp);
    builds.sort_by(f32::total_cmp);
    let pct = |v: &[f32], p: f32| v[((v.len() - 1) as f32 * p) as usize];
    let mean = avg(frames);
    format!(
        "{name:16} {:6.1} i/s   image {:5.2} ms (médiane {:5.2}, 99 % {:5.2})   préparation CPU {:5.2} ms (99 % {:5.2})",
        1000.0 / mean,
        mean,
        pct(frames, 0.5),
        pct(frames, 0.99),
        avg(builds),
        pct(builds, 0.99)
    )
}
