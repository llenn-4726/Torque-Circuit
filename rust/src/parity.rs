//! The rules both ports must share, printed as canonical lines.
//! `cargo test --release parity_report -- --ignored --nocapture` prints them;
//! the C# port prints the same lines with `--parity`, and ../parity.sh diffs
//! the two. See ../PARITY.md. Port twin: ParityReport in ../csharp/SelfTest.cs.

#[cfg(test)]
mod tests {
    use crate::ai::{tests::lap_with, BRAKE_PLAN, CORNER_MARGIN, LOOSE_DOUBT};
    use crate::app::DIFFICULTIES;
    use crate::cars::{build_params, measure, specs, Handling, MAX_LEVEL, PAINTS, PART_COUNT, PART_PRICES};
    use crate::maps::maps;
    use crate::net::{MAX_PLAYERS, PORT, VERSION};
    use crate::physics::{CarParams, Surface};
    use crate::profile::START_MONEY;
    use crate::race::{race_prize, COUNTDOWN, PHYSICS_DT, PRIZES};
    use crate::referee::{GRID_SLACK, MAX_STRIKES, SLACK, SPEED_MARGIN};
    use crate::track::{Track, CHECKPOINTS, SEGMENTS};
    use crate::world::{grid_slot, RAIL_GAP};

    fn f(v: f32) -> String {
        format!("{v:.4}")
    }

    fn params(p: &CarParams) -> String {
        [
            p.mass, p.inertia, p.cg_front, p.cg_rear, p.cg_height, p.mu_front, p.mu_rear, p.power, p.max_drive, p.reverse_drive, p.brake_force,
            p.brake_front, p.transfer_grip, p.drag, p.rolling, p.drive_front, p.max_steer, p.steer_falloff, p.steer_rate, p.max_lock,
            p.counter_steer_assist, p.offroad,
        ]
        .iter()
        .map(|&v| f(v))
        .collect::<Vec<_>>()
        .join(" ")
    }

    fn surface(s: &Surface) -> String {
        format!("{} {} {}", f(s.grip), f(s.rolling), f(s.loose))
    }

    /// Exact lines: they must be the same in both ports.
    fn lines() -> Vec<String> {
        let mut out = vec![
            format!("net version={VERSION} port={PORT} max_players={MAX_PLAYERS}"),
            format!("race countdown={} physics_dt={} checkpoints={CHECKPOINTS} segments={SEGMENTS} rail_gap={}", f(COUNTDOWN), f(PHYSICS_DT), f(RAIL_GAP)),
            format!("profile start_money={START_MONEY}"),
            format!("prizes {}", PRIZES.map(|p| p.to_string()).join(" ")),
            format!("ai brake_plan={} corner_margin={} loose_doubt={}", f(BRAKE_PLAN), f(CORNER_MARGIN), f(LOOSE_DOUBT)),
            format!("referee speed_margin={} slack={} grid_slack={} max_strikes={MAX_STRIKES}", f(SPEED_MARGIN), f(SLACK), f(GRID_SLACK)),
        ];
        for (name, skill, level, factor) in DIFFICULTIES {
            out.push(format!("difficulty {name} skill={} level={level} prize={}", f(skill), f(factor)));
            for laps in [1, 3, 5, 10] {
                let won: Vec<String> = (1..=6).map(|pos| race_prize(pos, factor, laps).to_string()).collect();
                out.push(format!("prize {name} laps={laps} {}", won.join(" ")));
            }
        }
        for laps in [1, 3, 5, 10] {
            let won: Vec<String> = (1..=6).map(|pos| race_prize(pos, 1.0, laps).to_string()).collect();
            out.push(format!("prize online laps={laps} {}", won.join(" ")));
        }
        for (p, prices) in PART_PRICES.iter().enumerate() {
            out.push(format!("part {p} prices {}", prices.map(|v| v.to_string()).join(" ")));
        }
        for (k, (r, g, b)) in PAINTS.iter().enumerate() {
            out.push(format!("paint {k} {r} {g} {b}"));
        }
        for (ci, spec) in specs().iter().enumerate() {
            out.push(format!("car {ci} {} default_paint={} base {}", spec.name, spec.default_paint, params(&spec.base)));
            for part in 0..PART_COUNT {
                for level in 1..=MAX_LEVEL {
                    let mut levels = [0; PART_COUNT];
                    levels[part] = level;
                    out.push(format!("car {ci} part {part} level {level} {}", params(&build_params(spec, &levels, Handling::default()))));
                }
            }
            let tuned = Handling { steer_sensitivity: 0.9, assist: 0.2 };
            out.push(format!("car {ci} handling 0.9/0.2 {}", params(&build_params(spec, &[0; PART_COUNT], tuned))));
            for level in [0, MAX_LEVEL] {
                let s = measure(&build_params(spec, &[level; PART_COUNT], Handling::default()));
                out.push(format!("stats car {ci} level {level} top={:.2} 0-100={:.2} 100-0={:.2} grip={:.2}", s.top_speed_kmh, s.zero_to_100, s.braking_100_m, s.grip_g));
            }
        }
        for (mi, m) in maps().iter().enumerate() {
            let s = &m.shape;
            let h: Vec<String> = s.harmonics.iter().map(|(a, fr, ph)| format!("{} {} {}", f(*a), f(*fr), f(*ph))).collect();
            out.push(format!("map {mi} {} width={} barriers={} night={} road {} off {}", m.name, f(m.width), m.barriers, m.night, surface(&m.road), surface(&m.off_road)));
            out.push(format!("map {mi} shape base={} harmonics {} stretch={}", f(s.base), h.join(" "), f(s.stretch_x)));
            let track = Track::new(&m.shape, m.width);
            out.push(format!("map {mi} length={:.1} checkpoints {}", track.length, (0..CHECKPOINTS).map(|c| track.checkpoint_index(c).to_string()).collect::<Vec<_>>().join(" ")));
            for slot in 0..MAX_PLAYERS {
                let (idx, lane) = grid_slot(&track, slot);
                let p = track.lateral(idx, lane);
                out.push(format!("grid {mi} slot {slot} index={idx} at {:.2} {:.2}", p.x, p.y));
            }
        }
        out
    }

    /// AI lap times: the float maths differ by an ulp between the ports, so
    /// parity.sh compares these with a tolerance.
    fn laps() -> Vec<String> {
        let mut out = Vec::new();
        for mi in 0..3 {
            for ci in 0..3 {
                let mut runs = vec![("player".to_string(), 0.95, 0)];
                runs.extend(DIFFICULTIES.iter().map(|&(n, s, l, _)| (n.to_string(), s, l)));
                for (label, skill, level) in runs {
                    let t = lap_with(mi, ci, skill, 0.0, [level; PART_COUNT]).0;
                    out.push(format!("map {mi} car {ci} {label} {t:.2}"));
                }
            }
        }
        out
    }

    #[test]
    #[ignore]
    fn parity_report() {
        for l in lines() {
            println!("PARITY {l}");
        }
        for l in laps() {
            println!("PARITYLAP {l}");
        }
    }
}
