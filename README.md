# Torque Circuit

A native 3D racing game for Linux and Windows, written twice with the same rules, tables, physics and network protocol:

| Port | Folder | Stack | Executable |
|---|---|---|---|
| Rust | `rust/` | macroquad 0.4, gilrs 0.11 (gamepad), cpal 0.18 (sound), tungstenite 0.30 (WebSocket), serde | `rust/target/release/torque-circuit` |
| C# | `csharp/` | .NET 10, Raylib-cs 8.1, System.Net.WebSockets, System.Text.Json | `csharp/build/publish/torque-circuit` |

Both ports read and write the same save file and can race each other online, Linux and Windows mixed.

## Play on Windows

Download `TorqueCircuit-windows-x64.zip` from the [releases](../../releases) (or from the latest run of the
**build** workflow under *Actions*), unzip it anywhere and double-click a game:

| File | What it is |
|---|---|
| `TorqueCircuit-Rust.exe` | the Rust port |
| `TorqueCircuit-CSharp.exe` | the C# port (self-contained: no .NET install needed) |
| `autoriser-pare-feu.bat` | lets other PCs join a game you host (see below) |

Nothing to install. The save goes to `%APPDATA%\torque-circuit\profile.json`.
Windows SmartScreen may warn about an unsigned program: *More info*, then *Run anyway*.

**Multiplayer on Windows.** To join a game, nothing is needed. To **host** one, Windows must let the other
computers in. When the firewall asks the first time you host, tick **Private networks** and allow it. If you
missed that window, run `autoriser-pare-feu.bat` once. It asks for administrator rights and opens TCP port 47820
on private networks only. Run `autoriser-pare-feu.bat remove` to close the port again. Your network must be set
to *Private* in the Windows settings, not *Public*.

## Play on Linux

```bash
# Rust
cd rust && cargo run --release

# C# (self-contained executable, no .NET needed to play)
./csharp/build/publish/torque-circuit
```

### What is in the game

- **Main menu** over a live demo race (it changes circuit every 80 s).
- **Solo**: race against 1–5 AI drivers, time trial, or **training** (alone, no clock, no laps: drive as long as you
  like, `R` puts the car back on the road, `Esc` leaves), 1–10 laps. *Normal* AI is about as fast as a good player
  in a stock car; *Difficile* drives level 2 parts, so it takes upgrades to beat it.
- **Multiplayer**: one player hosts, the others join with the host's IP (up to 6 players, TCP port 47820).
- **Garage**: 3 cars, 5 parts with 3 levels each (Moteur, Turbo / Transmission, Pneus, Freins, Suspensions), 10 paints. Bought levels can be fitted or removed at any time; the stat bars show the change before you buy.
- **Settings**, in five pages:
  - *Graphismes*: quality (scenery density, particles), resolution (1280×720 to 3840×2160), fullscreen, field of view,
    view distance (fog), fps counter;
  - *Audio*: master, engine and effects volumes;
  - *Conduite et manette*: steering at speed, counter-steer assist, gamepad dead zone and sensitivity;
  - *Touches du clavier*: every action can be rebound (up to 3 keys each; `Suppr` clears, a key already used
    elsewhere moves), and *Touches par défaut* restores them;
  - *Profil*: driver name.

| Car | Class | Top speed | 0–100 km/h | 100–0 km/h | Grip |
|---|---|---|---|---|---|
| Lynx S | light sports car | 206.1 km/h | 5.15 s | 42.1 m | 1.15 g |
| Bison V8 | muscle car | 243.3 km/h | 4.92 s | 45.2 m | 1.11 g |
| Ridge 4x4 | off-road, 4WD | 200.6 km/h | 5.45 s | 52.7 m | 0.99 g |

The models follow the proportions of real vehicle classes (no real make is copied): a low two-seat coupé, a long
front-engined muscle car, a tall SUV on big tyres. Each body is lofted through cross-sections (wheelbase, overhangs,
ground clearance, tumblehome of the cabin), with smooth shading along the car, wheel arches, spoked rims and brake
callipers, headlights and tail lights, grille, mirrors, door seams, a spoiler or roof rails and a spare wheel.

Each car has a circuit where it is the fastest: the Bison (with the Lynx) at night, the Lynx in the mountains,
the Ridge on the dirt. All parts at level 3 add about 17 % top speed, 1 s off the 0–100 and 20 % grip, and save
10 to 12 % per lap.

| Part | Level 1 / 2 / 3 | Level 3 saves per lap (about) |
|---|---|---|
| Moteur | 500 / 1 200 / 2 600 $ | 0.6 s |
| Turbo / Transmission | 400 / 1 000 / 2 200 $ | 0.4 s |
| Pneus | 700 / 1 600 / 3 400 $ | 2.4 s |
| Freins | 300 / 700 / 1 600 $ | 0.3 s |
| Suspensions | 500 / 1 200 / 2 600 $ | 0.9 s |

| AI level | Skill | Parts | Prize factor |
|---|---|---|---|
| Facile | 0.86 | stock | × 0.7 |
| Normal | 0.93 | stock | × 1.0 |
| Difficile | 0.985 | level 2 | × 1.4 |

| Circuit | Surface | Length |
|---|---|---|
| Circuit Nocturne | asphalt at night, street lamps, grass run-off | 1.1 km |
| Col des Aiguilles | narrow mountain road between guard rails | 1.15 km |
| Canyon Rouge | wide dirt track in the desert (the 4x4 is at home here) | 1.5 km |

Scenery: lit city skyline, billboards, tyre stacks and brake boards on the circuit; fences, chalets, bushes and a
telegraph line in the mountains; dunes, a water tower and dry bushes in the canyon. Ground and road are shaded by
noise (grass patches, rubbered racing line, dusty edges, repair patches), kerbs only in the corners, ambient light
from sky and ground, and distance fog in the horizon colour. Scenery is baked into 150 m cells; cells beyond the
view distance are not drawn.

### Money

You start with 1 500 $.

| Mode | Prize |
|---|---|
| Race vs AI | 1 200 / 800 / 500 / 300 / 200 / 100 $ by position × difficulty (0.7 / 1.0 / 1.4) × laps / 3 |
| Time trial | 300 $ + 50 $ per lap, + 500 $ when you beat the lap record |
| Online (2 players or more) | 1 200 / 800 / 500 / 300 / 200 / 100 $ by position × laps / 3 |

### Controls

| Action | Keyboard | Gamepad |
|---|---|---|
| Throttle | `W` / `Z` / `Up` | RT |
| Brake, then reverse | `S` / `Down` | LT |
| Steer | `A` / `Q` / `D` / `Left` / `Right` | left stick |
| Handbrake | `Space` | A or RB |
| Camera (chase, far, hood) | `C` | Y |
| Back on the road | `R` | Back / Select |
| Pause | `Esc` / `P` | Start |
| Menus | arrows, `Enter`, `Esc`, mouse | D-pad / stick, A, B |
| Fullscreen | `F11` | |

QWERTY (WASD) and AZERTY (ZQSD) both work by default; every keyboard action can be rebound in *Paramètres → Touches
du clavier*.

## Save file

`$XDG_DATA_HOME/torque-circuit/profile.json` (default `~/.local/share/torque-circuit/profile.json`),
`%APPDATA%\torque-circuit\profile.json` on Windows. JSON with snake_case keys: money, garage (levels bought, levels fitted, paint per car),
settings (with the key bindings), lap records per `"map-car"`, last host address. Values out of range are repaired on load.

A save is never lost in silence:

- Each save first copies the previous file to `profile.json.bak`, then writes a `.tmp` file and renames it.
- A file that cannot be read is kept as `profile.json.corrupt-<time>`, never deleted.
- The backup is restored when it is valid; otherwise a new profile starts.
- A window tells the player what happened and where the broken file is.
- If the file exists but cannot be read at all (permissions), the game runs without saving rather than overwrite it.
- A save that fails during play shows an error message.

## How it works

| Module (Rust / C#) | Role |
|---|---|
| `physics.rs` / `Physics.cs` | two-axle car model at 240 Hz: Pacejka tyre curve, weight transfer (with body roll and pitch for the view), friction circle per axle, brake bias, 4WD split, handbrake, progressive steering, counter-steer assist, off-road tyres |
| `cars.rs` / `Cars.cs` | the 3 cars (physics, lofted body models), upgrade effects and prices, paints, stats measured by a virtual test drive |
| `maps.rs` / `Maps.cs`, `track.rs` / `Track.cs` | the 3 circuits (polar curves), surfaces, lighting, scenery placed by a seeded RNG (same in both ports) |
| `ai.rs` / `Ai.cs` | AI driver: corner speeds from the curvature ahead, braking distance, aim point that never cuts across the grass, traction control, overtaking |
| `race.rs` / `Race.cs` | grid, countdown, laps and checkpoints, standings, collisions (cars, rails, scenery), smoke, dust, skid marks, cameras, remote cars |
| `world.rs` / `World.cs`, `gfx.rs` / `Gfx.cs` | 3D: scenery baked into meshes by cell, sky dome, car models, flat lighting with sky/ground ambient, distance fog shader, billboards, text |
| `hud.rs` / `Hud.cs`, `ui.rs` / `Ui.cs`, `app.rs` / `App.cs` | race HUD (position, times, standings, minimap, speedometer), menu widgets, screens |
| `audio.rs` / `Audio.cs` | procedural sound (engine harmonics, tyre screech, beeps, hits): the same synth in both ports |
| `net.rs` / `Net.cs`, `referee.rs` / `Referee.cs` | online play and the host's checks, see below |
| `profile.rs` / `Profile.cs`, `input.rs` / `Controls.cs` | save file, keyboard and gamepad |

### Online protocol

WebSocket on TCP 47820, JSON text frames tagged by `"t"`, protocol version 3. The host is player 0 and relays the
messages; it overwrites the sender id, so a client can only speak for itself. Each computer simulates its own car and
sends its state 20 times a second.

- **Remote cars** are played 100 ms in the past, on a Hermite curve between the two states around that time (`ts`
  is the sender's race clock; the receiver estimates each sender's clock offset). Past the last state, a car is
  extrapolated for 0.3 s at most, then held. A jump (`R`) is not smoothed.
- **Pings** go both ways once a second. The lobby shows each player's ping. A peer silent for 6 s is dropped; a
  `hello` must arrive within 5 s.
- **Start.** The client's race clock is advanced by half the ping, so the countdown ends at the same moment
  everywhere. The host's referee uses arrival time minus the same delay.
- **Connecting** does not freeze the game: the join runs in the background, and a failure or a lost host is shown
  with its reason.

The host is also the **referee** (`referee.rs` / `Referee.cs`). It does not trust the clients' positions or times:

- **Speed.** A state further from the last accepted one than the car could drive is dropped. The limit is the car's
  top speed with every part at level 3, × 1.25, plus 10 m. Going back to the last checkpoint (`R`) is allowed.
- **Start.** Before the start, a car must stay within 4 m of its grid box.
- **Kick.** After 15 dropped states the player is sent away ("positions incohérentes").
- **Laps.** The host counts each car through the checkpoints in order, with its own clock. Skipping a checkpoint
  means the lap does not count. The progress used for the standings is the host's, not the client's.
- **Finish.** Only the host announces finish times. A client's own `finish` message is ignored, and the official
  time replaces the one measured on the client.

```text
hello   {name, car, color, version}       client -> host
welcome {id} / reject {reason}            host -> client
lobby   {players: [{id,name,car,color}], map, laps}
start   {players, map, laps}              host -> all
state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide, ts}
finish  {id, time}                        host -> all (official time)
bye     {id}
ping    {ms} / pong {ms}                  both ways, once a second
```

## Tests

Both ports run the same checks and must print the same numbers (the AI lap times may differ by a few tenths: float rounding differs between the two math libraries and a lap amplifies it).

```bash
cd rust && cargo test --release -- --nocapture

export DOTNET_ROOT=$HOME/.dotnet PATH=$HOME/.dotnet:$PATH
cd csharp && dotnet run -c Release -- --selftest
```

Checks: the balance (each car fastest on its circuit, level 3 saves over 8 % everywhere), the physics against Drift Yard (92.2 km/h after 5 s, top speed 209.1 km/h, 24.0° handbrake slip), steering direction,
car stats and upgrades, an AI lap with every car on every map at two skills and three lanes, a 6-car race on every map,
the save file (round trip, repair, Rust file read by C#, broken file kept and backup restored), the referee
(an honest AI lap timed like the car's own clock, teleports and skipped checkpoints refused, kick), the synth, the JSON shape,
and a host with two clients over loopback (implausible states and client finish messages are not relayed).

Balance numbers (lap time per car, map, part and AI level):
`cargo test --release balance_report -- --ignored --nocapture` or `torque-circuit --balance`.

### Rust / C# parity

`./parity.sh` runs everything that keeps the two ports in step:

- both builds and both test suites;
- the rules report of each port, which must be the same line for line: 124 lines of tables, prices, prizes,
  constants, measured stats and grid positions;
- the AI lap times, which may differ by 0.3 s at most;
- the network probes in both directions.

`PARITY.md` is the checklist to follow for every change. The CI runs `parity.sh` on each push.

Rust against C# online (run one line in each terminal):

```bash
# Rust hosts, C# joins
cd rust && TORQUE_PROBE=host:47910 cargo test --release probe -- --ignored --nocapture
./csharp/build/publish/torque-circuit --net-test join 127.0.0.1:47910

# C# hosts, Rust joins
./csharp/build/publish/torque-circuit --net-test host 47911
cd rust && TORQUE_PROBE=join:127.0.0.1:47911 cargo test --release probe -- --ignored --nocapture
```

Screenshots: `TORQUE_SHOT=/tmp/tc` runs a scripted tour (menu, garage, solo, a race on each map, results) with the AI driving,
and saves `/tmp/tc-<label>.png`. It earns no money, but it saves the profile: set `XDG_DATA_HOME` to a scratch folder to keep yours.

## Development

```bash
# .NET SDK installed in ~/.dotnet (not on PATH); build output goes to csharp/build/
export DOTNET_ROOT=$HOME/.dotnet PATH=$HOME/.dotnet:$PATH
cd csharp && dotnet run -c Release
dotnet publish TorqueCircuit.csproj -c Release -r linux-x64 --self-contained true \
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o build/publish
```

Change a rule, a table or a constant in **both ports**, then run `./parity.sh` (see `PARITY.md`).

Windows builds: the **build** workflow (`.github/workflows/build.yml`) builds and tests both ports on
`windows-latest` and `ubuntu-latest` and uploads the zips. Pushing a tag such as `v1.0.0` publishes them as a release.
The C# port can also be built for Windows from Linux:

```bash
dotnet publish csharp -c Release -r win-x64 --self-contained -p:PublishSingleFile=true \
  -p:IncludeNativeLibrariesForSelfExtract=true -o build/win
```

Release builds on Windows open no console window. The C# test flags (`--selftest`, `--parity`, `--net-test`)
still print into the console they are started from.

The font is DejaVu Sans Bold (`assets/`, see `assets/LICENSE-DejaVu.txt`).
