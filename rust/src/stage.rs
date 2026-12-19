//! Rally stages: the medal times, the penalty for being put back on the
//! road, and the co-driver's pace notes.

/// Bronze, silver, gold.
pub const MEDALS: [&str; 3] = ["Bronze", "Argent", "Or"];
/// Seconds added each time the car is put back on the road ("R").
pub const PENALTY: f32 = 5.0;
/// How much slower than the reference run each medal may be: bronze, silver, gold.
const MARGINS: [f32; 3] = [1.20, 1.10, 1.02];

/// The medal times (s) from the reference run, a fast AI driver in the
/// player's own car: bronze, silver, gold, to the tenth.
pub fn targets(reference: f32) -> [f32; 3] {
    MARGINS.map(|m| (reference * m * 10.0).round() / 10.0)
}

/// The medal a stage time earns: 0 none, 1 bronze, 2 silver, 3 gold.
pub fn medal(time: f32, targets: &[f32; 3]) -> usize {
    targets.iter().filter(|&&t| time <= t).count()
}

/// A corner graded like a rally pace note, from its radius (m): 6 is
/// nearly flat out, 1 the slowest bend; 0 a hairpin.
pub fn grade(radius: f32) -> u8 {
    match radius {
        r if r < 14.0 => 0,
        r if r < 24.0 => 1,
        r if r < 40.0 => 2,
        r if r < 65.0 => 3,
        r if r < 100.0 => 4,
        r if r < 160.0 => 5,
        _ => 6,
    }
}

/// What the co-driver calls: "Gauche 3", "Épingle droite".
pub fn note(left: bool, radius: f32) -> String {
    let side = if left { "gauche" } else { "droite" };
    match grade(radius) {
        0 => format!("Épingle {side}"),
        g => format!("{} {g}", if left { "Gauche" } else { "Droite" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medals_go_to_the_faster_times() {
        let t = targets(100.0);
        assert_eq!(t, [120.0, 110.0, 102.0]);
        assert_eq!(medal(101.0, &t), 3);
        assert_eq!(medal(102.0, &t), 3);
        assert_eq!(medal(105.0, &t), 2);
        assert_eq!(medal(119.9, &t), 1);
        assert_eq!(medal(130.0, &t), 0);
    }

    #[test]
    fn pace_notes_grade_the_corners() {
        assert_eq!(note(true, 10.0), "Épingle gauche");
        assert_eq!(note(false, 30.0), "Droite 2");
        assert_eq!(note(true, 120.0), "Gauche 5");
        assert!((1..200).map(|r| grade(r as f32)).collect::<Vec<_>>().windows(2).all(|w| w[0] <= w[1]));
    }
}
