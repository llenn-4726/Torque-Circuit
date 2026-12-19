# Torque Circuit

A native 3D rally and circuit racing game for Linux and Windows, written in Rust: macroquad 0.4, gilrs 0.11
(gamepad), cpal 0.18 (sound), tungstenite 0.30 (WebSocket), serde. One executable, nothing else to install.
Linux and Windows players can race each other online.

## Play on Windows

Download `TorqueCircuit-windows-x64.zip` from the [releases](../../releases) (or from the latest run of the
**build** workflow under *Actions*), unzip it anywhere and double-click the game:

| File | What it is |
|---|---|
| `TorqueCircuit.exe` | the game |
| `autoriser-pare-feu.bat` | lets other PCs join a game you host (see below) |

Nothing to install. The save goes to `%APPDATA%\torque-circuit\profile.json`.
Windows SmartScreen may warn about an unsigned program: *More info*, then *Run anyway*.

**Multiplayer on Windows.** To join a game, nothing is needed. To **host** one, Windows must let the other
computers in. When the firewall asks the first time you host, tick **Private networks** and allow it. If you
missed that window, run `autoriser-pare-feu.bat` once. It asks for administrator rights and opens TCP port 47820
on private networks only. Run `autoriser-pare-feu.bat remove` to close the port again. Your network must be set
to *Private* in the Windows settings, not *Public*.

## Play on Linux

Download `TorqueCircuit-linux-x64.tar.gz` from the releases and run `./torque-circuit`, or build it:

```bash
cd rust && cargo run --release
```

### What is in the game

- **Main menu** over a live demo race (it changes circuit every 80 s): a column of cards (Solo, Spéciales, Multijoueur,
  Garage, Replays, Paramètres) with the car in use below; menus use leaning rows with a gliding
  highlight, and the help line shows each key in a chip.
- **Solo**, five modes:
  - *Course contre l'IA*: 1–5 AI drivers, 1–10 laps or a timed race (5, 10 or 15 min: the race ends when the
    leader crosses the line after the time is up). *Normal* AI is about as fast as a good player in a stock car;
    *Difficile* drives level 2 parts, so it takes upgrades to beat it. Each AI driver has a personality: prudent
    (brakes early, keeps its distance), défensif (closes the door), agressif (brakes late, dives for gaps) or équilibré.
  - *Contre-la-montre*: alone against the **ghost** of your record lap (saved per circuit layout, car, parts and
    preparation), or of your best lap of the session.
  - *Entraînement*: alone, no clock, no laps: drive as long as you like, `R` puts the car back on the road.
  - *Championnat*: 5 rounds (one per circuit) or 10 (and the reversed layouts) against the same field. Points
    10-8-6-5-4-3 per round, a final bonus for the first three (3 000 / 1 500 / 800 $ × difficulty), the garage between
    rounds, a table after each round.
  - *Spéciale*: a rally stage, alone against the clock on a point-to-point road (see the roads below), from A to B or
    from B to A, from a standing start. The clock runs from the start line to the finish arch; each `R` (car put back
    on the road) adds 5 s. Medal times come from a run of the AI at 0.95 in your own car, parts and weather: gold
    within 2 %, silver within 10 %, bronze within 20 %. The HUD shows the stage clock, the penalties, the record,
    the road left with its three sectors, the medal times (crossed out once out of reach), split times against the
    record (green or red), and the co-driver's **pace notes**: the next corner graded like a rally note (*Gauche 3*,
    *Épingle droite*, 1 slow to 6 nearly flat) with its distance, and the one after when it follows close. The stage
    record is kept like a lap record (per car, parts and preparation), with its ghost.
- **Layouts**: each circuit in its normal direction or reversed, with or without an alternative section, narrow,
  normal or wide.
- **Race options**: rolling or standing start, collisions between cars on or off, weather (dry, damp, rain, changing:
  a shower comes and the racing line dries first), assists (braking markers with the next corner's distance and
  advised speed, ABS and traction control), the record ghost on or off.
- **Race HUD**: three sector times per lap (purple for the best, green or gold against the reference), live gap to
  the record lap (or the session's best), weather and grip.
- **Cameras**: chase, far chase, bonnet and **cockpit** (from the driver's seat: dashboard, dials, roll cage, the
  steering wheel turning with the front wheels and the driver's arms on it; the view rolls and pitches with the body).
  The camera last chosen is kept for the next race.
- **End-of-race film**: past the line the car drives a slow lap of honour while four shots take turns (orbit, roadside
  zoom, helicopter, low in front) behind letterbox bars, with a finish card and the arrivals. `Entrée` or A: results.
- **Replay** of the last race: any car, speed ×0.25 to ×4, pause, camera. *Enregistrer le replay* on the results
  screen saves it; the **Replays** screen (main menu) lists the saved races to watch, export to the Downloads folder
  (the localised one, e.g. `~/Téléchargements`) or delete, and imports the `.tcreplay` files found in Downloads.
- **Leaderboards**: lap records per circuit layout, car and parts; the 10 best results per circuit layout and race
  configuration (length, difficulty, field, weather).
- **Multiplayer**: one player hosts, the others pick the game in the LAN list or type the host's IP (up to 6 players,
  TCP port 47820, LAN discovery on UDP 47821). The host chooses circuit, layout, width, weather and collisions. A player
  who leaves or stops answering is announced: carry on, kick (host), wait for the host, or go back to the lobby.
- **Garage**: 13 cars, 5 parts with 3 levels each (Moteur, Turbo / Transmission, Pneus, Freins, Suspensions). Every part is a trade-off (weight, grip on asphalt against grip on dirt). Three **saved setups** per car
  (Polyvalent, Route, Terre by default), each with its fitted parts and a chassis preparation (Polyvalent, Asphalte:
  lower and stiffer, Terre: higher and softer). A test circuit shows the estimated lap time, braking distance and speed
  in the tightest corner, and how the selected change moves them.
- **Atelier** (main menu, or the garage's *Atelier* row): every part of a car's look, saved per car and shown to the
  other players online, in seven tabs. The camera frames what the selected row changes (the bonnet, the wheel, the
  tailpipes, the lamps; the driver's seat for the interior).
  - *Peinture*: body colour from the 10-colour chart or **a colour of one's own** (hue, saturation and brightness
    sliders: arrows, held arrows or a click on the bar), finish (gloss, metallic, pearl, colour-shift to the second
    colour at grazing angles, satin, matt, chrome), second colour (automatic contrast, the chart or one's own).
  - *Décoration*: the car's own design, plain, stripes, two-tone, rally band, flames, checker, lightning bolt,
    gradient (body colour to second colour, front to back), racing colours (band, chevrons, roof number); race number.
  - *Carrosserie*: bonnet (air scoop, louvres, power bulge, bare carbon), roof (scoop, roof bars, a bar of four lamps,
    bare carbon), wing (none, lip spoiler, GT wing, rally wing: the wings press the rear down at speed and add drag),
    body kit (sport: skirts, splitter and diffuser; wide: arch flares) and ride height (lowered, slammed, raised: a
    little more grip on tarmac, or more ease on dirt).
  - *Roues*: rims (the car's own, 5 spokes, multi-spoke, solid gravel wheel, turbine, split spokes, deep dish with a
    riveted polished lip), rim size (+1 and +2 inches: thinner sidewalls), rim colour (chart or one's own), camber,
    tyre sidewalls (white letters, white wall, red line), brake calliper colour.
  - *Éclairage et vitres*: headlights (halogen, xenon, yellow, blue-white), tail lights (red, smoked, crystal), window
    tint (clear, tinted, dark, mirror, blue) and an underbody neon in six colours (faint by day, bright at night).
  - *Intérieur*: steering wheel (sport, dished rally, yoke) and interior (race cage, road, tan leather, carbon).
  - *Moteur*: engine swap bought once per car (screaming four with individual throttles, big twin-turbo six,
    flat-plane race V8: each changes power, pull and weight, and has its own sound), with *Écouter le moteur* to hear
    it idle, blip, pull to the limiter and crackle on lift-off before buying; and the exhaust, heard as soon as it is
    changed: twin (fuller, a little louder), quad (louder and brighter, more pops), big bore (deeper and louder), side
    exit (next to no silencer: raw, raspy, the loudest, bangs on lift-off). The smoke and the flames come out of the
    new tips, and opponents are heard through their own exhausts.

  Each tab has a day / night preview and *Remettre d'origine*. Records set with a swap or a wing are kept apart.
- **Gearbox**: six gears with real revs (weak low down, the drive cut while a gear goes in, a limiter, a downshift past
  the red line refused). Automatic by default, manual in *Paramètres → Conduite et manette*.
- **Engine sounds**: every car has its own engine, built like a real one rather than from recordings: its cylinders
  fire in their order and each pulse rings in that car's exhaust pipe and silencer. Lynx: high-revving four with a
  second cam profile at the top; Bison: cross-plane V8 with its uneven burble and a lumpy idle; Ridge: six-cylinder
  turbo-diesel that knocks at idle; Vortex: rally turbo four with anti-lag bangs and straight-cut gear whine; Aster:
  raspy mid-mounted turbo V6; Kestrel: twin-carburettor four with a loud intake; Sabre: V12 firing every 60 degrees,
  a smooth wail up to 8 200 rpm; Comet: twin-rotor rotary, raspy and loping, up to 9 000 rpm; Mesa: supercharged V8
  with the blower's whine rising over its burble; Orca: turbo five-cylinder and its off-beat warble; Vela: flat-four
  with unequal headers, a rumble; Wren: turbo three-cylinder firing every 240 degrees, a thrum, and its whistle;
  Draco: V10 firing every 72 degrees, a howl with a second cam step near its 8 700 rpm. Turbos whistle as they spool (a turbo
  fitted in the garage too), the limiter cuts the firings, lifting off at high revs crackles. The nearest opponent is
  heard with its own engine, fading with distance and higher in pitch as it closes in.
- **Smoke and sound**: exhaust haze from each tailpipe, bangs and flames on lift-off at high revs, thick tyre smoke
  in slides; gear clunk, turbo blow-off, grinding gears, exhaust pops, crumpling metal and breaking glass on big hits,
  a tick at each split of a stage, a buzz for a penalty, a chime for a medal.
- **Pause**: Reprendre, Recommencer, *Paramètres* (the settings over the paused race), Quitter.
- **Settings**, in seven pages:
  - *Graphismes*: quality (scenery density, particles), resolution (1280×720 to 3840×2160), fullscreen, field of view,
    view distance (fog), fps counter;
  - *Audio*: master, engine and effects volumes;
  - *Conduite et manette*: steering at speed, counter-steer assist, automatic or manual gearbox, gamepad dead zone
    and sensitivity;
  - *Volant et vibrations*: steering wheel mode (raw axes: steering, throttle and brake axis, inverted pedals,
    steering range) with the live values of each axis, and the strength of the vibrations (gamepad rumble on knocks,
    off-road and slides);
  - *Touches du clavier*: every action can be rebound (up to 3 keys each; `Suppr` clears, a key already used
    elsewhere moves), and *Touches par défaut* restores them;
  - *Boutons de la manette*: the same for the gamepad buttons (up to 2 each; X clears);
  - *Profil*: driver name.

| Car | Class | Top speed | 0–100 km/h | 100–0 km/h | Grip |
|---|---|---|---|---|---|
| Lynx S | light sports car | 206.1 km/h | 5.15 s | 40.4 m | 1.15 g |
| Bison V8 | muscle car | 243.3 km/h | 4.92 s | 43.5 m | 1.11 g |
| Ridge 4x4 | off-road, 4WD | 200.6 km/h | 5.45 s | 50.7 m | 0.99 g |
| Vortex R4 | rally hatchback, 4WD turbo | 230.7 km/h | 3.84 s | 41.6 m | 1.04 g |
| Aster B | mid-engined rally coupé, RWD | 228.1 km/h | 4.52 s | 39.8 m | 1.08 g |
| Kestrel 1600 | classic rally saloon, RWD | 197.1 km/h | 5.78 s | 41.3 m | 0.99 g |
| Sabre V12 | front-engined V12 grand tourer, RWD | 265.2 km/h | 4.80 s | 48.5 m | 1.14 g |
| Comet RX | rotary-engined coupé, RWD | 233.1 km/h | 4.84 s | 43.7 m | 1.11 g |
| Mesa TT | desert trophy truck, supercharged V8, RWD | 236.7 km/h | 5.33 s | 57.9 m | 0.98 g |
| Orca 20V | sports estate, turbo five, FWD | 236.9 km/h | 5.55 s | 46.6 m | 1.08 g |
| Vela Spider | light roadster, flat-four, RWD | 195.2 km/h | 5.33 s | 39.3 m | 1.14 g |
| Wren 1.0T | small hot hatch, turbo three, FWD | 205.4 km/h | 5.71 s | 39.7 m | 1.13 g |
| Draco V10 | mid-engined supercar, V10, 4WD | 264.3 km/h | 5.09 s | 49.7 m | 1.16 g |

The models follow the proportions of real vehicle classes, with invented names (no real make is copied): a low
two-seat coupé, a long front-engined muscle car, a tall SUV on big tyres, a short turbo hatchback with a big wing and
mud flaps, a wedge-shaped mid-engined coupé with engine louvres and a pod of spot lamps, a boxy two-door saloon
with round lamps and chrome bumpers, a long-bonnet grand tourer with swept headlights, side gills, four round tail
lamps and four tailpipes, a wedge coupé with raised pop-up headlamps and a glass hatch, and a desert trophy truck with
long-travel arch flares, lug tyres, a bar of lamps on the roof, a cage over the bed and its spare wheel, a long
estate with three windows a side, roof rails and tall tail lamps up its tailgate, a small roadster with its cloth
hood up, oval lamps and a little mouth of a grille, a three-door hot hatch with swept lamps, a pinstripe in its grille,
a roof in the second colour and twin pipes in the middle, and a low mid-engined supercar with slim slanted lamps,
three intakes in the nose, big side intakes, its engine under glass and louvres, a light bar between its tail lamps,
a finned diffuser and a fixed wing. Each body is lofted through cross-sections (wheelbase, overhangs,
ground clearance, tumblehome of the cabin), with smooth shading along the car, wheel arches, spoked rims and brake
callipers, headlights and tail lights, grille, mirrors, door seams, a spoiler or roof rails and a spare wheel.

Among the first three cars, each has a circuit where it is the fastest: the Bison (with the Lynx) at night, the Lynx in
the mountains, the Ridge on the dirt. The rally cars are a class of their own: the Vortex R4 is the fastest on gravel,
dirt and snow, the Ridge next on snow; the Aster B is quick everywhere but never first; the Kestrel 1600 is the slowest
and the most playful. The Sabre V12 has the highest top speed and is about as quick as the Bison at night, but its
weight costs it in the mountains and under braking; the Comet RX is light and quick on tarmac without leading; the
Mesa TT is slow on tarmac, beats the Ridge on the open dirt of the canyon and the Combes, and loses to it on snow; the
Orca 20V, front-driven, is quick in a straight line and pushes wide when hurried; the Vela Spider is the shortest
on top speed, brakes the best and is a hair behind the Lynx in the mountains; the Wren 1.0T trails the sports cars
on tarmac but runs mid-pack on gravel and snow; the Draco V10, heavy and slow to pull out of a hairpin
but with the most grip, is about as quick as the Sabre and the Aster at night and never first elsewhere. All parts at level 3 save over 8 % per
lap everywhere with the first cars, over 5 % with every car on every circuit, and no part alone costs more than 2 %.

| Part | Level 1 / 2 / 3 | Gain | Cost |
|---|---|---|---|
| Moteur | 500 / 1 100 / 2 200 $ | top speed | +20 kg per level |
| Turbo / Transmission | 400 / 900 / 1 800 $ | acceleration | +10 kg, more wheelspin |
| Pneus | 700 / 1 400 / 2 800 $ | grip on asphalt | some speed and traction on dirt |
| Freins | 300 / 600 / 1 300 $ | braking distance | +6 kg |
| Suspensions | 500 / 1 100 / 2 200 $ | cornering on asphalt | less at ease on dirt |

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
| Spéciale des Combes | rally stage on gravel through wooded hills | 3.4 km |
| Col Enneigé | snowy mountain pass between guard rails, climbs and descents | 3.26 km |

The rally stages run on three **roads** instead: open stages from a start line to a finish arch, built from straights
and bends (no loop), with a tyre wall at each end.

| Road | Setting | Stage |
|---|---|---|
| Route des Lacets | mountain hairpins at dusk between guard rails, climbs and descents | 2.12 km |
| Docks de Port-Noir | harbour at night: right-angle turns between containers, a hairpin round a warehouse, cranes, concrete walls with hazard bands | 1.90 km |
| Corniche du Canyon | fast sweepers along the desert mesas, no barriers, sand on the outside | 2.92 km |

Scenery: lit city skyline, billboards, tyre stacks and brake boards on the circuit; fences, chalets, bushes and a
telegraph line in the mountains; dunes, a water tower and dry bushes in the canyon. Everything natural is smooth-shaded:
peaks with spurs, gullies and snow above a ragged line, table mountains in red and pale layers, wind-shaped dunes,
round tree crowns, bushes and half-sunk boulders, cacti with round arms. Ground and road are shaded by smooth noise
(grass patches, wear changing slowly along the road, rubbered racing line, dusty edges, repair patches; no grain
finer than the ground's grid), dirt roads have gravel berms of drifting colour, kerbs only in the corners, the verges
on hills are lit like the ground they meet; at night the lamps cast soft pools and the headlight beams fade at their
edges. Ambient light from sky and ground, and distance fog in the horizon colour. The rally stages have hills: the road follows a smoothed
relief (grades under 14 %), the ground meets it past a ditch, and cars feel the slope. Ground and road are cut into
chunks and scenery into 150 m cells; only the ones inside the camera's view and the view distance are drawn (the fps
counter shows how many).

### Money

You start with 2 000 $. Every part at level 3 on one car costs 15 300 $ (was 20 500 $).

| Mode | Prize |
|---|---|
| Race vs AI | 1 500 / 1 000 / 700 / 450 / 300 / 200 $ by position × difficulty (0.7 / 1.0 / 1.4) × laps / 3 (timed race: the winner's laps) |
| Championship | the race prize each round, + 3 000 / 1 500 / 800 $ × difficulty for the first three at the end |
| Time trial | 300 $ + 50 $ per lap, + 500 $ when you beat the lap record |
| Rally stage | 150 $ without a medal, 400 / 800 / 1 500 $ for bronze / silver / gold, + 500 $ for a stage record |
| Online (2 players or more) | 1 500 / 1 000 / 700 / 450 / 300 / 200 $ by position × laps / 3 |

### Controls

| Action | Keyboard | Gamepad |
|---|---|---|
| Throttle | `W` / `Z` / `Up` | RT |
| Brake, then reverse | `S` / `Down` | LT |
| Steer | `A` / `Q` / `D` / `Left` / `Right` | left stick |
| Handbrake | `Space` | A or RB |
| Gear up (manual gearbox) | `E` / `Left Shift` | B |
| Gear down (manual gearbox) | `X` / `Left Ctrl` | X |
| Camera (chase, far, bonnet, cockpit) | `C` | Y |
| Back on the road | `R` | Back / Select |
| Pause | `Esc` / `P` | Start |
| Menus | arrows, `Enter`, `Esc`, mouse | D-pad / stick, A, B |
| Fullscreen | `F11` | |

QWERTY (WASD) and AZERTY (ZQSD) both work by default; every keyboard action can be rebound in *Paramètres → Touches
du clavier*, every gamepad button in *Boutons de la manette*. Without ABS, a wheel locked by full braking slides and
no longer steers.

## Save file

`$XDG_DATA_HOME/torque-circuit/profile.json` (default `~/.local/share/torque-circuit/profile.json`),
`%APPDATA%\torque-circuit\profile.json` on Windows. JSON with snake_case keys, `"version": 2`: money, garage (levels
bought, levels fitted, paint and livery, saved setups per car), settings (with the key and button bindings, the wheel
and the last camera), lap records, leaderboards, last host address. Values out of range are repaired on load.

- **Lap records** are keyed `"<circuit><layout>-<car>-<levels>-<preparation>"`, for example `2rwa-1-31021-2`
  (Canyon Rouge reversed, wide, alternative section; Bison V8; parts 3 1 0 2 1; Terre).
- **Ghosts** of the record laps are in `ghosts/<record key>.json` next to the profile.
- **Replays** are in `replays/<date>_<circuit>.tcreplay` next to the profile: JSON with the circuit, layout, weather,
  the cars (name, car, paint, livery, finish time) and every car's pose 20 times a second (about 30 kB per car and
  minute).
- **Stage records** are lap records of the roads (the roads follow the circuits: `5` is the Route des Lacets, `6r`
  the Docks de Port-Noir from B to A); old drift scores in a save are ignored.
- **Leaderboards** are keyed `"<circuit><layout>|course-<laps or minutes>-<difficulty>-<opponents>-<weather>"` or
  `"…|chrono-<weather>"` or `"…|speciale-<weather>"`, 10 results each.
- **Migration**: a version 1 save is upgraded on load. Its records `"map-car"` become `"map-car-?????-?"` (parts
  unknown), and each car gets its three saved setups.

A save is never lost in silence:

- Each save first copies the previous file to `profile.json.bak`, then writes a `.tmp` file and renames it.
- A file that cannot be read is kept as `profile.json.corrupt-<time>`, never deleted.
- The backup is restored when it is valid; otherwise a new profile starts.
- A window tells the player what happened and where the broken file is.
- If the file exists but cannot be read at all (permissions), the game runs without saving rather than overwrite it.
- A save that fails during play shows an error message.

## How it works

| Module | Role |
|---|---|
| `physics.rs` | two-axle car model at 240 Hz: Pacejka tyre curve (and a softer one on gravel), weight transfer (with body roll and pitch for the view), friction circle per axle, brake bias, engine braking, locked wheels without ABS, 4WD split, handbrake, progressive steering, counter-steer assist, off-road tyres, gravity on slopes, six-speed gearbox (automatic or manual), downforce of the wings |
| `cars.rs` | the 13 cars (physics, model sections), upgrade effects and prices, wings, kits, engine swaps, paints and liveries, stats measured by a virtual test drive |
| `models.rs`, `carmesh.rs` | the car models: cross-sections lofted into a smooth body, stickers laid on it (windows, lamps, livery, number), 3D parts (bonnets, roof parts, tailpipes, wings) and detailed wheels; the meshes leave the paint out, so one mesh serves every colour and finish |
| `maps.rs`, `track.rs` | the 5 circuits (polar curves) and the 3 roads (straights and bends), surfaces, relief, lighting, scenery placed by a seeded RNG |
| `ai.rs` | AI driver: corner speeds from the curvature ahead, braking distance, aim point that never cuts across the grass, traction control, overtaking; the reference run of a rally stage |
| `race.rs` | grid or rolling start, countdown, laps, sectors and checkpoints, timed races, rally stages (penalties, splits, pace notes), standings, collisions (cars, rails, scenery), weather and grip, assists, tyre and exhaust smoke, dust, skid marks, rain, cameras, remote cars |
| `stage.rs` | rally stages: medal times, the penalty, pace-note grades |
| `replay.rs` | ghost laps (recording, playback, live gap, JSON files), the replay of the whole race, replay files (save, list, export, import) |
| `world.rs`, `gfx.rs`, `gpu.rs` | 3D: ground, road and scenery baked into meshes by chunk and kept on the graphics card, drawn when in view; sky dome, car models lit per pixel with the sky reflected in paint and glass (paint colours and finish given at draw time: metallic, pearl, colour-shift, matt, chrome; a carbon weave), the cockpit interior, sky/ground ambient, distance fog shader, billboards, text |
| `hud.rs`, `ui.rs`, `app.rs` | race HUD (position, times, standings, minimap, speedometer, rev counter and gear), stage HUD, menu widgets, screens |
| `audio.rs` | procedural sound: each engine's firings through its exhaust (pipe echoes, resonances, silencer, the workshop's exhaust colouring it), intake, turbo, supercharger, diesel knock, crackle, gear whine, the nearest opponent's engine; gear clunk, blow-off, exhaust pops, tyre screech, hits and breaking glass, beeps, chimes |
| `bench.rs` | `TORQUE_BENCH`: frame times on every circuit and road, then the garage |
| `net.rs`, `referee.rs` | online play and the host's checks, see below |
| `profile.rs`, `input.rs` | save file, keyboard and gamepad |

### Online protocol

WebSocket on TCP 47820, JSON text frames tagged by `"t"`, protocol version 11. The host is player 0 and relays the
messages; it overwrites the sender id, so a client can only speak for itself. Each computer simulates its own car and
sends its state 20 times a second.

- **Remote cars** are played 100 ms in the past, on a Hermite curve between the two states around that time (`ts`
  is the sender's race clock; the receiver estimates each sender's clock offset). Past the last state, a car is
  extrapolated for 0.3 s at most, then held. A jump (`R`) is not smoothed.
- **Pings** go both ways once a second. The lobby shows each player's ping. A peer silent for 6 s is dropped; a
  `hello` must arrive within 5 s.
- **Start.** The client's race clock is advanced by half the ping, so the countdown ends at the same moment
  everywhere. The host's referee uses arrival time minus the same delay.
- **Connecting** does not freeze the game: the join runs in the background, and a failure is shown with its reason.
- **LAN discovery**: the game list sends `{"t":"find","version"}` to UDP 47821 (broadcast) every second; each host
  answers `{"t":"game","name","port","players","map","racing","version"}`.
- **Disconnects**: a player who leaves is named, and the others choose to carry on or go back to the lobby. A player
  silent for 2 s is announced to the host (wait, carry on without them, or back to the lobby). A client who loses the
  host may wait for it (a new try every 3 s) or leave.

The host is also the **referee** (`referee.rs`). It does not trust the clients' positions or times:

- **Speed.** A state further from the last accepted one than the car could drive is dropped. The limit is the car's
  top speed with every part at level 3, × 1.25, plus 10 m. Going back to the last checkpoint (`R`) is allowed.
- **Start.** Before the start, a car must stay within 4 m of its grid box.
- **Kick.** After 15 dropped states the player is sent away ("positions incohérentes").
- **Laps.** The host counts each car through the checkpoints in order, with its own clock. Skipping a checkpoint
  means the lap does not count. The progress used for the standings is the host's, not the client's.
- **Finish.** Only the host announces finish times. A client's own `finish` message is ignored, and the official
  time replaces the one measured on the client.

```text
hello   {name, car, color, livery, version}  client -> host
welcome {id} / reject {reason}            host -> client
lobby   {players: [{id,name,car,color,livery}], map, laps, opts}
        livery = {paint2, design, rims, rim_color, lights, number, wing, kit, tyres, engine,
                  calipers, wheel, interior, body_rgb, second_rgb, rim_rgb, finish,
                  bonnet, roof, exhaust, height, camber, rim_size, tint, tails, neon}
                  (missing: the car's own look; *_rgb = 0x1RRGGBB for a colour of one's own, else 0)
start   {players, map, laps, opts}        host -> all
        opts = {layout: {reverse, width, alt}, weather, collisions}   (missing fields: defaults)
state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide, ts}
finish  {id, time}                        host -> all (official time)
bye     {id}
ping    {ms} / pong {ms}                  both ways, once a second
```

## Tests

```bash
cd rust && cargo test --release -- --nocapture
```

Checks: the balance (each of the first three cars fastest on its circuit, level 3 saves over 8 % everywhere, upgrades
pay for every car on every circuit), the physics of the reference car (92.2 km/h after 5 s, top speed 209.1 km/h, 24.0° handbrake slip), steering direction, ABS against locked wheels,
car stats and upgrades, an AI lap with every car on every map at two skills and three lanes, an AI lap on every layout,
the chassis preparations (Asphalte wins at night, Terre in the canyon), a 6-car race on every map, a race with every
option (reversed narrow variant, changing weather, rolling start, no contact), a timed race, the player's sectors,
session ghost, live gap and replay, the ghost files, the replay files (round trip, export and import, broken files
refused), the save file (round trip, liveries, cars added since the save, repair,
version 1 migration, leaderboards, broken file kept and backup restored), wheel and pedal mapping, the referee
(an honest AI lap timed like the car's own clock, teleports and skipped checkpoints refused, kick), the synth, every
engine (in range, louder on the throttle, its note at its firing rate, the V8's beat every two turns, gaps on the
limiter, no two alike, an opponent heard fading and pitched by its speed), an engine of its own for every car, every
exhaust on every engine (louder to the ear, as K-weighted loudness, and deeper or brighter as it should), the JSON shape,
a host with two clients over loopback (liveries reach the others, implausible states and client finish messages are not relayed, the LAN
search finds the host), the gearbox (shifts, limiter, refused downshifts), every car model in every livery (stickers on
the surface, the lighter far look), wheel wells that never stick out of the body, every rim style at every size, the tailpipes of each exhaust, the gradient,
colours kept out of the meshes, a livery from a bad save brought back into its tables, colours to HSV and back, ride
height in the handling, the roads (open, smooth, never crossing themselves, no wrap-around), the medal
times and pace-note grades, a rally stage to the finish of every road in both directions (the time from the start,
a medal for the AI, the car stopped before the tyre wall), and a replacement on a stage (5 s in the time, its
message, a split at each sector).

Balance numbers (lap time per car, map, part and AI level):
`cargo test --release balance_report -- --ignored --nocapture`.

Network probe between two running games (run one line in each terminal):

```bash
cd rust && TORQUE_PROBE=host:47910 cargo test --release probe -- --ignored --nocapture
cd rust && TORQUE_PROBE=join:127.0.0.1:47910 cargo test --release probe -- --ignored --nocapture
```

Screenshots: `TORQUE_SHOT=/tmp/tc` runs a scripted tour (menu, garage, the seven tabs of the workshop, solo and its options, a race
on each map with rain and a variant, results, replay, settings, training, pause, championship, online, the cockpit, the
end-of-race film, then a rally stage on each road with a split time, a penalty, the finish and the results) with the
AI driving, and saves `/tmp/tc-<label>.png` (`TORQUE_SHOT_FROM=<frame>` skips the scenes before that frame: 8110 for
the stages). The game moves 1/60 s per frame whatever the frame rate, so the shots always land at
the same moment. It earns no money, but it saves the profile: set `XDG_DATA_HOME` to a scratch folder to keep yours.

Car pictures: `TORQUE_MODELS=/tmp/m` saves every car from several angles, then quits (`TORQUE_MODELS_CAR=<index>` for
one car, `TORQUE_MODELS_DESIGN=<n>` for a livery design, `TORQUE_MODELS_PARTS=wing,kit,tyres,calipers` for parts,
`TORQUE_MODELS_LIVERY='{"bonnet":1,"finish":3,"neon":2}'` for any livery as JSON).

Engine sounds: `TORQUE_WAVS=/tmp/w cargo test --release write_engine_sounds -- --ignored` writes each engine through
a run (idle, a blip, a pull to the limiter, lift-off) to `/tmp/w/<n>.wav`, in the order of `audio::ENGINE_SOUNDS`
(`TORQUE_WAVS_EXHAUST=<1..4>` for an exhaust of the workshop, in the order of `cars::EXHAUSTS`).

Benchmark: `vblank_mode=0 TORQUE_BENCH=3` drives every circuit and road for 3 s after a 4 s warm-up (the AI at the
wheel, five AI cars on the circuits), then turns every car on the garage turntable, and prints the frames per second, the frame
times (mean, median, 99th percentile), the processor time to build a frame, the time spent in each step and the size
of the scenery.

## Development

Windows builds: the **build** workflow (`.github/workflows/build.yml`) builds and tests the game on
`windows-latest` and `ubuntu-latest` and uploads the archives. Pushing a tag such as `v1.0.0` publishes them as a
release. Release builds on Windows open no console window.

The font is DejaVu Sans Bold (`assets/`, see `assets/LICENSE-DejaVu.txt`).
