//! Car physics: a 2D "bicycle" model with two axles, a simplified Pacejka
//! tyre curve, weight transfer and a friction circle on each axle.
//!
//! Conventions:
//! - world plane is (x, z); `pos.x` = world x, `pos.y` = world z
//! - heading `h`: forward = (sin h, cos h)
//! - local frame: x = forward, y = "left" = (cos h, -sin h)
//! - positive yaw rate turns the nose toward local +y
//! - player steer input: +1 = right on screen, which means a negative wheel angle

use macroquad::math::{vec2, Vec2};

const G: f32 = 9.81;

/// Everything that makes one car behave differently from another.
/// Built from a car spec plus its upgrades (see cars.rs).
#[derive(Clone, Debug)]
pub struct CarParams {
    pub mass: f32,
    pub inertia: f32,
    /// CG -> front axle (m)
    pub cg_front: f32,
    /// CG -> rear axle (m)
    pub cg_rear: f32,
    pub cg_height: f32,
    pub mu_front: f32,
    pub mu_rear: f32,
    /// W
    pub power: f32,
    /// N, traction limit of the engine at low speed
    pub max_drive: f32,
    pub reverse_drive: f32,
    pub brake_force: f32,
    /// share of the braking done by the front axle
    pub brake_front: f32,
    /// 0..1, how much the weight transfer changes the axle grip
    /// (real tyres grip less per kilo when loaded, which softens the effect)
    pub transfer_grip: f32,
    pub drag: f32,
    pub rolling: f32,
    /// share of the drive sent to the front axle (0 = rear-wheel drive)
    pub drive_front: f32,
    pub max_steer: f32,
    /// progressive steering: max angle = max_steer / (1 + speed * falloff)
    pub steer_falloff: f32,
    pub steer_rate: f32,
    pub max_lock: f32,
    /// 0..1, front wheels align with the direction of travel (helps catch slides)
    pub counter_steer_assist: f32,
    /// 0..1, how well the tyres cope with loose ground (dirt, sand, grass)
    pub offroad: f32,
    /// N, engine braking on the driven wheels when the throttle is released
    pub engine_brake: f32,
    /// N per (m/s)², wings pressing the car down (three quarters on the rear)
    pub downforce: f32,
}

impl CarParams {
    #[cfg(test)]
    /// The car of Drift Yard, used by the tests to check this generalised model.
    pub fn drift_yard() -> CarParams {
        CarParams {
            mass: 1250.0,
            inertia: 1850.0,
            cg_front: 1.25,
            cg_rear: 1.30,
            cg_height: 0.45,
            mu_front: 1.08,
            mu_rear: 0.96,
            power: 150_000.0,
            max_drive: 8_500.0,
            reverse_drive: 3_500.0,
            brake_force: 11_000.0,
            brake_front: 0.62,
            transfer_grip: 1.0,
            drag: 0.5,
            rolling: 14.0,
            drive_front: 0.0,
            max_steer: 0.60,
            steer_falloff: 0.012,
            steer_rate: 3.5,
            max_lock: 0.85,
            counter_steer_assist: 0.75,
            offroad: 0.0,
            engine_brake: 0.0,
            downforce: 0.0,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Input {
    pub throttle: f32,
    pub brake: f32,
    /// +1 = right, -1 = left
    pub steer: f32,
    pub handbrake: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub grip: f32,
    pub rolling: f32,
    /// 0 = paved, 1 = loose (sand, gravel): off-road tyres lose less grip here
    pub loose: f32,
}

impl Surface {
    pub const ASPHALT: Surface = Surface { grip: 1.0, rolling: 1.0, loose: 0.0 };
    pub const GRASS: Surface = Surface { grip: 0.62, rolling: 16.0, loose: 1.0 };
}

/// Forward gears of the gearbox.
pub const GEARS: usize = 6;
/// Speed at the red line in each gear, as a share of the car's reference speed.
const GEAR_TOPS: [f32; GEARS] = [0.2, 0.33, 0.47, 0.61, 0.77, 1.0];
/// The drive is cut this long while a gear goes in (s).
const SHIFT_TIME: f32 = 0.12;
/// A downshift that would rev the engine past this is refused.
const OVER_REV: f32 = 1.12;
const IDLE: f32 = 0.1;

/// What happened in the gearbox this step (for the sounds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shift {
    Up,
    Down,
    /// a downshift the engine would not survive
    Refused,
}

/// A six-speed gearbox: the revs follow the wheels in the gear engaged, the
/// power falls off at low revs and stops at the limiter; automatic shifts by
/// itself, manual waits for the driver.
#[derive(Clone, Debug)]
pub struct Gearbox {
    /// 1..=GEARS
    pub gear: usize,
    pub manual: bool,
    /// engine speed, 0 (stopped) to 1 (red line)
    pub rpm: f32,
    /// speed at the red line in top gear (m/s)
    v_ref: f32,
    /// time left with the drive cut by a shift (s)
    cut: f32,
    /// set by a shift, read and cleared by the race
    pub shifted: Option<Shift>,
    /// time left of the crackle after lifting off at high revs (s)
    pub crackle: f32,
    last_throttle: f32,
}

impl Gearbox {
    /// `v_ref`: speed the power could reach against the drag alone (m/s).
    pub fn new(v_ref: f32, manual: bool) -> Gearbox {
        Gearbox { gear: 1, manual, rpm: IDLE, v_ref: v_ref.max(10.0), cut: 0.0, shifted: None, crackle: 0.0, last_throttle: 0.0 }
    }

    /// Engine speed at the red line in `gear` (m/s).
    fn top(&self, gear: usize) -> f32 {
        GEAR_TOPS[gear.clamp(1, GEARS) - 1] * self.v_ref
    }

    /// Revs the wheels would give at `speed` in `gear`.
    fn revs(&self, gear: usize, speed: f32) -> f32 {
        speed.abs() / self.top(gear)
    }

    /// Up (+1) or down (-1) one gear; a downshift past the red line is refused.
    pub fn shift(&mut self, dir: i32, speed: f32) {
        if dir > 0 && self.gear < GEARS {
            self.gear += 1;
            self.cut = SHIFT_TIME;
            self.shifted = Some(Shift::Up);
        } else if dir < 0 && self.gear > 1 {
            if self.revs(self.gear - 1, speed) > OVER_REV {
                self.shifted = Some(Shift::Refused);
            } else {
                self.gear -= 1;
                self.cut = SHIFT_TIME * 0.7;
                self.shifted = Some(Shift::Down);
            }
        }
    }

    /// Share of the engine's power at these revs: weak low down, none on the limiter.
    fn power_share(&self) -> f32 {
        if self.cut > 0.0 {
            return 0.0;
        }
        let t = ((self.rpm - 0.1) / 0.35).clamp(0.0, 1.0);
        0.55 + 0.45 * t * t * (3.0 - 2.0 * t)
    }

    /// Lowest speed the power is spread over in this gear: below it the clutch slips.
    fn launch_speed(&self) -> f32 {
        self.top(self.gear) * 0.3
    }

    /// Updates the revs and, in automatic, the gear; returns the drive force
    /// available at full throttle (N).
    fn update(&mut self, p: &CarParams, vx: f32, throttle: f32, braking: bool, wheelspin: f32, dt: f32) -> f32 {
        self.cut = (self.cut - dt).max(0.0);
        if !self.manual && self.cut <= 0.0 {
            let now = self.revs(self.gear, vx);
            if now > 0.95 && self.gear < GEARS && vx > 0.0 {
                self.shift(1, vx);
            } else if self.gear > 1 {
                let lower = self.revs(self.gear - 1, vx);
                if lower < 0.8 && (now < 0.42 || (braking && lower < 0.72)) {
                    self.shift(-1, vx);
                }
            }
        }
        // the revs follow the wheels; the clutch slips when pulling away in first
        let wheels = self.revs(self.gear, vx);
        let slip = if self.gear == 1 && throttle > 0.05 { 0.3 + 0.45 * throttle } else { 0.0 };
        let free = if self.cut > 0.0 { self.rpm } else { 0.0 };
        let target = (wheels + wheelspin.min(1.0) * 0.25).max(slip).max(IDLE + throttle * 0.12).max(free * 0.97).min(OVER_REV);
        self.rpm += (target - self.rpm) * (dt * 18.0).min(1.0);
        // lifting off at high revs: the exhaust crackles for a moment
        if self.last_throttle > 0.6 && throttle < 0.1 && self.rpm > 0.62 {
            self.crackle = 0.6;
        }
        self.crackle = (self.crackle - dt).max(0.0);
        self.last_throttle = throttle;
        if wheels >= 1.0 && !braking {
            // on the limiter
            return 0.0;
        }
        p.max_drive.min(p.power * self.power_share() / vx.max(self.launch_speed()).max(1.0))
    }

    /// The engine brakes harder in a low gear at high revs.
    fn engine_brake_share(&self) -> f32 {
        0.6 + 0.8 * self.rpm.min(1.1) * (1.25 - self.gear as f32 * 0.08)
    }
}

#[derive(Clone, Debug)]
pub struct Car {
    pub params: CarParams,
    pub pos: Vec2,
    pub vel: Vec2,
    pub heading: f32,
    pub yaw_rate: f32,
    /// current front wheel angle (rad, + = left)
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    /// local accelerations (m/s²), used for weight transfer and body roll
    pub accel_long: f32,
    pub accel_lat: f32,
    /// lateral sliding speed of the rear axle (m/s), drives smoke and skid marks
    pub rear_slide: f32,
    /// 0..1+, how much the driven wheels spin or lock
    pub wheelspin: f32,
    pub handbrake: bool,
    /// anti-lock brakes: without them a wheel braked past its grip locks and slides
    pub abs: bool,
    /// a braked axle is locked this step (skid marks, screech)
    pub locked: bool,
    /// slope of the ground under the car (dh/dx, dh/dz), set by the race: gravity pulls down it
    pub slope: Vec2,
    /// gears and revs; without one the power is spread smoothly over all speeds
    pub gearbox: Option<Gearbox>,
}

/// Simplified Pacejka "magic formula": on a paved road it peaks near 10° then
/// falls off to ~80 %; on loose ground (`loose` 1) it rises more softly, peaks
/// near 12° and keeps ~95 % past the peak, so a slide holds and can be steered.
fn tyre_curve(slip_angle: f32, loose: f32) -> f32 {
    let paved = (1.45 * (10.0 * slip_angle).atan()).sin();
    if loose <= 0.0 {
        return paved;
    }
    let gravel = (1.4 * (9.5 * slip_angle).atan()).sin();
    paved + (gravel - paved) * loose
}

/// A locked wheel: it slides, pushing against its own sliding direction (lat, lon).
fn locked_wheel(lon_v: f32, lat_v: f32, max: f32, loose: f32) -> (f32, f32) {
    // a locked tyre grips less than a rolling one; on gravel it digs in a little
    let k = max * (0.85 + 0.1 * loose) / (lon_v * lon_v + lat_v * lat_v).sqrt().max(0.1);
    (-lat_v * k, -lon_v * k)
}

/// Scales (a, b) so that its length does not exceed `max`.
fn friction_circle(a: f32, b: f32, max: f32) -> (f32, f32) {
    let len = (a * a + b * b).sqrt();
    if len > max {
        let k = max / len;
        (a * k, b * k)
    } else {
        (a, b)
    }
}

impl Car {
    pub fn new(pos: Vec2, heading: f32, params: CarParams) -> Car {
        Car {
            params,
            pos,
            vel: Vec2::ZERO,
            heading,
            yaw_rate: 0.0,
            steer: 0.0,
            throttle: 0.0,
            brake: 0.0,
            accel_long: 0.0,
            accel_lat: 0.0,
            rear_slide: 0.0,
            wheelspin: 0.0,
            handbrake: false,
            abs: true,
            locked: false,
            slope: Vec2::ZERO,
            gearbox: None,
        }
    }

    /// Up (+1) or down (-1) one gear (manual gearbox).
    pub fn shift(&mut self, dir: i32) {
        let (vx, _) = self.local_velocity();
        if let Some(g) = &mut self.gearbox {
            g.shift(dir, vx);
        }
    }

    /// Gear (0 = reverse) and revs (0..1), as the dials show them.
    pub fn gear_and_rpm(&self) -> Option<(usize, f32)> {
        let (vx, _) = self.local_velocity();
        self.gearbox.as_ref().map(|g| (if vx < -0.5 && self.brake > 0.0 { 0 } else { g.gear }, g.rpm))
    }

    pub fn forward(&self) -> Vec2 {
        vec2(self.heading.sin(), self.heading.cos())
    }

    pub fn left(&self) -> Vec2 {
        vec2(self.heading.cos(), -self.heading.sin())
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }

    pub fn local_velocity(&self) -> (f32, f32) {
        (self.vel.dot(self.forward()), self.vel.dot(self.left()))
    }

    /// Angle between where the car points and where it goes (rad, signed).
    pub fn slip_angle(&self) -> f32 {
        let (vx, vy) = self.local_velocity();
        if self.speed() < 1.0 {
            0.0
        } else {
            vy.atan2(vx)
        }
    }

    pub fn step(&mut self, input: &Input, surface: Surface, dt: f32) {
        let p = &self.params;
        let fwd = self.forward();
        let left = self.left();
        let (vx, vy) = self.local_velocity();
        let speed = self.speed();
        let wheelbase = p.cg_front + p.cg_rear;

        // off-road tyres keep part of the grip that loose ground takes away
        let grip = surface.grip + (1.0 - surface.grip) * surface.loose * p.offroad;
        let rolling = surface.rolling * (1.0 - 0.6 * surface.loose * p.offroad).max(0.1);

        // --- inputs, smoothed so that a keyboard behaves like an analog pedal
        let ramp = |cur: f32, target: f32, up: f32, down: f32| cur + (target - cur).clamp(-down * dt, up * dt);
        self.throttle = ramp(self.throttle, input.throttle, 4.0, 8.0);
        self.brake = ramp(self.brake, input.brake, 6.0, 10.0);
        self.handbrake = input.handbrake;

        // --- progressive steering with counter-steer assist (the front wheels
        // want to align with the direction of travel, like caster does)
        let steer_in = input.steer.clamp(-1.0, 1.0);
        let max_steer = p.max_steer / (1.0 + speed * p.steer_falloff);
        let mut target = -steer_in * max_steer;
        if vx > 3.0 {
            let front_travel = (vy + self.yaw_rate * p.cg_front).atan2(vx);
            target += front_travel * p.counter_steer_assist * (1.0 - 0.6 * steer_in.abs());
        }
        let target = target.clamp(-p.max_lock, p.max_lock);
        self.steer += (target - self.steer).clamp(-p.steer_rate * dt, p.steer_rate * dt);

        // --- normal loads with longitudinal weight transfer
        let transfer = p.cg_height / wheelbase * p.mass * self.accel_long * p.transfer_grip;
        let min_load = p.mass * G * 0.15;
        let down = p.downforce * speed * speed;
        let load_front = (p.mass * G * p.cg_rear / wheelbase - transfer).max(min_load) + down * 0.25;
        let load_rear = (p.mass * G * p.cg_front / wheelbase + transfer).max(min_load) + down * 0.75;

        // --- drive / brake requests
        let mut drive = 0.0;
        let mut brake_force = 0.0;
        let wheelspin = self.wheelspin;
        let throttle = self.throttle;
        let braking = self.brake > 0.1;
        let geared = self.gearbox.as_mut().map(|g| (g.update(p, vx, throttle, braking, wheelspin, dt), g.engine_brake_share()));
        if self.throttle > 0.0 {
            drive += self.throttle * geared.map_or(p.max_drive.min(p.power / vx.max(1.0)), |(f, _)| f);
        }
        if self.brake > 0.0 {
            if vx > 0.5 {
                brake_force = self.brake * p.brake_force;
            } else {
                drive -= self.brake * p.reverse_drive;
            }
        }
        // engine braking: lifting off slows the driven wheels (and moves the weight forward)
        if self.throttle < 0.05 && vx > 1.0 && p.engine_brake > 0.0 {
            drive -= p.engine_brake * (vx / 20.0).min(1.0) * (1.0 - self.throttle * 20.0) * geared.map_or(1.0, |(_, k)| k);
        }
        let drive_front = drive * p.drive_front;
        let drive_rear = drive - drive_front;

        // --- front axle
        let (sin_d, cos_d) = self.steer.sin_cos();
        let vf_y = vy + self.yaw_rate * p.cg_front;
        let front_lon_v = cos_d * vx + sin_d * vf_y;
        let front_lat_v = -sin_d * vx + cos_d * vf_y;
        let alpha_front = front_lat_v.atan2(front_lon_v.abs().max(3.0));
        let front_max = p.mu_front * grip * load_front;
        let front_lon_req = drive_front - (front_lon_v * 2.0).tanh() * brake_force * p.brake_front;
        let front_lat_req = -front_max * tyre_curve(alpha_front, surface.loose);
        // braked past its grip without ABS: the front locks and stops steering
        let front_locked = !self.abs && brake_force > 0.0 && front_lon_req.abs() > front_max && front_lon_v.abs() > 1.0;
        let (f_lat, f_lon) = if front_locked { locked_wheel(front_lon_v, front_lat_v, front_max, surface.loose) } else { friction_circle(front_lat_req, front_lon_req, front_max) };

        // --- rear axle; when the demand is too high, both components shrink
        // together, so a spinning tyre loses side grip without losing all of it
        let vr_y = vy - self.yaw_rate * p.cg_rear;
        let alpha_rear = vr_y.atan2(vx.abs().max(3.0));
        let rear_max = p.mu_rear * grip * load_rear;
        let mut rear_lon_req = drive_rear - (vx * 2.0).tanh() * brake_force * (1.0 - p.brake_front);
        if self.handbrake {
            rear_lon_req -= (vx * 2.0).tanh() * rear_max * 0.65;
        }
        let rear_lat_req = -rear_max * tyre_curve(alpha_rear, surface.loose);
        let rear_locked = !self.abs && brake_force > 0.0 && rear_lon_req.abs() > rear_max && vx.abs() > 1.0;
        self.locked = front_locked || rear_locked;
        self.wheelspin = (rear_lon_req.abs() - rear_max).max(0.0) / rear_max
            + (front_lon_req.abs() - front_max).max(0.0) / front_max
            + if self.handbrake && speed > 2.0 { 0.6 } else { 0.0 };
        let (mut r_lon, mut r_lat) = friction_circle(rear_lon_req, rear_lat_req, rear_max);
        if rear_locked {
            // locked rear wheels: the tail has nothing left to hold it
            (r_lat, r_lon) = locked_wheel(vx, vr_y, rear_max, surface.loose);
        }
        if self.handbrake && !rear_locked {
            r_lat = r_lat.clamp(-rear_max * 0.45, rear_max * 0.45);
        }
        self.rear_slide = vr_y.abs();

        // --- sum forces in the car frame
        let fx = cos_d * f_lon - sin_d * f_lat + r_lon;
        let fy = sin_d * f_lon + cos_d * f_lat + r_lat;
        let torque = p.cg_front * (sin_d * f_lon + cos_d * f_lat) - p.cg_rear * r_lat;

        let resist = -self.vel * (self.vel.length() * p.drag + p.rolling * rolling);
        let mut force = fwd * fx + left * fy + resist;
        // on a slope gravity pulls the car down it, unless it stands parked
        let parked = self.throttle < 0.01 && self.brake < 0.01 && self.vel.length() < 0.3;
        if self.slope != Vec2::ZERO && !parked {
            force -= self.slope * (9.81 * p.mass);
        }

        self.accel_long = fx / p.mass;
        self.accel_lat = fy / p.mass;

        self.vel += force / p.mass * dt;
        self.yaw_rate += torque / p.inertia * dt;

        // park the car instead of letting it creep
        if self.throttle < 0.01 && self.brake < 0.01 && self.vel.length() < 0.3 {
            self.vel *= 0.8;
            self.yaw_rate *= 0.8;
        }

        self.pos += self.vel * dt;
        self.heading += self.yaw_rate * dt;
    }

    /// World positions (x, z) of the rear wheels, for smoke and skid marks.
    pub fn rear_wheels(&self, half_track: f32) -> [Vec2; 2] {
        let f = self.forward();
        let l = self.left();
        let r = self.pos - f * self.params.cg_rear;
        [r + l * half_track, r - l * half_track]
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const DT: f32 = 1.0 / 240.0;

    pub fn run(car: &mut Car, input: Input, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            car.step(&input, Surface::ASPHALT, DT);
            assert!(car.pos.is_finite() && car.vel.is_finite() && car.heading.is_finite());
        }
    }

    #[test]
    fn same_numbers_as_drift_yard() {
        // Drift Yard printed: 92.2 km/h after 5 s, top 209.1 km/h, 24.0° after the handbrake
        let mut car = Car::new(Vec2::ZERO, 0.0, CarParams::drift_yard());
        let full = Input { throttle: 1.0, ..Default::default() };
        run(&mut car, full, 5.0);
        let v5 = car.speed() * 3.6;
        run(&mut car, full, 40.0);
        let top = car.speed() * 3.6;
        let mut hb = Car::new(Vec2::ZERO, 0.0, CarParams::drift_yard());
        hb.vel = vec2(0.0, 22.0);
        run(&mut hb, Input { steer: 1.0, handbrake: true, ..Default::default() }, 0.6);
        let slip = hb.slip_angle().to_degrees();
        println!("drift yard car: {v5:.1} km/h after 5 s, top {top:.1} km/h, handbrake slip {slip:.1}°");
        assert!((v5 - 92.2).abs() < 0.2 && (top - 209.1).abs() < 0.2 && (slip - 24.0).abs() < 0.2);
    }

    #[test]
    fn abs_keeps_steering_and_locked_wheels_slide() {
        // full brake and full lock at 25 m/s: without ABS the wheels lock and the car ploughs on
        let turn = |abs: bool| {
            let mut car = Car::new(Vec2::ZERO, 0.0, crate::cars::build_params(&crate::cars::specs()[0], &[0; crate::cars::PART_COUNT], Default::default()));
            car.abs = abs;
            car.vel = vec2(0.0, 25.0);
            let mut locked = false;
            for _ in 0..(0.8 / DT) as usize {
                car.step(&Input { brake: 1.0, steer: 1.0, ..Default::default() }, Surface::ASPHALT, DT);
                locked |= car.locked;
            }
            (car.heading.abs(), locked)
        };
        let (with_abs, abs_locked) = turn(true);
        let (without, locks) = turn(false);
        println!("abs: heading {with_abs:.3} rad with ABS, {without:.3} rad locked");
        assert!(!abs_locked && locks && with_abs > without * 1.5);
    }

    #[test]
    fn gearbox_shifts_and_holds_the_limiter() {
        let params = CarParams::drift_yard();
        let v_ref = (params.power / params.drag).cbrt();
        let full = Input { throttle: 1.0, ..Default::default() };
        // automatic: climbs through the gears and goes about as fast as without gears
        let mut auto = Car::new(Vec2::ZERO, 0.0, params.clone());
        auto.gearbox = Some(Gearbox::new(v_ref, false));
        run(&mut auto, full, 10.0);
        let mut plain = Car::new(Vec2::ZERO, 0.0, params.clone());
        run(&mut plain, full, 10.0);
        let g = auto.gearbox.as_ref().unwrap();
        println!("gearbox: {:.1} km/h in gear {} ({:.1} km/h without gears)", auto.speed() * 3.6, g.gear, plain.speed() * 3.6);
        assert!(g.gear >= 4 && auto.speed() > plain.speed() * 0.9);
        // manual, left in first: stuck on the limiter
        let mut stuck = Car::new(Vec2::ZERO, 0.0, params.clone());
        stuck.gearbox = Some(Gearbox::new(v_ref, true));
        run(&mut stuck, full, 6.0);
        let top1 = GEAR_TOPS[0] * v_ref;
        assert!(stuck.speed() < top1 * 1.02 && stuck.speed() > top1 * 0.9, "{} vs {}", stuck.speed(), top1);
        // up two gears and flat out: going back down to second would over-rev
        stuck.shift(1);
        stuck.shift(1);
        run(&mut stuck, full, 4.0);
        stuck.shift(-1);
        assert_eq!(stuck.gearbox.as_ref().unwrap().shifted, Some(Shift::Refused));
        assert_eq!(stuck.gearbox.as_ref().unwrap().gear, 3);
        // slower, it goes in
        stuck.vel *= 0.5;
        stuck.shift(-1);
        assert_eq!(stuck.gearbox.as_ref().unwrap().gear, 2);
    }

    #[test]
    fn steering_right_turns_right_on_screen() {
        let mut car = Car::new(Vec2::ZERO, 0.0, CarParams::drift_yard());
        car.vel = vec2(0.0, 12.0);
        run(&mut car, Input { throttle: 0.3, steer: 1.0, ..Default::default() }, 1.0);
        assert!(car.yaw_rate < 0.0);
    }
}
