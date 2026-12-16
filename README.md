# Torque Circuit

A native 3D racing game for Linux, written twice with the same rules, tables, physics and network protocol:

| Port | Folder | Stack | Executable |
|---|---|---|---|
| Rust | `rust/` | macroquad 0.4, gilrs 0.11 (gamepad), cpal 0.18 (sound), tungstenite 0.30 (WebSocket), serde | `rust/target/release/torque-circuit` |
| C# | `csharp/` | .NET 10, Raylib-cs 8.1, System.Net.WebSockets, System.Text.Json | `csharp/build/publish/torque-circuit` |

Both ports read and write the same save file and can race each other online.

## Play

```bash
# Rust
cd rust && cargo run --release

# C# (self-contained executable, no .NET needed to play)
./csharp/build/publish/torque-circuit
```

### What is in the game

- **Main menu** over a live demo race (it changes circuit every 80 s).
- **Solo**: race against 1–5 AI drivers (Facile / Normal / Difficile) or time trial, 1–10 laps.
- **Multiplayer**: one player hosts, the others join with the host's IP (up to 6 players, TCP port 47820).
- **Garage**: 3 cars, 5 parts with 3 levels each (Moteur, Turbo / Transmission, Pneus, Freins, Suspensions), 10 paints. Bought levels can be fitted or removed at any time; the stat bars show the change before you buy.
- **Settings**: volumes, graphics quality, fullscreen, fps counter, steering at speed, counter-steer assist, gamepad dead zone, driver name.

| Car | Class | Top speed | 0–100 km/h | 100–0 km/h | Grip |
|---|---|---|---|---|---|
| Lynx S | light sports car | 211.5 km/h | 5.00 s | 40.6 m | 1.15 g |
| Bison V8 | muscle car | 243.1 km/h | 5.22 s | 47.3 m | 1.05 g |
| Ridge 4x4 | off-road, 4WD | 200.6 km/h | 5.45 s | 52.7 m | 0.99 g |

All parts at level 3 add about 13 % top speed, 1 s off the 0–100 and 20 % grip.

| Circuit | Surface | Length |
|---|---|---|
| Circuit Nocturne | asphalt at night, street lamps, grass run-off | 1.1 km |
| Col des Aiguilles | narrow mountain road between guard rails | 1.15 km |
| Canyon Rouge | wide dirt track in the desert (the 4x4 is at home here) | 1.5 km |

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

QWERTY (WASD) and AZERTY (ZQSD) both work.

## Save file

`$XDG_DATA_HOME/torque-circuit/profile.json` (default `~/.local/share/torque-circuit/profile.json`),
`%APPDATA%\torque-circuit\profile.json` on Windows. JSON with snake_case keys: money, garage (levels bought, levels fitted, paint per car),
settings, lap records per `"map-car"`, last host address. It is written to a `.tmp` file and then renamed, and values out of range are repaired on load.

## How it works

| Module (Rust / C#) | Role |
|---|---|
| `physics.rs` / `Physics.cs` | two-axle car model at 240 Hz: Pacejka tyre curve, weight transfer (with body roll and pitch for the view), friction circle per axle, brake bias, 4WD split, handbrake, progressive steering, counter-steer assist, off-road tyres |
| `cars.rs` / `Cars.cs` | the 3 cars (physics, box models), upgrade effects and prices, paints, stats measured by a virtual test drive |
| `maps.rs` / `Maps.cs`, `track.rs` / `Track.cs` | the 3 circuits (polar curves), surfaces, lighting, scenery placed by a seeded RNG (same in both ports) |
| `ai.rs` / `Ai.cs` | AI driver: corner speeds from the curvature ahead, braking distance, aim point that never cuts across the grass, traction control, overtaking |
| `race.rs` / `Race.cs` | grid, countdown, laps and checkpoints, standings, collisions (cars, rails, scenery), smoke, dust, skid marks, cameras, remote cars |
| `world.rs` / `World.cs`, `gfx.rs` / `Gfx.cs` | 3D: static scenery baked into meshes, sky dome, car models, flat lighting, billboards, text |
| `hud.rs` / `Hud.cs`, `ui.rs` / `Ui.cs`, `app.rs` / `App.cs` | race HUD (position, times, standings, minimap, speedometer), menu widgets, screens |
| `audio.rs` / `Audio.cs` | procedural sound (engine harmonics, tyre screech, beeps, hits): the same synth in both ports |
| `net.rs` / `Net.cs` | online play, see below |
| `profile.rs` / `Profile.cs`, `input.rs` / `Controls.cs` | save file, keyboard and gamepad |

### Online protocol

WebSocket on TCP 47820, JSON text frames tagged by `"t"`. The host is player 0 and relays every message;
it overwrites the sender id, so a client can only speak for itself. Each computer simulates its own car and sends its state 20 times a second;
the others extrapolate it from position, velocity and yaw rate.

```text
hello   {name, car, color, version}       client -> host
welcome {id} / reject {reason}            host -> client
lobby   {players: [{id,name,car,color}], map, laps}
start   {players, map, laps}              host -> all
state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide}
finish  {id, time}
bye     {id}
```

## Tests

Both ports run the same checks and must print the same numbers (the AI lap times may differ by a few tenths: float rounding differs between the two math libraries and a lap amplifies it).

```bash
cd rust && cargo test --release -- --nocapture

export DOTNET_ROOT=$HOME/.dotnet PATH=$HOME/.dotnet:$PATH
cd csharp && dotnet run -c Release -- --selftest
```

Checks: the physics against Drift Yard (92.2 km/h after 5 s, top speed 209.1 km/h, 24.0° handbrake slip), steering direction,
car stats and upgrades, an AI lap with every car on every map at two skills and three lanes, a 6-car race on every map,
the save file (round trip, repair, Rust file read by C#), the synth, the JSON shape, and a host with two clients over loopback.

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

Change a rule, a table or a constant in **both ports**, then run both test suites.

The font is DejaVu Sans Bold (`assets/`, see `assets/LICENSE-DejaVu.txt`).
