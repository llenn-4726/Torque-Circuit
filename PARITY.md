# Rust / C# parity checklist

Torque Circuit exists twice: `rust/` (macroquad) and `csharp/` (Raylib). The
two must play by the same rules, read the same save file and speak the same
network protocol, so a Rust player and a C# player can race each other.

Go through this list for **every** change, in both ports, before committing.

## 1. Change both ports in the same commit

Each Rust module has a C# twin, named in its header comment:

| Rust (`rust/src/`) | C# (`csharp/`) | What must match |
|---|---|---|
| `physics.rs` | `Physics.cs` | car model, every constant, the order of the maths |
| `cars.rs` | `Cars.cs` | car tables, upgrade factors, part prices, paints |
| `maps.rs`, `track.rs` | `Maps.cs`, `Track.cs` | shapes, widths, surfaces, checkpoints, scenery placement (same Rng calls in the same order) |
| `ai.rs` | `Ai.cs` | AI constants and driving logic |
| `race.rs` | `Race.cs` | countdown, lap counting, prizes (`race_prize` / `Race.Prize`) |
| `world.rs` | `World.cs` | grid slots, rail gap, look of the scenery (compare screenshots) |
| `referee.rs` | `Referee.cs` | host checks: speed margin, slack, strikes, checkpoints |
| `net.rs` | `Net.cs` | message shapes, `VERSION`, port, player limit |
| `profile.rs` | `Profile.cs` | JSON keys (snake_case), defaults, repair, backup |
| `app.rs` | `App.cs` | difficulties, screens, texts |
| tests in each module | `SelfTest.cs` | the same tests, printing the same numbers |

## 2. Before committing

- [ ] The fix or rule is in both ports, with the same numbers.
- [ ] A new constant or table is in both parity reports: `parity.rs`
      (Rust) and `ParityReport` in `SelfTest.cs` (C#).
- [ ] A new test exists in both ports: a Rust `#[test]` and a C#
      `SelfTest` entry with the same name.
- [ ] The network messages changed? Raise `VERSION` in `net.rs` **and**
      `Net.cs`, update both probes, and update the message list in the
      header of both files.
- [ ] The save format changed? Old files must still load: missing fields
      get their defaults, in both ports.
- [ ] `./parity.sh` ends with `PARITY OK`. It runs:
  - both builds and both test suites;
  - the rules report, which must be the same line for line;
  - AI lap times, which may differ by 0.3 s at most;
  - the network probes in both directions (Rust host with a C# client,
    then the reverse).
- [ ] README and the vault note describe the new behaviour.

## 3. Known, accepted differences

- **Float maths.** The two math libraries differ by about one ulp, so AI
  lap times drift by a few hundredths of a second. `parity.sh` allows
  0.3 s.
- **Scenery positions.** Telegraph poles are placed through float
  maths that differ by an ulp, so the `props` lines sum positions
  rounded to the metre.
- **Number formatting.** C# formats floats through `double` in the parity
  report, because a `float` custom format keeps only 7 digits.
- **Prize rounding.** Rust's `round()` rounds halves away from zero; C#
  does the same with `AiDriver.RoundAway`. Never use `Math.Round` without
  `MidpointRounding.AwayFromZero`.
- **Record structs in C#.** `new Handling()` uses the explicit
  parameterless constructor. Default parameter values do not apply to
  `new T()` on a record struct.
