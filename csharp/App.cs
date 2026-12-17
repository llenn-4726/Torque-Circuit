// The game's screens and how they lead to each other: main menu over a demo
// race, solo setup (race, time trial, training, championship) and its
// options, garage with loadouts, settings, leaderboards, online (host /
// join / lobby, LAN list), the race with its pause menu, the results, the
// championship table and the replay.
// Port twin: ../rust/src/app.rs.

using System.Globalization;
using System.Numerics;
using System.Text;
using Raylib_cs;
using static Raylib_cs.Raylib;
using static TorqueCircuit.Gfx;

namespace TorqueCircuit;

public sealed class App : IDisposable
{
    /// <summary>(name, AI skill, AI parts level, prize factor). Normal is about as fast as a
    /// good player in a stock car; Difficile needs upgrades (see the balance report in SelfTest.cs).</summary>
    public static readonly (string name, float skill, int level, float prize)[] Difficulties = [("Facile", 0.86f, 0, 0.7f), ("Normal", 0.93f, 0, 1f), ("Difficile", 0.985f, 2, 1.4f)];
    /// <summary>Windows asks before letting other computers reach a game that hosts.</summary>
    const string WindowsFirewall = "Windows : autorisez le jeu dans le pare-feu, ou lancez autoriser-pare-feu.bat";
    public static readonly string[] AiNames = ["Marco", "Yuki", "Sofia", "Kofi", "Lena"];
    /// <summary>Personality of each AI driver (index in AiDriver.Styles), in the order of AiNames.</summary>
    public static readonly int[] AiStyles = [3, 1, 2, 0, 3];
    static readonly string[] QualityNames = ["Basse", "Moyenne", "Haute"];
    static readonly string[] ViewDistances = ["Courte", "Moyenne", "Longue"];
    static readonly string[] SettingsPages = ["Graphismes", "Audio", "Conduite et manette", "Volant et vibrations", "Touches du clavier", "Boutons de la manette", "Profil"];
    /// <summary>Settings page of the keys (1-based, as settingsPage).</summary>
    const int KeysPage = 5;
    /// <summary>Settings page of the gamepad buttons.</summary>
    const int PadPage = 6;
    /// <summary>Settings page of the profile.</summary>
    const int ProfilePage = 7;
    /// <summary>Solo modes in the order the "Mode" row cycles through them.</summary>
    static readonly string[] SoloModes = ["Course contre l'IA", "Contre-la-montre", "Entraînement", "Championnat"];
    const int RaceKind = 0, TimeTrialKind = 1, TrainingKind = 2, ChampionshipKind = 3;
    /// <summary>Layouts of the "Tracé" row: (reverse, alternative section, label).</summary>
    static readonly (bool reverse, bool alt, string label)[] Traces = [(false, false, "Normal"), (true, false, "Inversé"), (false, true, "Variante"), (true, true, "Inversé + variante")];
    static readonly string[] Widths = ["Étroite", "Normale", "Large"];
    /// <summary>Race lengths: (laps, minutes); one of them is 0.</summary>
    public static readonly (int laps, int minutes)[] Durations = [(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (0, 5), (0, 10), (0, 15)];
    static readonly string[] Assists = ["Aucune", "Repères de freinage", "ABS + antipatinage", "Toutes"];
    /// <summary>Championship points by finishing position, and the final bonus of the
    /// first three (times the difficulty's prize factor).</summary>
    public static readonly int[] ChampPoints = [10, 8, 6, 5, 4, 3];
    public static readonly int[] ChampBonus = [3000, 1500, 800];
    /// <summary>Replay speeds.</summary>
    static readonly float[] ReplaySpeeds = [0.25f, 0.5f, 1f, 2f, 4f];
    static readonly Color Money = Rgba(1f, 0.85f, 0.3f, 1f);
    static readonly Color Gold = Rgba(1f, 0.82f, 0.25f, 1f);
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;

    enum Screen { Main, Solo, SoloOptions, Garage, Settings, Leaderboards, Multi, Lobby, Race, Results, Championship, Replay }
    enum Field { Name, Host }

    /// <summary>Choices of the solo setup screen, kept between races.</summary>
    sealed class SoloSetup
    {
        /// <summary>index in SoloModes</summary>
        public int Kind = RaceKind;
        public int Map;
        /// <summary>index in Traces</summary>
        public int Trace;
        /// <summary>-1 narrow, 0 normal, +1 wide</summary>
        public int Width;
        public int Opponents = 5, Difficulty = 1;
        /// <summary>index in Durations</summary>
        public int Duration = 2;
        public bool Rolling, Collisions = true;
        public int Weather;
        /// <summary>index in Assists</summary>
        public int Assists;
        public bool Ghost = true;
        /// <summary>championship: 3 rounds (one per circuit) or 6 (and the reversed layouts)</summary>
        public int Rounds = Maps.Count;

        public Mode Mode() => Kind switch { TimeTrialKind => TorqueCircuit.Mode.TimeTrial, TrainingKind => TorqueCircuit.Mode.Training, _ => TorqueCircuit.Mode.Race };

        public Layout Layout() => new(Traces[Trace].reverse, Width, Traces[Trace].alt);

        public int Laps() => Math.Max(Durations[Duration].laps, 1);

        public RaceOptions Opts() => new()
        {
            Layout = Layout(),
            Weather = Weather,
            Rolling = Rolling,
            Collisions = Collisions,
            // timed races are for races against the AI only
            Minutes = Kind == RaceKind ? Durations[Duration].minutes : 0,
            Markers = Assists is 1 or 3,
            Abs = Assists >= 2,
            Tc = Assists >= 2,
            Ghost = Ghost,
        };

        /// <summary>"3 tours" or "10 min".</summary>
        public string LengthLabel() => Durations[Duration] switch
        {
            (0, var m) => $"{m} min",
            (1, _) => "1 tour",
            (var l, _) => $"{l} tours",
        };
    }

    /// <summary>One driver in the championship table.</summary>
    sealed class ChampRow
    {
        public required string Name;
        public int Car, Paint, Points, Wins;
        /// <summary>points scored in the last round</summary>
        public int Last;
        public bool Mine;
    }

    /// <summary>A series of races against the same field; points after each round.</summary>
    sealed class Championship
    {
        public required List<(int map, Layout layout)> Rounds;
        /// <summary>rounds driven so far</summary>
        public int Round;
        public required List<ChampRow> Table;
        public required List<EntrantSetup> Entrants;
        public int Difficulty, Laps;
        public RaceOptions Opts;
        /// <summary>a round is being raced</summary>
        public bool Live;

        public bool Done => Round >= Rounds.Count;

        /// <summary>The table, best first (points, then wins); a stable sort, as in the Rust port.</summary>
        public List<ChampRow> Ranked() => Table.OrderByDescending(r => r.Points).ThenByDescending(r => r.Wins).ToList();
    }

    /// <summary>What a choice of an on-screen question does.</summary>
    enum PromptKind
    {
        /// <summary>close the question, carry on</summary>
        Dismiss,
        /// <summary>host: end the race, everybody back to the lobby</summary>
        ToLobby,
        /// <summary>host: go on without a player who does not answer</summary>
        Kick,
        /// <summary>client: try to reach the host again</summary>
        Reconnect,
        /// <summary>leave the online game</summary>
        Leave,
        /// <summary>client: stop racing, wait for the others on the results screen</summary>
        Abandon,
    }

    readonly record struct PromptAct(PromptKind Kind, byte Id = 0);

    /// <summary>A question shown over the screen (a player left, the host is gone...).</summary>
    sealed class Prompt
    {
        public required string Title, Text;
        public required List<(string label, PromptAct act)> Options;
        public Menu Menu = new();
    }

    /// <summary>Client: trying to reach a host that went away.</summary>
    sealed class Reconnect
    {
        public required string Addr;
        /// <summary>seconds until the next try</summary>
        public float Wait;
        public int Tries;
    }

    /// <summary>Results of the last race, as shown on the results screen.</summary>
    sealed record ResultRow(string Name, int Car, int Paint, float? Time, float? Best, bool Mine);
    sealed record Outcome(List<ResultRow> Rows, int Position, int Prize, List<string> Lines);

    readonly Profile profile;
    readonly Audio audio;
    readonly Controls controls = new();
    Screen screen = Screen.Main;
    Menu menu = new();
    readonly Billboards glows = new();
    readonly Texture2D sprite;
    Hud hud = new();
    Race demo;
    int demoMap;
    Race? race;
    bool paused;
    Menu pauseMenu = new();
    /// <summary>the settings are open from the pause menu</summary>
    bool inSettings;
    readonly SoloSetup solo = new();
    Championship? champ;
    int garageCar;
    int[] garageCursor;
    /// <summary>circuit of the garage's lap estimate</summary>
    int garageMap;
    readonly Dictionary<string, Stats> statsCache = [];
    /// <summary>garage estimates: (car, levels, tune, map) -> (lap time, speed in the tightest corner km/h)</summary>
    readonly Dictionary<string, (float lap, float corner)> estimates = [];
    /// <summary>the standard layout of each circuit, for the estimates</summary>
    readonly Track[] tracks;
    /// <summary>the race just finished, kept for its replay</summary>
    Race? finished;
    int replaySpeed = 2;
    bool replayPaused;
    /// <summary>record key of the race in progress (circuit layout, car, parts)</summary>
    string recordKey = "";
    /// <summary>leaderboards screen: which board</summary>
    int board;
    /// <summary>rank of the last result in its leaderboard</summary>
    int? boardRank;
    Prompt? prompt;
    Reconnect? reconnect;
    /// <summary>host: players already asked about (silent), until heard again</summary>
    readonly HashSet<byte> silentSeen = [];
    /// <summary>LAN search while on the online screen</summary>
    Finder? finder;
    /// <summary>vibration: what a knock adds, fading out</summary>
    float knock;
    Field? editing;
    Net? net;
    List<PlayerInfo> lobbyPlayers = [];
    int lobbyMap, lobbyLaps = 3;
    NetOptions lobbyOpts = new();
    float sendTimer, finishWait;
    Outcome? outcome;
    bool lapRecord;
    (string text, float age) message = ("", 99f);
    float turn = 0.6f;
    readonly string? lanIp;
    /// <summary>screenshot / demo mode: the AI drives the player's car</summary>
    public AiDriver? Autopilot;
    public bool Quit;
    /// <summary>message the player must acknowledge (a broken save found at start-up)</summary>
    string? alert;
    /// <summary>settings: 0 = list of pages, then one page per entry of SettingsPages</summary>
    int settingsPage;
    /// <summary>keys or buttons page: (action, slot) waiting for a key or button press</summary>
    (int action, int slot)? binding;
    /// <summary>keys or buttons page: slot under the cursor (0..MaxKeys or MaxButtons)</summary>
    int bindSlot;

    static RaceSetup DemoSetup(int map, int quality)
    {
        int[] paints = [0, 4, 3, 1, 2, 8];
        var setup = new RaceSetup { Map = map, Laps = 99, Mode = Mode.Race, Quality = quality };
        for (int k = 0; k < 6; k++)
            setup.Entrants.Add(new EntrantSetup(AiNames[k % 5], k % 3, paints[k], [1, 1, 1, 1, 1], Driver.Ai, 0.9f + 0.015f * k, 0, 0, AiStyles[k % 5]));
        return setup;
    }

    public App(Profile profile, string? alert)
    {
        this.profile = profile;
        this.alert = alert;
        audio = new Audio();
        var s = profile.Settings;
        audio.SetVolumes(s.MasterVolume, s.EngineVolume, s.EffectsVolume);
        demo = new Race(DemoSetup(0, s.Quality));
        sprite = SoftSprite();
        garageCar = profile.Car;
        garageCursor = (int[])profile.Garage[garageCar].Equipped.Clone();
        tracks = Maps.All.Select(m => Track.ForMap(m, new Layout())).ToArray();
        lanIp = Net.LanIp();
        controls.SetBindings(profile.Settings);
    }

    public void Dispose()
    {
        net?.Close();
        finder?.Dispose();
        race?.Dispose();
        finished?.Dispose();
        demo.Dispose();
        UnloadTexture(sprite);
        audio.Dispose();
    }

    void Say(string msg) => message = (msg, 0f);

    /// <summary>Saves the profile; a failure is shown instead of being lost.</summary>
    void Save()
    {
        if (profile.Save() is { } e) Say($"Sauvegarde impossible : {e}");
    }

    void Go(Screen s)
    {
        screen = s;
        menu = new Menu();
        editing = null;
        // the LAN search runs only on the online screen
        if (s == Screen.Multi) finder ??= new Finder();
        else
        {
            finder?.Dispose();
            finder = null;
        }
    }

    Stats StatsOf(int car, int[] levels, int tune)
    {
        string key = $"{car}:{string.Join(',', levels)}:{tune}";
        if (!statsCache.TryGetValue(key, out var st))
            statsCache[key] = st = Cars.Measure(Cars.BuildTuned(Cars.Specs[car], levels, tune, new Handling()));
        return st;
    }

    /// <summary>Estimated lap (AI at 0.95 on the standard layout) and speed in the tightest corner.</summary>
    (float lap, float corner) Estimate(int car, int[] levels, int tune, int map)
    {
        string key = $"{car}:{string.Join(',', levels)}:{tune}:{map}";
        if (estimates.TryGetValue(key, out var e)) return e;
        var m = Maps.All[map];
        var p = Cars.BuildTuned(Cars.Specs[car], levels, tune, new Handling());
        var track = tracks[map];
        var (lap, _, _) = AiDriver.LapTime(track, m.Road, m.OffRoad, p, 0.95f, 0f);
        float corner = MathF.Sqrt(AiDriver.RoadGrip(p, m.Road) * 9.81f * track.TightestRadius()) * 3.6f;
        estimates[key] = (lap, corner);
        return (lap, corner);
    }

    /// <summary>Record key of the player's car as fitted now, on a circuit layout.</summary>
    string MyRecordKey(int map, Layout layout)
    {
        var c = profile.Garage[profile.Car];
        return Profile.RecordKey(Layout.TrackKey(map, layout), profile.Car, c.Equipped, c.Tune());
    }

    static int Wrap(int v, int n) => ((v % n) + n) % n;
    static int PaintIndex(int c) => Wrap(c, Cars.Paints.Length);
    static Color PaintColor(int c) { var (r, g, b) = Cars.Paint(c); return new Color(r, g, b, (byte)255); }
    static string Fixed(float v, string format) => v.ToString(format, Inv);
    static int RoundMoney(float v) => (int)MathF.Round(v, MidpointRounding.AwayFromZero);

    // ================================================================ frame

    public void Frame()
    {
        float dt = MathF.Min(GetFrameTime(), 0.1f);
        controls.Poll(profile.Settings);
        audio.Pump();
        finder?.Poll();
        ReconnectTick(dt);
        message.age += dt;
        turn += dt * 0.35f;
        if (IsKeyPressed(KeyboardKey.F11))
        {
            profile.Settings.Fullscreen = !profile.Settings.Fullscreen;
            ApplyWindow();
            Save();
        }
        PollNet(dt);

        // a key being bound is not a menu move
        var nav = editing is null && alert is null && prompt is null && binding is null ? controls.Nav() : default;
        if (editing is not null) EditText();
        if (nav.Up || nav.Down || nav.Left || nav.Right || nav.Ok) audio.Play(new Sfx.Click());

        switch (screen)
        {
            case Screen.Race:
                RaceFrame(dt, nav);
                break;
            case Screen.Replay:
                ReplayFrame(dt, nav);
                break;
            case Screen.Garage:
                Ui.DrawTurntable(garageCar, profile.Garage[garageCar].Color, turn, false);
                Garage(nav);
                break;
            default:
                UpdateDemo(dt);
                demo.Draw(glows, sprite);
                Ui.ShadeLeft(GetScreenWidth() * 0.75f);
                switch (screen)
                {
                    case Screen.Main: MainMenu(nav); break;
                    case Screen.Solo: SoloMenu(nav); break;
                    case Screen.SoloOptions: SoloOptions(nav); break;
                    case Screen.Settings: SettingsMenu(nav); break;
                    case Screen.Leaderboards: Leaderboards(nav); break;
                    case Screen.Multi: Multi(nav); break;
                    case Screen.Lobby: Lobby(nav); break;
                    case Screen.Results: Results(nav); break;
                    case Screen.Championship: ChampionshipScreen(nav); break;
                }
                break;
        }
        if (screen != Screen.Race)
        {
            audio.SetCar(false, 0f, 0f, 0f);
            controls.SetRumble(0f, 0f);
        }
        PromptBox();
        Ui.Toast(message.text, message.age);
        AlertBox();
    }

    /// <summary>The question on top of the screen, if any; its choices are acted on here.</summary>
    void PromptBox()
    {
        if (prompt is not { } p) return;
        float s = Ui.Scale();
        float w = GetScreenWidth(), h = GetScreenHeight();
        Rect(0f, 0f, w, h, Rgba(0f, 0f, 0f, 0.5f));
        float bw = MathF.Min(680f * s, w - 40f);
        var lines = Ui.Wrap(p.Text, 20f * s, bw - 60f * s);
        float bh = 110f * s + lines.Count * 28f * s + p.Options.Count * 46f * s + 20f * s;
        float x = (w - bw) * 0.5f, y = (h - bh) * 0.5f;
        Panel(x, y, bw, bh, 0.95f);
        Rect(x, y, bw, 4f * s, Ui.Accent);
        Text(p.Title, x + 30f * s, y + 50f * s, 28f * s, Color.White);
        for (int k = 0; k < lines.Count; k++) Text(lines[k], x + 30f * s, y + 90f * s + k * 28f * s, 20f * s, Ui.Dim);
        var rows = p.Options.Select(o => Row.Button(o.label)).ToList();
        float my = y + 100f * s + lines.Count * 28f * s;
        var nav = alert is null ? controls.Nav() : default;
        // Échap picks the first choice (carry on / wait)
        PromptAct? picked = p.Menu.Run(rows, x + 30f * s, my, bw - 60f * s, nav) switch
        {
            (int i, { Kind: ActionKind.Activate }) => p.Options[i].act,
            (_, { Kind: ActionKind.Back }) => p.Options[0].act,
            _ => null,
        };
        if (picked is not { } act) return;
        prompt = null;
        switch (act.Kind)
        {
            case PromptKind.Dismiss: break;
            case PromptKind.ToLobby:
                FinishRace();
                Go(Screen.Lobby);
                break;
            case PromptKind.Kick:
                if (net is Host host)
                    foreach (var e in host.Kick(act.Id))
                        if (e is NetEvent.Left l)
                        {
                            race?.RemoteLeft(l.Id);
                            lobbyPlayers = lobbyPlayers.Where(pl => pl.Id != l.Id).ToList();
                        }
                break;
            case PromptKind.Reconnect:
                if (reconnect is not null) reconnect.Wait = 0f;
                Go(Screen.Lobby);
                break;
            case PromptKind.Leave:
                reconnect = null;
                LeaveOnline(null);
                break;
            case PromptKind.Abandon:
                FinishRace();
                break;
        }
    }

    void Ask(string title, string text, params (string label, PromptAct act)[] options) =>
        prompt = new Prompt { Title = title, Text = text, Options = [.. options] };

    /// <summary>Client waiting for a host that went away: a new try every 3 seconds.</summary>
    void ReconnectTick(float dt)
    {
        if (prompt is not null || net is not null || reconnect is not { } r) return;
        r.Wait -= dt;
        if (r.Wait > 0f) return;
        r.Wait = 3f;
        r.Tries++;
        int car = profile.Car;
        var c = Client.Connect(r.Addr, profile.Name, car, profile.Garage[car].Color);
        lobbyPlayers = [];
        net = c;
    }

    /// <summary>The alert on top of everything; Entrée, Échap or a click closes it.</summary>
    void AlertBox()
    {
        if (alert is null) return;
        float s = Ui.Scale();
        float w = GetScreenWidth(), h = GetScreenHeight();
        Rect(0f, 0f, w, h, Rgba(0f, 0f, 0f, 0.6f));
        float bw = MathF.Min(760f * s, w - 40f);
        var lines = Ui.Wrap(alert, 20f * s, bw - 60f * s);
        float bh = 150f * s + lines.Count * 28f * s;
        float x = (w - bw) * 0.5f, y = (h - bh) * 0.5f;
        Panel(x, y, bw, bh, 0.95f);
        Rect(x, y, bw, 4f * s, Ui.Accent);
        Text("Attention", x + 30f * s, y + 52f * s, 30f * s, Color.White);
        for (int k = 0; k < lines.Count; k++)
            Text(lines[k], x + 30f * s, y + 96f * s + k * 28f * s, 20f * s, Ui.Dim);
        TextCenter("OK  (Entrée)", w * 0.5f, y + bh - 26f * s, 20f * s, Ui.Accent);
        var n = controls.Nav();
        if (n.Ok || n.Back || IsMouseButtonPressed(MouseButton.Left)) alert = null;
    }

    void UpdateDemo(float dt)
    {
        demo.Update(dt, new Input());
        if (demo.Clock > 80f)
        {
            demoMap = (demoMap + 1) % 3;
            demo.Dispose();
            demo = new Race(DemoSetup(demoMap, profile.Settings.Quality)) { Clock = 0f };
        }
    }

    void MoneyCorner()
    {
        float s = Ui.Scale(), w = GetScreenWidth();
        Panel(w - 260f * s, 20f * s, 240f * s, 56f * s, 0.7f);
        TextRight(FmtMoney(profile.Money), w - 36f * s, 58f * s, 28f * s, Money);
    }

    static int AdjustDir(UiAction a) => a.Kind == ActionKind.Adjust ? a.Dir : 0;
    static bool Activated(UiAction a) => a.Kind == ActionKind.Activate;

    // ================================================================ menus

    void MainMenu(Nav nav)
    {
        float s = Ui.Scale();
        Text("TORQUE", 60f * s, 150f * s, 96f * s, Color.White);
        Text("CIRCUIT", 60f * s, 238f * s, 96f * s, Ui.Accent);
        Text("Course automobile · solo, IA et en ligne", 64f * s, 276f * s, 20f * s, Ui.Dim);
        MoneyCorner();
        Row[] rows = [Row.Button("Solo"), Row.Button("Multijoueur"), Row.Button("Garage"), Row.Button("Paramètres"), Row.Button("Quitter")];
        var car = Cars.Specs[profile.Car];
        if (menu.Run(rows, 60f * s, 330f * s, 420f * s, nav) is var (i, a) && Activated(a))
        {
            switch (i)
            {
                case 0: Go(Screen.Solo); break;
                case 1: Go(Screen.Multi); break;
                case 2: OpenGarage(); break;
                case 3: settingsPage = 0; Go(Screen.Settings); break;
                case 4: Quit = true; break;
            }
        }
        Text($"Voiture : {car.Name}  ·  {car.Class}", 60f * s, 610f * s, 20f * s, Color.White);
        Ui.Hint("Flèches / ZQSD / manette : naviguer   ·   Entrée : valider   ·   Échap : retour   ·   F11 : plein écran");
    }

    void OpenGarage()
    {
        garageCar = profile.Car;
        garageCursor = (int[])profile.Garage[garageCar].Equipped.Clone();
        Go(Screen.Garage);
    }

    enum SoloRow { Mode, Map, Trace, Rounds, Car, Loadout, Opponents, Difficulty, Length, Options, Start, Boards, Back }

    void SoloMenu(Nav nav)
    {
        float s = Ui.Scale();
        Ui.Title("Solo", "Course, contre-la-montre, entraînement libre ou championnat");
        MoneyCorner();
        int kind = solo.Kind;
        int car = profile.Car;
        var save = profile.Garage[car];
        bool racing = kind is RaceKind or ChampionshipKind;
        var rows = new List<(SoloRow id, Row row)> { (SoloRow.Mode, Row.Val("Mode", SoloModes[kind])) };
        if (kind == ChampionshipKind)
            rows.Add((SoloRow.Rounds, Row.Val("Manches", solo.Rounds > Maps.Count ? $"{2 * Maps.Count} (dont {Maps.Count} inversées)" : $"{Maps.Count} (une par circuit)")));
        else
        {
            rows.Add((SoloRow.Map, Row.Val("Circuit", Maps.All[solo.Map].Name)));
            rows.Add((SoloRow.Trace, Row.Val("Tracé", Traces[solo.Trace].label)));
        }
        rows.Add((SoloRow.Car, Row.Val("Voiture", Cars.Specs[car].Name)));
        rows.Add((SoloRow.Loadout, Row.Val("Réglage", $"{save.Loadouts[save.Active].Name} ({Cars.Tunes[save.Tune()]})")));
        if (racing)
        {
            rows.Add((SoloRow.Opponents, Row.Val("Adversaires", solo.Opponents.ToString())));
            rows.Add((SoloRow.Difficulty, Row.Val("Difficulté", Difficulties[solo.Difficulty].name)));
        }
        if (kind != TrainingKind)
        {
            string label = kind == RaceKind ? solo.LengthLabel() : $"{solo.Laps()} tour{(solo.Laps() > 1 ? "s" : "")}";
            rows.Add((SoloRow.Length, Row.Val(kind == RaceKind ? "Durée" : "Tours", label)));
        }
        rows.Add((SoloRow.Options, Row.Button("Options de course...")));
        rows.Add((SoloRow.Start, Row.Button(kind switch
        {
            TrainingKind => "Lancer l'entraînement",
            ChampionshipKind => "Lancer le championnat",
            _ => "Lancer la course",
        })));
        rows.Add((SoloRow.Boards, Row.Button("Classements et records")));
        rows.Add((SoloRow.Back, Row.Button("Retour")));
        var plain = rows.Select(r => r.row).ToList();
        var action = menu.Run(plain, 60f * s, 170f * s, 520f * s, nav);
        float w = GetScreenWidth();
        float pw = Math.Clamp(w - 700f * s, 300f * s, 620f * s);
        var layout = solo.Layout();
        float? record = profile.Record(MyRecordKey(solo.Map, layout));
        if (kind == ChampionshipKind)
        {
            Panel(w - pw - 40f * s, 110f * s, pw, 460f * s, 0.7f);
            Text("Championnat", w - pw - 20f * s, 150f * s, 30f * s, Color.White);
            var rounds = ChampRounds(solo.Rounds, solo.Layout());
            for (int k = 0; k < rounds.Count; k++)
                Text($"Manche {k + 1} : {Maps.All[rounds[k].map].Name} · {rounds[k].layout.Label()}", w - pw - 20f * s, 196f * s + k * 30f * s, 19f * s, Ui.Dim);
            Text($"Points : {string.Join(" · ", ChampPoints)}", w - pw - 20f * s, 400f * s, 18f * s, Color.White);
            float f = Difficulties[solo.Difficulty].prize;
            Text($"Bonus final : {string.Join(" / ", ChampBonus.Select(b => FmtMoney(RoundMoney(b * f))))}", w - pw - 20f * s, 430f * s, 18f * s, Money);
        }
        else Ui.DrawMapPreview(solo.Map, layout, w - pw - 40f * s, 110f * s, pw, 460f * s, record);
        var st = StatsOf(car, save.Equipped, save.Tune());
        Panel(w - pw - 40f * s, 590f * s, pw, 240f * s, 0.7f);
        Text($"{Cars.Specs[car].Name} · {Cars.Specs[car].Class}", w - pw - 20f * s, 624f * s, 20f * s, Color.White);
        Ui.DrawStats(st, null, w - pw - 20f * s, 636f * s, pw - 40f * s);
        float ty = 170f * s + plain.Count * 46f * s + 20f * s;
        switch (kind)
        {
            case TrainingKind:
                Text("Conduite libre : ni chrono, ni adversaires, ni gain.", 60f * s, ty, 20f * s, Ui.Dim);
                break;
            case TimeTrialKind:
                Text($"Récompense : {FmtMoney(300 + 50 * solo.Laps())} + 500 $ si record", 60f * s, ty, 20f * s, Money);
                break;
            default:
            {
                int prize = Race.Prize(1, Difficulties[solo.Difficulty].prize, solo.Laps());
                string per = kind == ChampionshipKind ? " par manche" : Durations[solo.Duration].minutes > 0 ? " (× tours du vainqueur / 3)" : "";
                Text($"Victoire : {FmtMoney(prize)}{per}", 60f * s, ty, 20f * s, Money);
                var names = Enumerable.Range(0, solo.Opponents).Select(k => $"{AiNames[k]} ({AiDriver.Styles[AiStyles[k]].name})");
                var wrapped = Ui.Wrap($"Face à : {string.Join(", ", names)}", 17f * s, 520f * s);
                for (int k = 0; k < wrapped.Count; k++) Text(wrapped[k], 60f * s, ty + 26f * s + k * 22f * s, 17f * s, Ui.Dim);
                break;
            }
        }
        // records are kept per set of parts: the best of them all, if it is another one
        if (kind != TrainingKind && profile.BestRecord(Layout.TrackKey(solo.Map, layout), car) is float b && b != record)
            Text($"Meilleur tour de cette voiture ici, toutes pièces confondues : {FmtTime(b)}", 60f * s, ty + 100f * s, 17f * s, Ui.Dim);

        if (action is not var (i, a)) return;
        var id = rows[i].id;
        int d = AdjustDir(a);
        int Cyc(int v, int n) => Wrap(v + d, n);
        if (a.Kind == ActionKind.Back || (id == SoloRow.Back && Activated(a)))
        {
            Go(Screen.Main);
            return;
        }
        switch (id)
        {
            case SoloRow.Mode: solo.Kind = Cyc(kind, SoloModes.Length); break;
            case SoloRow.Map: solo.Map = Cyc(solo.Map, Maps.Count); break;
            case SoloRow.Trace: solo.Trace = Cyc(solo.Trace, Traces.Length); break;
            case SoloRow.Rounds: solo.Rounds = solo.Rounds > Maps.Count ? Maps.Count : 2 * Maps.Count; break;
            case SoloRow.Car:
                profile.Car = Cyc(car, 3);
                Save();
                break;
            case SoloRow.Loadout:
            {
                var g = profile.Garage[car];
                g.Select(Cyc(g.Active, Profile.Loadouts));
                Save();
                break;
            }
            case SoloRow.Opponents: solo.Opponents = Math.Clamp(solo.Opponents + d, 1, 5); break;
            case SoloRow.Difficulty: solo.Difficulty = Math.Clamp(solo.Difficulty + d, 0, 2); break;
            case SoloRow.Length:
            {
                // time trials and championships count laps only
                int n = kind == RaceKind ? Durations.Length : 10;
                solo.Duration = Cyc(Math.Min(solo.Duration, n - 1), n);
                break;
            }
            case SoloRow.Options when Activated(a): Go(Screen.SoloOptions); break;
            case SoloRow.Start when Activated(a):
                if (kind == ChampionshipKind) StartChampionship();
                else StartSolo();
                break;
            case SoloRow.Boards when Activated(a):
                board = 0;
                Go(Screen.Leaderboards);
                break;
        }
    }

    /// <summary>Options of the solo races: width, start, contact, weather, assists, ghost.</summary>
    void SoloOptions(Nav nav)
    {
        float s = Ui.Scale();
        Ui.Title("Options de course", "Largeur de la piste, départ, contacts, météo et aides");
        static string Yes(bool b) => b ? "Oui" : "Non";
        var o = solo;
        Row[] rows =
        [
            Row.Val("Largeur de piste", Widths[o.Width + 1]),
            Row.Val("Départ", o.Rolling ? "Lancé (derrière une limite de vitesse)" : "Arrêté (sur la grille)"),
            Row.Val("Collisions entre voitures", Yes(o.Collisions)),
            Row.Val("Météo", Race.Weathers[o.Weather]),
            Row.Val("Aides au pilotage", Assists[o.Assists]),
            Row.Val("Fantôme du record (contre-la-montre)", Yes(o.Ghost)),
            Row.Button("Retour"),
        ];
        var action = menu.Run(rows, 60f * s, 180f * s, 760f * s, nav);
        string[] help =
        [
            "Variable : une averse arrive au bout d'une minute environ, puis la piste sèche (la trajectoire d'abord).",
            "Humide : la piste sèche peu à peu. Pluie : elle reste mouillée. Sur la terre, l'eau gêne moins que sur le bitume.",
            "Repères : distance et vitesse conseillée du prochain virage, et une bande là où il faut freiner.",
            "ABS : les roues ne bloquent pas au freinage. Antipatinage : moins de gaz quand les roues patinent.",
        ];
        for (int k = 0; k < help.Length; k++) Text(help[k], 60f * s, 560f * s + k * 26f * s, 17f * s, Ui.Dim);
        if (action is not var (i, a)) return;
        int d = AdjustDir(a);
        if (a.Kind == ActionKind.Back || (i == 6 && Activated(a)))
        {
            Go(Screen.Solo);
            return;
        }
        switch (i)
        {
            case 0: o.Width = Math.Clamp(o.Width + d, -1, 1); break;
            case 1: o.Rolling = !o.Rolling; break;
            case 2: o.Collisions = !o.Collisions; break;
            case 3: o.Weather = Wrap(o.Weather + d, Race.Weathers.Length); break;
            case 4: o.Assists = Wrap(o.Assists + d, Assists.Length); break;
            case 5: o.Ghost = !o.Ghost; break;
        }
    }

    /// <summary>Every leaderboard and the lap records, one page each (left / right).</summary>
    void Leaderboards(Nav nav)
    {
        float s = Ui.Scale();
        // pages: the lap records of each circuit layout, then each leaderboard
        var trackKeys = profile.Records.Keys.Select(k => k.Split('-')[0]).Distinct().OrderBy(k => k, StringComparer.Ordinal).ToList();
        var boards = profile.Leaderboards.Keys.ToList();
        int pages = trackKeys.Count + boards.Count;
        Ui.Title("Classements", "Records du tour et meilleurs résultats, par circuit et par configuration");
        float x = 60f * s, top = 200f * s;
        float w = MathF.Min(GetScreenWidth() - 120f * s, 1100f * s);
        if (pages == 0) Text("Aucun résultat pour l'instant : terminez une course ou un tour chronométré.", x, top, 22f * s, Ui.Dim);
        else
        {
            board = Math.Min(board, pages - 1);
            int page = board;
            if (page < trackKeys.Count)
            {
                string tk = trackKeys[page];
                var (map, layout) = ParseTrackKey(tk);
                Text($"Records du tour · {Maps.All[map].Name} · {layout.Label()}   ({page + 1}/{pages})", x, top - 20f * s, 24f * s, Color.White);
                var list = profile.Records.Where(kv => kv.Key.Split('-')[0] == tk).OrderBy(kv => kv.Value).ToList();
                Panel(x, top, w, 50f * s + 34f * s * Math.Min(list.Count, 12), 0.75f);
                foreach (var (label, cx) in new[] { ("#", 20f), ("VOITURE", 70f), ("PIÈCES (MOT TUR PNE FRE SUS)", 300f), ("PRÉPARATION", 640f), ("TOUR", 860f) })
                    Text(label, x + cx * s, top + 32f * s, 15f * s, Ui.Accent);
                for (int k = 0; k < Math.Min(list.Count, 12); k++)
                {
                    float y = top + 70f * s + k * 34f * s;
                    var parts = list[k].Key.Split('-');
                    int car = parts.Length > 1 && int.TryParse(parts[1], out int c) ? Math.Min(c, 2) : 0;
                    string levels = parts.Length > 2 ? parts[2] : "?????";
                    string tune = parts.Length > 3 && int.TryParse(parts[3], out int t) ? Cars.Tunes[Math.Min(t, 2)] : "inconnue";
                    levels = levels.Contains('?') ? "inconnues (ancien profil)" : string.Join("  ", levels.Select(ch => ch.ToString()));
                    Text((k + 1).ToString(), x + 20f * s, y, 19f * s, k == 0 ? Gold : Color.White);
                    Text(Cars.Specs[car].Name, x + 70f * s, y, 19f * s, Color.White);
                    Text(levels, x + 300f * s, y, 18f * s, Ui.Dim);
                    Text(tune, x + 640f * s, y, 18f * s, Ui.Dim);
                    Text(FmtTime(list[k].Value), x + 860f * s, y, 19f * s, Color.White);
                }
            }
            else
            {
                string key = boards[page - trackKeys.Count];
                var b = profile.Leaderboards[key];
                string tk = key.Split('|')[0];
                string where;
                if (tk == "champ") where = "Championnat";
                else
                {
                    var (map, layout) = ParseTrackKey(tk);
                    where = $"{Maps.All[map].Name} · {layout.Label()}";
                }
                Text($"{where} · {b.Label}   ({page + 1}/{pages})", x, top - 20f * s, 24f * s, Color.White);
                Panel(x, top, w, 50f * s + 34f * s * b.Scores.Count, 0.75f);
                foreach (var (label, cx) in new[] { ("#", 20f), ("PILOTE", 70f), ("VOITURE", 290f), ("PIÈCES", 450f), ("PLACE", 620f), ("TEMPS", 720f), ("MEILLEUR TOUR", 860f) })
                    Text(label, x + cx * s, top + 32f * s, 15f * s, Ui.Accent);
                for (int k = 0; k < b.Scores.Count; k++)
                {
                    var sc = b.Scores[k];
                    float y = top + 70f * s + k * 34f * s;
                    string levels = string.Concat(sc.Levels.Select(l => l.ToString()));
                    Text((k + 1).ToString(), x + 20f * s, y, 19f * s, k == 0 ? Gold : Color.White);
                    Text(sc.Name, x + 70f * s, y, 19f * s, Color.White);
                    Text(Cars.Specs[Math.Min(sc.Car, 2)].Name, x + 290f * s, y, 18f * s, Ui.Dim);
                    Text($"{levels} · {Cars.Tunes[Math.Min(sc.Tune, 2)]}", x + 450f * s, y, 17f * s, Ui.Dim);
                    Text(Hud.Ordinal(Math.Max(sc.Position, 1)), x + 620f * s, y, 19f * s, Color.White);
                    Text(FmtTime(sc.Total), x + 720f * s, y, 19f * s, Color.White);
                    Text(FmtTime(sc.Best), x + 860f * s, y, 19f * s, Ui.Dim);
                }
            }
        }
        Row[] rows = [Row.Val("Page", pages == 0 ? "—" : $"{board + 1} / {pages}"), Row.Button("Retour")];
        float my = GetScreenHeight() - 170f * s;
        if (menu.Run(rows, x, my, 420f * s, nav) is var (i, a))
        {
            if (i == 0 && a.Kind == ActionKind.Adjust && pages > 0) board = Wrap(board + a.Dir, pages);
            else if (a.Kind == ActionKind.Back || (i == 1 && Activated(a))) Go(Screen.Solo);
        }
        Ui.Hint("Gauche / droite : page suivante   ·   Échap : retour");
    }

    void Garage(Nav nav)
    {
        float s = Ui.Scale(), w = GetScreenWidth(), h = GetScreenHeight();
        int car = garageCar;
        var spec = Cars.Specs[car];
        Ui.Title("Garage", "Améliorations, réglages enregistrés et peinture");
        MoneyCorner();
        Text(spec.Name, 60f * s, h - 150f * s, 44f * s, Color.White);
        Text(spec.Class, 60f * s, h - 118f * s, 22f * s, Ui.Accent);
        Text(spec.Description, 60f * s, h - 88f * s, 18f * s, Ui.Dim);
        if (profile.Car == car) Text("✔ Voiture de course", 60f * s, h - 60f * s, 18f * s, Rgba(0.4f, 1f, 0.55f, 1f));

        // rows: 0 car, 1 loadout, 2 preparation, 3..7 parts, 8 paint, 9 test circuit, 10 choose, 11 back
        const int Part0 = 3;
        var save = profile.Garage[car];
        var equipped = (int[])save.Equipped.Clone();
        int tune = save.Tune();
        var rows = new List<Row>
        {
            Row.Val("Voiture", spec.Name),
            Row.Val("Réglage enregistré", $"{save.Loadouts[save.Active].Name} ({save.Active + 1}/{Profile.Loadouts})"),
            Row.Val("Préparation du châssis", Cars.Tunes[tune]),
        };
        for (int p = 0; p < Cars.PartCount; p++)
        {
            int c = garageCursor[p];
            string state = c == equipped[p] ? (c == 0 ? "Série" : $"Niv. {c} monté")
                : c <= save.Levels[p] ? $"Niv. {c} : monter"
                : c == save.Levels[p] + 1 ? $"Niv. {c} : {FmtMoney(Cars.PartPrices[p][c - 1])}"
                : $"Niv. {c} : bloqué";
            rows.Add(Row.Val(Cars.PartNames[p], state));
        }
        rows.Add(Row.Val("Peinture", Cars.PaintNames[save.Color]));
        rows.Add(Row.Val("Circuit d'essai", Maps.All[garageMap].Name));
        rows.Add(Row.Button(profile.Car == car ? "Retour" : "Choisir cette voiture"));
        rows.Add(Row.Button("Retour").Disabled(profile.Car == car));

        float px = w - 660f * s;
        float rowH = 38f * s;
        bool IsPart(int r) => r >= Part0 && r < Part0 + Cars.PartCount;
        // Entrée on a part buys or fits the level under the cursor
        if (nav.Ok && IsPart(menu.Sel))
        {
            ApplyPart(menu.Sel - Part0);
            nav.Ok = false;
        }
        menu.RowHeight = 38f;
        var action = menu.Run(rows, px, 150f * s, 620f * s, nav);
        // level pips next to each part
        for (int p = 0; p < Cars.PartCount; p++)
        {
            float ry = 150f * s + (p + Part0) * rowH;
            for (int l = 1; l <= Cars.MaxLevel; l++)
            {
                float x = px + 282f * s + l * 22f * s;
                var c = l <= save.Equipped[p] ? Ui.Accent : l <= save.Levels[p] ? Rgba(1f, 1f, 1f, 0.7f) : Rgba(1f, 1f, 1f, 0.15f);
                Rect(x, ry + 12f * s, 16f * s, 12f * s, c);
                if (l == garageCursor[p] && l != save.Equipped[p])
                    DrawRectangleLinesEx(new Rectangle(x - 2f, ry + 10f * s, 16f * s + 4f, 12f * s + 4f), 2f, Color.White);
            }
        }
        int sel = menu.Sel;
        string help = IsPart(sel) ? Cars.PartEffects[sel - Part0]
            : sel == 2 ? Cars.TuneEffects[tune]
            : sel == 1 ? "Chaque réglage garde ses pièces montées et sa préparation (ex. Route, Terre)."
            : "";
        Text(help, px + 10f * s, 150f * s + rows.Count * rowH + 14f * s, 16f * s, Ui.Dim);
        // swatches
        float sy = 150f * s + 8f * rowH;
        for (int k = 0; k < Cars.Paints.Length; k++)
        {
            float x = px + 230f * s + k * 20f * s;
            if (k == save.Color) Rect(x - 2f, sy + 4f * s, 18f * s + 4f, 26f * s + 4f, Color.White);
            Rect(x, sy + 6f * s, 18f * s, 26f * s, PaintColor(k));
        }

        // stats with the selected change previewed
        var st = StatsOf(car, equipped, tune);
        var preview = (int[])equipped.Clone();
        if (IsPart(sel)) preview[sel - Part0] = garageCursor[sel - Part0];
        bool changed = !preview.SequenceEqual(equipped);
        Stats? pv = changed ? StatsOf(car, preview, tune) : null;
        float sy2 = 150f * s + rows.Count * rowH + 30f * s;
        Panel(px, sy2, 620f * s, 226f * s, 0.7f);
        Ui.DrawStats(st, pv, px + 20f * s, sy2 + 4f * s, 580f * s);

        // what it changes on the test circuit
        var (lap, corner) = Estimate(car, equipped, tune, garageMap);
        (float lap, float corner)? after = changed ? Estimate(car, preview, tune, garageMap) : null;
        float ex = 60f * s;
        Panel(ex, 160f * s, 470f * s, 136f * s, 0.7f);
        Text($"Essai : {Maps.All[garageMap].Name}", ex + 20f * s, 190f * s, 20f * s, Color.White);
        static (string, Color) Delta(float now, float? then, string unit, bool lowerBetter)
        {
            if (then is not float t || MathF.Abs(t - now) <= 0.005f) return ("", Ui.Dim);
            bool better = (t < now) == lowerBetter;
            return ($"{Fixed(t - now, "+0.00;-0.00")} {unit}", better ? Rgba(0.4f, 1f, 0.55f, 1f) : Rgba(1f, 0.35f, 0.3f, 1f));
        }
        float brakeNow = st.Braking100M;
        float? brakeThen = pv?.Braking100M;
        (string label, string value, (string d, Color c) delta)[] lines =
        [
            ("Tour estimé", FmtTime(lap), Delta(lap, after?.lap, "s", true)),
            ("Freinage 100-0", $"{Fixed(brakeNow, "0.0")} m", Delta(brakeNow, brakeThen, "m", true)),
            ("Virage le plus serré", $"{Fixed(corner, "0")} km/h", Delta(corner, after?.corner, "km/h", false)),
        ];
        for (int k = 0; k < lines.Length; k++)
        {
            float y = 222f * s + k * 28f * s;
            Text(lines[k].label, ex + 20f * s, y, 18f * s, Ui.Dim);
            TextRight(lines[k].value, ex + 330f * s, y, 19f * s, Color.White);
            TextRight(lines[k].delta.d, ex + 450f * s, y, 18f * s, lines[k].delta.c);
        }
        Ui.Hint("Gauche / droite : choisir un niveau, un réglage ou une couleur   ·   Entrée : acheter / monter   ·   Échap : retour");

        if (action is not var (i, a)) return;
        int d = AdjustDir(a);
        if (a.Kind == ActionKind.Back)
        {
            Save();
            LeaveGarage();
            return;
        }
        switch (i)
        {
            case 0:
                garageCar = Wrap(car + d, 3);
                garageCursor = (int[])profile.Garage[garageCar].Equipped.Clone();
                break;
            case 1:
                save.Select(Wrap(save.Active + d, Profile.Loadouts));
                garageCursor = (int[])save.Equipped.Clone();
                Save();
                break;
            case 2:
                save.Loadouts[save.Active].Tune = Wrap(tune + d, Cars.Tunes.Length);
                Save();
                break;
            case var p when IsPart(p) && a.Kind == ActionKind.Adjust:
                p -= Part0;
                // a click on the price side of a changed part buys or fits it
                if (IsMouseButtonPressed(MouseButton.Left) && d == 1 && garageCursor[p] != equipped[p]) ApplyPart(p);
                else garageCursor[p] = Math.Clamp(garageCursor[p] + d, 0, Cars.MaxLevel);
                break;
            case 8:
                save.Color = PaintIndex(save.Color + d);
                Save();
                break;
            case 9: garageMap = Wrap(garageMap + d, Maps.Count); break;
            case 10 when Activated(a):
                if (profile.Car == car)
                {
                    Save();
                    LeaveGarage();
                }
                else
                {
                    profile.Car = car;
                    Save();
                    Say($"{spec.Name} sera votre voiture de course");
                }
                break;
            case 11 when Activated(a):
                Save();
                LeaveGarage();
                break;
        }
    }

    /// <summary>Back from the garage: to the championship table between two rounds, else the main menu.</summary>
    void LeaveGarage() => Go(champ is { Done: false } ? Screen.Championship : Screen.Main);

    /// <summary>Buys or fits the level under the cursor of part p (in the active loadout).</summary>
    void ApplyPart(int p)
    {
        var g = profile.Garage[garageCar];
        int c = garageCursor[p];
        if (c <= g.Levels[p])
        {
            var e = (int[])g.Equipped.Clone();
            e[p] = c;
            g.SetEquipped(e);
            Save();
            Say(c == 0 ? $"{Cars.PartNames[p]} : pièce d'origine remontée" : $"{Cars.PartNames[p]} niv. {c} monté");
        }
        else if (c == g.Levels[p] + 1)
        {
            int price = Cars.PartPrices[p][c - 1];
            if (profile.Money >= price)
            {
                profile.Money -= price;
                g.Levels[p] = c;
                var e = (int[])g.Equipped.Clone();
                e[p] = c;
                g.SetEquipped(e);
                Save();
                audio.Play(new Sfx.Cash());
                Say($"{Cars.PartNames[p]} niv. {c} acheté : -{FmtMoney(price)}");
            }
            else Say($"Pas assez d'argent : il manque {FmtMoney(price - profile.Money)}");
        }
        else Say($"Achetez d'abord le niveau {g.Levels[p] + 1}");
    }

    static string Pct(float v) => $"{AiDriver.RoundAway(v * 100f).ToString(Inv)} %";

    void SettingsMenu(Nav nav)
    {
        float s = Ui.Scale();
        int page = settingsPage;
        if (inSettings) Rect(0f, 0f, GetScreenWidth(), GetScreenHeight(), Rgba(0f, 0f, 0f, 0.6f));
        Ui.Title("Paramètres", page == 0 ? "Graphismes, son, conduite, volant et touches" : SettingsPages[page - 1]);
        var st = profile.Settings;
        static string Yes(bool b) => b ? "Oui" : "Non";
        List<Row> rows;
        switch (page)
        {
            case 0:
                rows = [.. SettingsPages.Select(Row.Button), Row.Button("Retour")];
                break;
            case 1:
            {
                var (rw, rh) = Settings.Resolutions[st.Resolution];
                rows =
                [
                    Row.Val("Qualité graphique", QualityNames[st.Quality]),
                    Row.Val("Résolution (fenêtre)", $"{rw} × {rh}"),
                    Row.Val("Plein écran", Yes(st.Fullscreen)),
                    Row.Val("Champ de vision", $"{AiDriver.RoundAway(st.Fov).ToString(Inv)}°"),
                    Row.Val("Distance d'affichage", ViewDistances[st.ViewDistance]),
                    Row.Val("Afficher les i/s", Yes(st.ShowFps)),
                    Row.Button("Retour"),
                ];
                break;
            }
            case 2:
                rows = [Row.Val("Volume général", Pct(st.MasterVolume)), Row.Val("Volume moteur", Pct(st.EngineVolume)), Row.Val("Volume effets", Pct(st.EffectsVolume)), Row.Button("Retour")];
                break;
            case 3:
            {
                string steer = (int)AiDriver.RoundAway(st.SteerSensitivity * 4f) switch { 0 => "Très douce", 1 => "Douce", 2 => "Normale", 3 => "Vive", _ => "Très vive" };
                rows =
                [
                    Row.Val("Direction à haute vitesse", steer),
                    Row.Val("Aide au contre-braquage", Pct(st.Assist)),
                    Row.Val("Sensibilité du stick", Pct(st.PadSensitivity)),
                    Row.Val("Zone morte manette", Pct(st.Deadzone)),
                    Row.Button("Retour"),
                ];
                break;
            }
            case 4:
                rows =
                [
                    Row.Val("Volant", st.Wheel ? "Oui (axes bruts)" : "Non (manette)"),
                    Row.Val("Axe de direction", Controls.Axes[st.WheelAxis].label),
                    Row.Val("Axe d'accélérateur", Controls.Axes[st.ThrottleAxis].label),
                    Row.Val("Axe de frein", Controls.Axes[st.BrakeAxis].label),
                    Row.Val("Pédales inversées", Yes(st.PedalsInverted)),
                    Row.Val("Braquage complet à", $"{Pct(st.WheelRange)} du volant"),
                    Row.Val("Vibrations / retour de force", Pct(st.Rumble)),
                    Row.Button("Retour"),
                ];
                break;
            case KeysPage or PadPage:
            {
                bool pad = page == PadPage;
                var map = pad ? st.PadButtons : st.Keys;
                int slots = pad ? Controls.MaxButtons : Controls.MaxKeys;
                rows = [];
                for (int a = 0; a < Controls.Actions.Length; a++)
                {
                    var (id, label) = Controls.Actions[a];
                    var keys = map.TryGetValue(id, out var l) ? l : [];
                    string value = binding?.action == a
                        ? (pad ? "Appuyez sur un bouton... (Échap : annuler)" : "Appuyez sur une touche...")
                        : string.Join("  ", Enumerable.Range(0, slots).Select(k =>
                        {
                            string name = k < keys.Count ? (pad ? Controls.ButtonLabel(keys[k]) : Controls.KeyLabel(keys[k])) : "—";
                            return menu.Sel == a && k == bindSlot ? $"[{name}]" : name;
                        }));
                    rows.Add(Row.Val(label, value));
                }
                rows.Add(Row.Button(pad ? "Boutons par défaut" : "Touches par défaut"));
                rows.Add(Row.Button("Retour"));
                break;
            }
            default:
            {
                string name = editing == Field.Name ? $"{profile.Name}_" : profile.Name;
                rows = [Row.Button($"Nom du pilote : {name}"), Row.Button("Retour")];
                break;
            }
        }
        int last = rows.Count - 1;

        // keys and buttons pages: Entrée waits for a key (or button), Suppr clears
        // the slot (X too on the buttons page), ←/→ pick the slot
        if (page is KeysPage or PadPage)
        {
            bool pad = page == PadPage;
            if (binding is var (ba, bs))
            {
                string? pressed = pad ? Controls.PressedButtonName() : Controls.PressedKeyName();
                if (IsKeyPressed(KeyboardKey.Escape)) binding = null;
                else if (pressed is { } name)
                {
                    Bind(pad, ba, bs, name);
                    binding = null;
                }
                nav = default;
            }
            else if (menu.Sel < Controls.Actions.Length)
            {
                if (nav.Ok)
                {
                    binding = (menu.Sel, bindSlot);
                    nav.Ok = false;
                }
                if (IsKeyPressed(KeyboardKey.Delete) || (pad && Controls.PressedButtonName() == "West"))
                {
                    var map = pad ? st.PadButtons : st.Keys;
                    if (map.TryGetValue(Controls.Actions[menu.Sel].id, out var list) && bindSlot < list.Count) list.RemoveAt(bindSlot);
                    controls.SetBindings(st);
                    Save();
                }
            }
        }

        var action = menu.Run(rows, 60f * s, 180f * s, 720f * s, nav);
        string[] help = page switch
        {
            1 => ["Qualité : densité du décor et lissage (la qualité de l'antialiasing s'applique au prochain lancement).", "Distance d'affichage : brouillard et décor lointain ; plus courte, plus fluide."],
            3 => ["Direction : à quel point elle reste vive à haute vitesse (progressive).", "Aide : contre-braque un peu pour vous quand l'arrière glisse.", "Stick : 50 % = linéaire ; moins = plus doux au centre ; plus = plus vif."],
            KeysPage => ["Entrée : changer la touche choisie   ·   ← → : choisir l'emplacement   ·   Suppr : effacer", "Échap met toujours en pause. Une touche déjà utilisée est retirée de l'autre action.", "Manette : voir « Boutons de la manette »."],
            PadPage => ["A / Entrée : changer le bouton choisi   ·   ← → : choisir l'emplacement   ·   X / Suppr : effacer", "LT et RT dosent l'accélérateur et le frein. Sans bouton, la direction suit le stick gauche (ou le volant).", "Menus : croix directionnelle, A valider, B retour, Start valider (fixes)."],
            _ => [],
        };
        for (int k = 0; k < help.Length; k++) Text(help[k], 60f * s, 720f * s + k * 24f * s, 17f * s, Ui.Dim);
        if (page == 4)
        {
            // live values, to find which axis is which
            var ax = controls.AxisValues;
            var raw = ax.Select((v, k) => $"{k + 1}: {Fixed(v, "+0.00;-0.00")}");
            string[] lines =
            [
                $"Axes lus maintenant   {string.Join("   ", raw)}",
                $"Direction {Fixed(Controls.WheelSteer(ax[st.WheelAxis], st.WheelRange), "+0.00;-0.00")}   ·   Accélérateur {Fixed(Controls.Pedal(ax[st.ThrottleAxis], st.PedalsInverted) * 100f, "0")} %   ·   Frein {Fixed(Controls.Pedal(ax[st.BrakeAxis], st.PedalsInverted) * 100f, "0")} %",
                controls.HasRumble ? "Vibrations : manette compatible détectée (chocs, vibreurs, glisse)." : "Vibrations : aucune manette compatible détectée.",
                "Un pédalier qui affiche 100 % au repos se règle avec « Pédales inversées ».",
            ];
            for (int k = 0; k < lines.Length; k++) Text(lines[k], 60f * s, 580f * s + k * 26f * s, 17f * s, k == 0 ? Color.White : Ui.Dim);
        }

        if (action is not var (i, act)) return;
        bool back = act.Kind == ActionKind.Back || (i == last && Activated(act));
        if (page == 0)
        {
            if (back)
            {
                Save();
                if (inSettings)
                {
                    // back to the pause menu
                    inSettings = false;
                    pauseMenu = new Menu { Sel = 2 };
                    menu = new Menu();
                }
                else Go(Screen.Main);
            }
            else if (Activated(act))
            {
                settingsPage = i + 1;
                menu = new Menu();
            }
            return;
        }
        if (back)
        {
            Save();
            binding = null;
            settingsPage = 0;
            menu = new Menu { Sel = page - 1 };
            return;
        }
        int d = AdjustDir(act);
        int axes = Controls.Axes.Length;
        switch (page, i)
        {
            case (1, 0):
                st.Quality = Math.Clamp(st.Quality + d, 0, 2);
                demo.Dispose();
                demo = new Race(DemoSetup(demoMap, st.Quality)) { Clock = 0f };
                break;
            case (1, 1):
                st.Resolution = Math.Clamp(st.Resolution + d, 0, Settings.Resolutions.Length - 1);
                ApplyWindow();
                break;
            case (1, 2):
                st.Fullscreen = !st.Fullscreen;
                ApplyWindow();
                break;
            case (1, 3): st.Fov = Math.Clamp(st.Fov + d * 5f, 45f, 90f); break;
            case (1, 4): st.ViewDistance = Math.Clamp(st.ViewDistance + d, 0, 2); break;
            case (1, 5): st.ShowFps = !st.ShowFps; break;
            case (2, 0): st.MasterVolume = Math.Clamp(st.MasterVolume + d * 0.1f, 0f, 1f); break;
            case (2, 1): st.EngineVolume = Math.Clamp(st.EngineVolume + d * 0.1f, 0f, 1f); break;
            case (2, 2): st.EffectsVolume = Math.Clamp(st.EffectsVolume + d * 0.1f, 0f, 1f); break;
            case (3, 0): st.SteerSensitivity = Math.Clamp(st.SteerSensitivity + d * 0.25f, 0f, 1f); break;
            case (3, 1): st.Assist = Math.Clamp(st.Assist + d * 0.25f, 0f, 1f); break;
            case (3, 2): st.PadSensitivity = Math.Clamp(st.PadSensitivity + d * 0.1f, 0f, 1f); break;
            case (3, 3): st.Deadzone = Math.Clamp(st.Deadzone + d * 0.02f, 0f, 0.4f); break;
            case (4, 0): st.Wheel = !st.Wheel; break;
            case (4, 1): st.WheelAxis = Wrap(st.WheelAxis + d, axes); break;
            case (4, 2): st.ThrottleAxis = Wrap(st.ThrottleAxis + d, axes); break;
            case (4, 3): st.BrakeAxis = Wrap(st.BrakeAxis + d, axes); break;
            case (4, 4): st.PedalsInverted = !st.PedalsInverted; break;
            case (4, 5): st.WheelRange = Math.Clamp(st.WheelRange + d * 0.05f, 0.2f, 1f); break;
            case (4, 6): st.Rumble = Math.Clamp(st.Rumble + d * 0.1f, 0f, 1f); break;
            case (KeysPage or PadPage, var k) when k < Controls.Actions.Length:
                // ←/→ (or a click on either side) moves between the slots
                bindSlot = Math.Clamp(bindSlot + d, 0, (page == PadPage ? Controls.MaxButtons : Controls.MaxKeys) - 1);
                return;
            case (KeysPage, var k) when k == Controls.Actions.Length:
                st.Keys = Controls.DefaultKeys();
                controls.SetBindings(st);
                Say("Touches par défaut rétablies");
                break;
            case (PadPage, var k) when k == Controls.Actions.Length:
                st.PadButtons = Controls.DefaultButtons();
                controls.SetBindings(st);
                Say("Boutons par défaut rétablis");
                break;
            case (ProfilePage, 0) when Activated(act): editing = Field.Name; break;
        }
        audio.SetVolumes(st.MasterVolume, st.EngineVolume, st.EffectsVolume);
        // opened from the pause menu: the race takes the new view at once
        if (race is not null)
        {
            race.Fov = st.Fov;
            race.World.View = World.ViewDistances[Math.Clamp(st.ViewDistance, 0, 2)];
        }
        Save();
    }

    /// <summary>Puts key (or gamepad button, pad) name in slot of action; it leaves any
    /// other action that had it.</summary>
    void Bind(bool pad, int action, int slot, string name)
    {
        var keys = pad ? profile.Settings.PadButtons : profile.Settings.Keys;
        string? takenFrom = null;
        for (int k = 0; k < Controls.Actions.Length; k++)
        {
            var (id, label) = Controls.Actions[k];
            if (keys.TryGetValue(id, out var list) && list.IndexOf(name) is var pos and >= 0)
            {
                list.RemoveAt(pos);
                if (k != action) takenFrom = label;
            }
        }
        string aid = Controls.Actions[action].id;
        if (!keys.TryGetValue(aid, out var mine)) keys[aid] = mine = [];
        if (slot < mine.Count) mine[slot] = name;
        else mine.Add(name);
        controls.SetBindings(profile.Settings);
        Save();
        if (takenFrom is not null) Say(pad ? $"{Controls.ButtonLabel(name)} retiré de « {takenFrom} »" : $"{Controls.KeyLabel(name)} retirée de « {takenFrom} »");
    }

    /// <summary>Window size and fullscreen from the settings.</summary>
    void ApplyWindow()
    {
        var st = profile.Settings;
        if (st.Fullscreen != IsWindowFullscreen()) ToggleFullscreen();
        if (!st.Fullscreen)
        {
            var (w, h) = Settings.Resolutions[st.Resolution];
            SetWindowSize(w, h);
        }
    }

    void EditText()
    {
        var field = editing!.Value;
        string target = field == Field.Name ? profile.Name : profile.LastHost;
        int max = field == Field.Name ? 16 : 60;
        var sb = new StringBuilder(target);
        int ch;
        while ((ch = GetCharPressed()) != 0)
        {
            if (!Rune.IsValid(ch)) continue;
            var r = new Rune(ch);
            if (!Rune.IsControl(r) && sb.ToString().EnumerateRunes().Count() < max) sb.Append(r.ToString());
        }
        if (IsKeyPressed(KeyboardKey.Backspace) && sb.Length > 0)
        {
            // remove the last character, not half of a surrogate pair
            var runes = sb.ToString().EnumerateRunes().ToList();
            runes.RemoveAt(runes.Count - 1);
            sb.Clear();
            foreach (var r in runes) sb.Append(r.ToString());
        }
        if (field == Field.Name) profile.Name = sb.ToString();
        else profile.LastHost = sb.ToString();
        if (IsKeyPressed(KeyboardKey.Enter) || IsKeyPressed(KeyboardKey.KpEnter) || IsKeyPressed(KeyboardKey.Escape) || IsMouseButtonPressed(MouseButton.Left))
        {
            if (field == Field.Name) profile.Name = Profile.CleanName(profile.Name);
            else profile.LastHost = profile.LastHost.Trim();
            Save();
            editing = null;
        }
    }

    // ================================================================ online

    void Multi(Nav nav)
    {
        float s = Ui.Scale();
        Ui.Title("Multijoueur", "En ligne par WebSocket : un joueur héberge, les autres rejoignent");
        string name = editing == Field.Name ? $"{profile.Name}_" : profile.Name;
        string host = editing == Field.Host ? $"{profile.LastHost}_" : profile.LastHost;
        var games = finder?.Games.ToList() ?? [];
        var rows = new List<Row>
        {
            Row.Button($"Nom du pilote : {name}"),
            Row.Button("Héberger une partie"),
            Row.Button($"Adresse de l'hôte : {host}"),
            Row.Button("Rejoindre cette adresse"),
        };
        foreach (var g in games)
        {
            string state = g.Racing ? "course en cours" : "au salon";
            rows.Add(Row.Button($"{g.Name} · {Maps.All[Math.Clamp(g.Map, 0, Maps.Count - 1)].Name} · {g.Players}/6 · {state}").Disabled(g.Racing || g.Version != Net.Version));
        }
        rows.Add(Row.Button("Retour"));
        int backRow = rows.Count - 1;
        var action = menu.Run(rows, 60f * s, 180f * s, 720f * s, nav);
        string ip = lanIp ?? "inconnue";
        float ly = 180f * s + rows.Count * 46f * s + 24f * s;
        List<string> lines =
        [
            games.Count == 0 ? "Recherche de parties sur le réseau local..." : $"{games.Count} partie(s) trouvée(s) sur le réseau local : choisissez-en une pour la rejoindre",
            $"Votre adresse sur le réseau local : {ip}   (port {Net.Port})",
            "Pour jouer par Internet, l'hôte doit ouvrir ce port (TCP) sur sa box.",
            $"Voiture : {Cars.Specs[profile.Car].Name} (changez-la au garage)",
            "Jusqu'à 6 joueurs ; les versions Rust et C# du jeu peuvent jouer ensemble.",
        ];
        if (OperatingSystem.IsWindows()) lines.Add(WindowsFirewall);
        for (int k = 0; k < lines.Count; k++) Text(lines[k], 60f * s, ly + k * 28f * s, 19f * s, k == 0 ? Ui.Accent : k == 1 ? Color.White : Ui.Dim);

        if (action is not var (i, a)) return;
        if (a.Kind == ActionKind.Back || (i == backRow && Activated(a))) { Go(Screen.Main); return; }
        if (!Activated(a)) return;
        switch (i)
        {
            case 0: editing = Field.Name; break;
            case 2: editing = Field.Host; break;
            case 1:
                try
                {
                    var me = new PlayerInfo(0, profile.Name, profile.Car, profile.Garage[profile.Car].Color);
                    var h = new Host(me, lobbyMap, lobbyLaps, Net.Port) { Opts = lobbyOpts };
                    lobbyPlayers = h.Players();
                    net = h;
                    Go(Screen.Lobby);
                }
                catch (InvalidOperationException e) { Say($"Impossible d'héberger : {e.Message}"); }
                break;
            case 3: Join(profile.LastHost); break;
            case var k when k >= 4 && k - 4 < games.Count:
                profile.LastHost = games[k - 4].Addr;
                Join(profile.LastHost);
                break;
        }
    }

    /// <summary>Starts joining addr: the connection comes up in the background, the lobby shows "Connexion...".</summary>
    void Join(string addr)
    {
        int car = profile.Car;
        net?.Close();
        net = Client.Connect(addr, profile.Name, car, profile.Garage[car].Color);
        Save();
        reconnect = null;
        lobbyPlayers = [];
        Go(Screen.Lobby);
    }

    /// <summary>Green, yellow or red for a round trip in seconds.</summary>
    static Color PingColor(float rtt) => rtt < 0.08f ? new Color(120, 220, 120, 255) : rtt < 0.16f ? new Color(240, 200, 80, 255) : new Color(240, 90, 80, 255);

    void LeaveOnline(string? why)
    {
        net?.Close();
        net = null;
        race?.Dispose();
        race = null;
        paused = false;
        inSettings = false;
        reconnect = null;
        silentSeen.Clear();
        Go(Screen.Multi);
        if (why is not null) Say(why);
    }

    static int TraceOf(Layout l) => Math.Max(Array.FindIndex(Traces, t => t.reverse == l.Reverse && t.alt == l.Alt), 0);

    void Lobby(Nav nav)
    {
        float s = Ui.Scale();
        bool isHost = net is Host;
        Ui.Title("Salon en ligne", isHost ? "Vous hébergez : choisissez le circuit et les options, puis lancez" : "En attente du lancement par l'hôte");
        var o = lobbyOpts;
        int trace = TraceOf(o.Layout);
        string width = Widths[Math.Clamp(o.Layout.Width, -1, 1) + 1];
        string weather = Race.Weathers[Math.Min(o.Weather, 3)];
        Row[] rows = isHost
            ?
            [
                Row.Val("Circuit", Maps.All[lobbyMap].Name),
                Row.Val("Tracé", Traces[trace].label),
                Row.Val("Largeur", width),
                Row.Val("Météo", weather),
                Row.Val("Collisions", o.Collisions ? "Oui" : "Non"),
                Row.Val("Tours", lobbyLaps.ToString()),
                Row.Button("Lancer la course"),
                Row.Button("Fermer la partie"),
            ]
            : [Row.Button(reconnect is not null ? "Ne plus attendre" : "Quitter le salon")];
        var action = menu.Run(rows, 60f * s, 160f * s, 520f * s, nav);
        // players
        float top = isHost ? 600f * s : 400f * s;
        Panel(60f * s, top, 520f * s, 40f * s + 34f * s * Math.Max(lobbyPlayers.Count, 1), 0.7f);
        Text($"Joueurs ({lobbyPlayers.Count}/6)", 80f * s, top + 30f * s, 20f * s, Ui.Accent);
        for (int k = 0; k < lobbyPlayers.Count; k++)
        {
            var p = lobbyPlayers[k];
            float y = top + 64f * s + k * 34f * s;
            Rect(80f * s, y - 16f * s, 8f * s, 20f * s, PaintColor(PaintIndex(p.Color)));
            bool mine = net?.MyId == p.Id;
            Text($"{p.Name}{(p.Id == 0 ? "  (hôte)" : "")}", 100f * s, y, 19f * s, mine ? Color.White : Ui.Dim);
            TextRight(Cars.Specs[Math.Clamp(p.Car, 0, 2)].Name, 560f * s, y, 17f * s, Ui.Dim);
            // the host sees each player's round trip
            if (net is Host hp && hp.PeerRtt(p.Id) is float rtt)
                TextRight($"{Fixed(rtt * 1000f, "0")} ms", 440f * s, y, 17f * s, PingColor(rtt));
        }
        if (lobbyPlayers.Count == 0)
        {
            string msg = reconnect is { } rc ? $"Hôte injoignable, nouvel essai ({rc.Tries}) vers {rc.Addr}..." : $"Connexion à {profile.LastHost}...";
            Text(msg, 80f * s, top + 64f * s, 19f * s, Ui.Dim);
        }
        if (net is Client client)
        {
            if (client.Rtt is float myRtt) Text($"Ping vers l'hôte : {Fixed(myRtt * 1000f, "0")} ms", 60f * s, 250f * s, 19f * s, PingColor(myRtt));
            Text($"{o.Layout.Label()} · {width} · {weather} · {lobbyLaps} tours · collisions {(o.Collisions ? "oui" : "non")}", 60f * s, 290f * s, 19f * s, Color.White);
        }
        float w = GetScreenWidth();
        float pw = Math.Clamp(w - 700f * s, 300f * s, 620f * s);
        Ui.DrawMapPreview(lobbyMap, o.Layout, w - pw - 40f * s, 110f * s, pw, 460f * s, profile.Record(MyRecordKey(lobbyMap, o.Layout)));
        if (isHost)
        {
            Text($"Les autres joueurs rejoignent avec l'adresse : {lanIp ?? "?"} (ou la liste du réseau local)", 60f * s, 560f * s, 18f * s, Color.White);
            if (OperatingSystem.IsWindows()) Text(WindowsFirewall, 60f * s, 586f * s, 17f * s, Ui.Dim);
        }

        if (action is not var (i, a)) return;
        int d = AdjustDir(a);
        if (a.Kind == ActionKind.Back) { LeaveOnline(null); return; }
        if (net is not Host host)
        {
            if (i == 0 && Activated(a)) LeaveOnline(null);
            return;
        }
        var layout = lobbyOpts.Layout;
        switch (i)
        {
            case 0: lobbyMap = Wrap(lobbyMap + d, Maps.Count); break;
            case 1:
            {
                int k = Wrap(trace + d, Traces.Length);
                layout.Reverse = Traces[k].reverse;
                layout.Alt = Traces[k].alt;
                lobbyOpts = lobbyOpts with { Layout = layout };
                break;
            }
            case 2:
                layout.Width = Math.Clamp(layout.Width + d, -1, 1);
                lobbyOpts = lobbyOpts with { Layout = layout };
                break;
            case 3: lobbyOpts = lobbyOpts with { Weather = Wrap(lobbyOpts.Weather + d, Race.Weathers.Length) }; break;
            case 4: lobbyOpts = lobbyOpts with { Collisions = !lobbyOpts.Collisions }; break;
            case 5: lobbyLaps = Math.Clamp(lobbyLaps + d, 1, 10); break;
            case 6 when Activated(a):
                host.Map = lobbyMap;
                host.Laps = lobbyLaps;
                host.Opts = lobbyOpts;
                host.StartRace();
                StartOnline(host.Players(), lobbyMap, lobbyLaps, lobbyOpts);
                return;
            case 7 when Activated(a):
                LeaveOnline(null);
                return;
        }
        host.Map = lobbyMap;
        host.Laps = lobbyLaps;
        host.Opts = lobbyOpts;
        host.SendLobby();
        lobbyPlayers = host.Players();
    }

    string NameOf(byte id) => lobbyPlayers.Find(p => p.Id == id)?.Name ?? "Un joueur";

    static NetOptions Sanitized(NetOptions o)
    {
        var l = o.Layout;
        l.Sanitize();
        return o with { Layout = l };
    }

    void PollNet(float dt)
    {
        if (net is null) return;
        var events = net.Poll();
        byte? myId = net.MyId;
        bool isHost = net is Host;
        foreach (var ev in events)
        {
            switch (ev)
            {
                case NetEvent.Lobby l:
                    lobbyPlayers = l.Players;
                    if (!isHost)
                    {
                        lobbyMap = Math.Clamp(l.Map, 0, Maps.Count - 1);
                        lobbyLaps = Math.Clamp(l.Laps, 1, 10);
                        lobbyOpts = Sanitized(l.Opts);
                        // the host is back in the lobby: its race is over, this one too
                        if (screen == Screen.Race && race is { Mode: Mode.Online })
                        {
                            FinishRace();
                            Say("L'hôte a clos la course");
                            return;
                        }
                    }
                    break;
                case NetEvent.Joined j:
                    if (j.Id == myId && !isHost)
                    {
                        Say(reconnect is not null ? "De retour au salon" : "Connecté au salon");
                        reconnect = null;
                    }
                    break;
                case NetEvent.Start st:
                    // also from the race screen: a player still on the track (or waiting
                    // for the others) must not miss the next race
                    if (screen is Screen.Lobby or Screen.Results or Screen.Race or Screen.Replay)
                    {
                        lobbyMap = Math.Clamp(st.Map, 0, Maps.Count - 1);
                        lobbyLaps = Math.Clamp(st.Laps, 1, 10);
                        lobbyOpts = Sanitized(st.Opts);
                        prompt = null;
                        StartOnline(st.Players, lobbyMap, lobbyLaps, lobbyOpts);
                        // the start left the host half a round trip ago: same lights as the host
                        if (net is Client c && race is not null) race.Clock += c.OneWay;
                        return;
                    }
                    break;
                case NetEvent.State { Msg: var m }:
                    race?.ApplyRemote(m.Id, new NetState
                    {
                        Pos = new Vector2(m.X, m.Z), Vel = new Vector2(m.Vx, m.Vz), Heading = m.H, YawRate = m.Yaw,
                        Steer = m.Steer, Braking = m.Brake, Slide = m.Slide, Progress = m.Cp, Ts = m.Ts,
                    });
                    break;
                case NetEvent.Finish f:
                    race?.ConfirmFinish(f.Id, f.Time);
                    break;
                case NetEvent.Left l:
                {
                    string name = NameOf(l.Id);
                    silentSeen.Remove(l.Id);
                    bool racing = screen == Screen.Race && race is { Mode: Mode.Online, PlayerFinished: false };
                    race?.RemoteLeft(l.Id);
                    lobbyPlayers = lobbyPlayers.Where(p => p.Id != l.Id).ToList();
                    if (racing && l.Id != 0)
                    {
                        if (isHost)
                            Ask($"{name} a quitté la course", "Sa voiture s'arrête et il est classé dernier.",
                                ("Continuer la course", new PromptAct(PromptKind.Dismiss)), ("Retour au salon pour tout le monde", new PromptAct(PromptKind.ToLobby)));
                        else
                            Ask($"{name} a quitté la course", "Sa voiture s'arrête et il est classé dernier.",
                                ("Continuer la course", new PromptAct(PromptKind.Dismiss)), ("Abandonner et attendre les autres", new PromptAct(PromptKind.Abandon)));
                    }
                    else Say($"{name} a quitté la partie");
                    break;
                }
                case NetEvent.Rejected r:
                    reconnect = null;
                    LeaveOnline($"Refusé par l'hôte : {r.Reason}");
                    return;
                case NetEvent.Disconnected r:
                {
                    // the host is gone: wait for it (try again), or leave
                    string addr = profile.LastHost;
                    bool waiting = reconnect is not null;
                    net?.Close();
                    net = null;
                    race?.Dispose();
                    race = null;
                    paused = false;
                    inSettings = false;
                    // still away: the next try comes in a few seconds
                    if (waiting) return;
                    if (myId is null)
                    {
                        LeaveOnline(r.Reason);
                        return;
                    }
                    reconnect = new Reconnect { Addr = addr, Wait = 3f };
                    Go(Screen.Lobby);
                    lobbyPlayers = [];
                    Ask("Connexion à l'hôte perdue", r.Reason,
                        ("Attendre l'hôte (nouvel essai toutes les 3 s)", new PromptAct(PromptKind.Reconnect)), ("Retour au menu en ligne", new PromptAct(PromptKind.Leave)));
                    return;
                }
            }
        }
        // host: a player that stopped answering during the race
        if (net is Host h && screen == Screen.Race)
        {
            var quiet = h.Silent();
            silentSeen.RemoveWhere(id => !quiet.Exists(q => q.id == id));
            if (prompt is null && quiet.FindIndex(q => !silentSeen.Contains(q.id)) is var qi and >= 0)
            {
                var (id, secs) = quiet[qi];
                silentSeen.Add(id);
                Ask($"{NameOf(id)} ne répond plus",
                    $"Plus de nouvelles depuis {Fixed(secs, "0")} s. Il sera retiré après {Fixed(Net.Timeout, "0")} s sans réponse.",
                    ("Attendre", new PromptAct(PromptKind.Dismiss)), ("Continuer sans lui", new PromptAct(PromptKind.Kick, id)), ("Retour au salon pour tout le monde", new PromptAct(PromptKind.ToLobby)));
            }
        }
        // send our car 20 times a second
        if (net is not null && race is not null)
        {
            sendTimer += dt;
            if (sendTimer >= Net.SendEvery)
            {
                // keep the pace whatever the frame rate, without bursts after a slow frame
                sendTimer = MathF.Min(sendTimer - Net.SendEvery, Net.SendEvery);
                if (net.MyId is byte id && race.LocalState() is { } st)
                    net.Send(new Msg.State(id, st.Pos.X, st.Pos.Y, st.Heading, st.Vel.X, st.Vel.Y, st.YawRate, st.Steer, st.Progress, st.Braking, st.Slide, st.Ts));
            }
        }
    }

    // ================================================================ race

    EntrantSetup Me(Driver driver)
    {
        int car = profile.Car;
        var c = profile.Garage[car];
        return new EntrantSetup(profile.Name, car, c.Color, (int[])c.Equipped.Clone(), driver, 0.95f, net?.MyId ?? 0, c.Tune(), 0);
    }

    /// <summary>The AI field of a race or a championship, each driver with its personality.</summary>
    List<EntrantSetup> Opponents(int count, int difficulty)
    {
        var (_, skill, level, _) = Difficulties[difficulty];
        int myPaint = profile.Garage[profile.Car].Color;
        var paints = Enumerable.Range(0, Cars.Paints.Length).Where(p => p != myPaint).ToList();
        var list = new List<EntrantSetup>();
        for (int k = 0; k < Math.Min(count, AiNames.Length); k++)
        {
            int paint = k < paints.Count ? paints[k] : k;
            var levels = Enumerable.Repeat(level, Cars.PartCount).ToArray();
            list.Add(new EntrantSetup(AiNames[k], (profile.Car + 1 + k) % 3, paint, levels, Driver.Ai, skill - 0.012f * (k % 3), 0, 0, AiStyles[k]));
        }
        return list;
    }

    void StartSolo()
    {
        if (solo.Kind == ChampionshipKind)
        {
            StartChampionship();
            return;
        }
        champ = null;
        var entrants = solo.Kind == RaceKind ? Opponents(solo.Opponents, solo.Difficulty) : [];
        // the player starts at the back of the grid
        entrants.Add(Me(Driver.Player));
        var opts = solo.Opts();
        // a timed race runs until the flag, whatever the laps
        int laps = opts.Minutes > 0 ? 999 : solo.Laps();
        string key = MyRecordKey(solo.Map, opts.Layout);
        // the record lap: the ghost of a time trial, the live gap of a race
        var ghost = solo.Kind == TrainingKind ? null : Ghost.Load(key);
        var setup = new RaceSetup { Map = solo.Map, Laps = laps, Mode = solo.Mode(), Entrants = entrants, Handling = profile.Settings.Handling(), Quality = profile.Settings.Quality, Opts = opts, Ghost = ghost };
        Begin(new Race(setup), key);
    }

    /// <summary>A new championship with the solo setup: same field for every round.</summary>
    void StartChampionship()
    {
        var entrants = Opponents(solo.Opponents, solo.Difficulty);
        entrants.Add(Me(Driver.Player));
        var table = entrants.Select(e => new ChampRow { Name = e.Name, Car = e.Car, Paint = e.Paint, Mine = e.Driver == Driver.Player }).ToList();
        var opts = solo.Opts() with { Minutes = 0 };
        champ = new Championship { Rounds = ChampRounds(solo.Rounds, solo.Layout()), Table = table, Entrants = entrants, Difficulty = solo.Difficulty, Laps = solo.Laps(), Opts = opts };
        ChampRound();
    }

    /// <summary>Starts the championship's next round (or the current one again).</summary>
    void ChampRound()
    {
        var me = Me(Driver.Player);
        if (champ is not { } c || c.Done) return;
        var (map, layout) = c.Rounds[c.Round];
        c.Live = true;
        // the player may have changed the car's parts in the garage between rounds
        var entrants = c.Entrants.Select(e => e.Driver == Driver.Player ? e with { Levels = me.Levels, Tune = me.Tune, Paint = me.Paint } : e).ToList();
        var opts = c.Opts with { Layout = layout };
        string key = Profile.RecordKey(Layout.TrackKey(map, layout), me.Car, me.Levels, me.Tune);
        var setup = new RaceSetup { Map = map, Laps = c.Laps, Mode = Mode.Race, Entrants = entrants, Handling = profile.Settings.Handling(), Quality = profile.Settings.Quality, Opts = opts, Ghost = Ghost.Load(key) };
        Begin(new Race(setup), key);
    }

    void StartOnline(List<PlayerInfo> players, int map, int laps, NetOptions o)
    {
        byte? myId = net?.MyId;
        var entrants = players.Select(p => p.Id == myId
            ? Me(Driver.Player)
            : new EntrantSetup(p.Name, Math.Clamp(p.Car, 0, 2), PaintIndex(p.Color), new int[Cars.PartCount], Driver.Remote, 0f, p.Id)).ToList();
        // assists are the player's own business; the rest is the host's choice
        var assists = solo.Opts();
        var opts = new RaceOptions
        {
            Layout = o.Layout,
            Weather = Math.Min(o.Weather, Race.Weathers.Length - 1),
            Rolling = false,
            Collisions = o.Collisions,
            Minutes = 0,
            Markers = assists.Markers,
            Abs = assists.Abs,
            Tc = assists.Tc,
            Ghost = false,
        };
        string key = MyRecordKey(map, o.Layout);
        var setup = new RaceSetup { Map = map, Laps = laps, Mode = Mode.Online, Entrants = entrants, Handling = profile.Settings.Handling(), Quality = profile.Settings.Quality, Opts = opts, Ghost = Ghost.Load(key) };
        champ = null;
        Begin(new Race(setup), key);
    }

    void Begin(Race r, string key)
    {
        race?.Dispose();
        finished?.Dispose();
        finished = null;
        r.Fov = profile.Settings.Fov;
        r.World.View = World.ViewDistances[Math.Clamp(profile.Settings.ViewDistance, 0, 2)];
        string First(string id) => profile.Settings.Keys.TryGetValue(id, out var l) && l.Count > 0 ? Controls.KeyLabel(l[0]) : "—";
        r.KeyHints = (First("camera"), First("respawn"));
        race = r;
        recordKey = key;
        hud = new Hud();
        paused = false;
        inSettings = false;
        finishWait = 0f;
        lapRecord = false;
        knock = 0f;
        outcome = null;
        boardRank = null;
        Go(Screen.Race);
    }

    void RaceFrame(float dt, Nav nav)
    {
        var keys = controls.RaceKeys();
        bool online = net is not null;
        if (race is not { } r)
        {
            Go(Screen.Main);
            return;
        }
        // Échap in the settings or in a question closes those, not the pause
        if (keys.Pause && !inSettings && prompt is null)
        {
            paused = !paused;
            pauseMenu = new Menu();
        }
        if (!paused && prompt is null)
        {
            if (keys.Camera) r.CamMode = (r.CamMode + 1) % Race.CameraNames.Length;
            if (keys.Respawn && r.Started && r.Player is int pl) r.Respawn(pl);
        }
        var input = paused ? new Input { Brake = 1f } : controls.Drive();
        if (Autopilot is not null && r.Player is int ap)
        {
            var e = r.Entrants[ap];
            float grip = AiDriver.RoadGrip(e.Car.P, r.World.Map.Road);
            input = Autopilot.Drive(r.World.Track, e.Car, e.Tp, grip, [], dt);
        }
        // offline races stop while paused; online the world keeps going
        if (!paused || online) r.Update(dt, input);
        else r.Events.Clear();

        // records (and their ghost), sounds, network finish
        bool record = false;
        int? me = r.Player;
        foreach (var ev in r.Events.ToList())
        {
            switch (ev)
            {
                case RaceEvent.Light: audio.Play(new Sfx.Beep(false)); break;
                case RaceEvent.Go: audio.Play(new Sfx.Beep(true)); break;
                case RaceEvent.Hit h:
                    audio.Play(new Sfx.Hit(h.Strength));
                    knock = MathF.Max(knock, h.Strength);
                    break;
                case RaceEvent.Lap l when l.Entrant == me && Autopilot is null:
                    if (profile.OfferRecord(recordKey, l.Time))
                    {
                        record = true;
                        lapRecord = true;
                        if (r.Completed is { } g && MathF.Abs(g.Lap - l.Time) < 0.01f && g.Save(recordKey) is { } err)
                            message = ($"Fantôme non enregistré : {err}", 0f);
                        if (profile.Save() is { } e) message = ($"Sauvegarde impossible : {e}", 0f);
                    }
                    break;
                case RaceEvent.Finish f when f.Entrant == me:
                    audio.Play(new Sfx.Cash());
                    if (net?.MyId is byte id) net.Send(new Msg.Finish(id, f.Time));
                    break;
            }
        }
        r.Completed = null;
        hud.OnEvents(r, dt, record);

        // engine sound and vibration of the player's car
        if (r.Player is int p)
        {
            var e = r.Entrants[p];
            var (_, rpm) = Race.GearAndRpm(e.Car.Speed * 3.6f, e.TopKmh, e.Car.Wheelspin);
            float skid = MathF.Min(Math.Clamp((e.Car.RearSlide - 1.5f) / 5f, 0f, 1f) + MathF.Min(e.Car.Wheelspin, 1f) * 0.6f, 1f);
            if (e.OffRoad || r.World.Map.Road.Loose > 0.5f) skid *= 0.3f;
            float idle = r.Started ? rpm : 0.15f + e.Input.Throttle * 0.3f;
            audio.SetCar(!paused || online, idle, r.Started ? e.Input.Throttle : 0.2f, skid);
            knock = MathF.Max(knock - dt * 2.5f, 0f);
            float k = profile.Settings.Rumble;
            if (paused || Autopilot is not null || k <= 0f) controls.SetRumble(0f, 0f);
            else
            {
                float rough = e.OffRoad && e.Car.Speed > 3f ? 0.25f + MathF.Min(e.Car.Speed / 40f, 0.25f) : 0f;
                float slide = Math.Clamp((e.Car.RearSlide - 2f) / 8f, 0f, 1f) * 0.35f + MathF.Min(e.Car.Wheelspin, 1f) * 0.2f;
                controls.SetRumble(MathF.Min((knock + rough) * k, 1f), MathF.Min((slide + rough * 0.5f) * k, 1f));
            }
        }

        r.Draw(glows, sprite);
        hud.Draw(r, profile.Record(recordKey), profile.Settings.ShowFps);

        // end of the race: results when everybody is in, or on demand
        if (r.PlayerFinished)
        {
            finishWait += dt;
            bool everyone = r.AllFinished;
            bool timeout = finishWait > (online ? 30f : 45f);
            bool skip = finishWait > 1f && prompt is null && (IsKeyPressed(KeyboardKey.Enter) || IsKeyPressed(KeyboardKey.KpEnter));
            if ((everyone && finishWait > 2.5f) || timeout || skip)
            {
                FinishRace();
                return;
            }
        }
        if (paused)
        {
            if (inSettings) SettingsMenu(nav);
            else PauseOverlay(online, nav);
        }
    }

    void PauseOverlay(bool online, Nav nav)
    {
        float s = Ui.Scale(), sw = GetScreenWidth();
        Rect(0f, 0f, sw, GetScreenHeight(), Rgba(0f, 0f, 0f, 0.55f));
        TextCenter("PAUSE", sw * 0.5f, 230f * s, 64f * s, Color.White);
        if (online) TextCenter("En ligne, la course continue pendant la pause", sw * 0.5f, 268f * s, 18f * s, Ui.Dim);
        bool training = race is { Mode: Mode.Training };
        bool inChamp = champ is { Live: true };
        string quit = online ? "Quitter la partie" : training ? "Quitter l'entraînement" : inChamp ? "Abandonner le championnat" : "Abandonner";
        Row[] rows = [Row.Button("Reprendre"), Row.Button("Recommencer").Disabled(online), Row.Button("Paramètres"), Row.Button(quit)];
        // Échap is read by RaceKeys to close the pause, not as "back" here
        nav.Back = false;
        float w = 420f * s;
        if (pauseMenu.Run(rows, (sw - w) * 0.5f, 320f * s, w, nav) is not var (i, a) || !Activated(a)) return;
        switch (i)
        {
            case 0: paused = false; break;
            case 1:
                paused = false;
                if (inChamp) ChampRound();
                else if (race is { Mode: not Mode.Online }) StartSolo();
                break;
            case 2:
                // the settings over the paused race; Échap comes back here
                inSettings = true;
                settingsPage = 0;
                binding = null;
                menu = new Menu();
                break;
            case 3:
                if (online) LeaveOnline(null);
                else
                {
                    if (inChamp)
                    {
                        champ = null;
                        Say("Championnat abandonné");
                    }
                    race?.Dispose();
                    race = null;
                    paused = false;
                    Go(Screen.Solo);
                }
                break;
        }
    }

    /// <summary>Ranks everybody, pays the prize, fills the leaderboard and the
    /// championship table, and opens the results screen.</summary>
    void FinishRace()
    {
        if (race is not { } r) return;
        race = null;
        paused = false;
        inSettings = false;
        prompt = null;
        int mapIndex = r.World.MapIndex;
        var order = r.Standings();
        int me = r.Player ?? 0;
        int position = Math.Max(order.IndexOf(me), 0) + 1;
        bool champLive = champ is { Live: true };
        int difficulty = champLive ? champ!.Difficulty : solo.Difficulty;
        // a timed race pays by the laps the winner drove
        int laps = r.Opts.Minutes > 0 ? (order.Count > 0 ? Math.Max(r.Entrants[order[0]].LapsDone, 1) : 1) : r.Laps;
        var lines = new List<string>();
        int prize;
        switch (r.Mode)
        {
            case Mode.TimeTrial:
                prize = 300 + 50 * r.Laps;
                lines.Add($"Session terminée : {FmtMoney(prize)}");
                if (lapRecord)
                {
                    prize += 500;
                    lines.Add($"Nouveau record du tour : +{FmtMoney(500)}");
                }
                break;
            case Mode.Race:
            {
                var diff = Difficulties[difficulty];
                prize = Race.Prize(position, diff.prize, laps);
                lines.Add($"{Hud.Ordinal(position)} place ({diff.name}) : {FmtMoney(prize)}");
                break;
            }
            // training never ends by itself; nothing to pay
            case Mode.Training:
                prize = 0;
                break;
            default:
                if (r.Entrants.Count >= 2)
                {
                    prize = Race.Prize(position, 1f, laps);
                    lines.Add($"{Hud.Ordinal(position)} place en ligne : {FmtMoney(prize)}");
                }
                else
                {
                    prize = 0;
                    lines.Add("Course en ligne seul : pas de prime");
                }
                break;
        }
        if (lapRecord && r.Mode != Mode.TimeTrial) lines.Add("Nouveau record du tour !");

        // championship points, and the bonus at the end
        if (champLive && champ is { } c)
        {
            foreach (var row in c.Table) row.Last = 0;
            for (int k = 0; k < order.Count; k++)
            {
                int i = order[k];
                bool done = r.Entrants[i].FinishTime is float t && t < float.MaxValue;
                if (i < c.Table.Count && done)
                {
                    int pts = k < ChampPoints.Length ? ChampPoints[k] : 0;
                    c.Table[i].Points += pts;
                    c.Table[i].Last = pts;
                    if (k == 0) c.Table[i].Wins++;
                }
            }
            c.Round++;
            c.Live = false;
            int mine = c.Table.Find(row => row.Mine)?.Points ?? 0;
            if (c.Done)
            {
                int rank = c.Ranked().FindIndex(row => row.Mine);
                if (rank < 0) rank = 9;
                int bonus = rank < ChampBonus.Length ? RoundMoney(ChampBonus[rank] * Difficulties[c.Difficulty].prize) : 0;
                lines.Add($"Championnat terminé : {Hud.Ordinal(rank + 1)} avec {mine} points");
                if (bonus > 0)
                {
                    lines.Add($"Prime du championnat : +{FmtMoney(bonus)}");
                    prize += bonus;
                }
            }
            else lines.Add($"Championnat : manche {c.Round}/{c.Rounds.Count} · {mine} points");
        }
        if (Autopilot is not null) prize = 0;
        profile.Money += prize;

        // local leaderboard of this circuit layout and configuration
        var my = r.Entrants[me];
        if (my.FinishTime is float total && total < float.MaxValue && my.BestLap is float best && Autopilot is null)
        {
            string tk = Layout.TrackKey(mapIndex, r.Opts.Layout);
            int weather = Math.Min(r.Opts.Weather, Race.Weathers.Length - 1);
            (string key, string label, bool byLap)? boardOf = null;
            if (r.Mode == Mode.Race)
            {
                int opp = r.Entrants.Count - 1;
                var (lenKey, lenLabel) = r.Opts.Minutes > 0
                    ? ($"{r.Opts.Minutes}m", $"{r.Opts.Minutes} min")
                    : (r.Laps.ToString(), $"{r.Laps} tour{(r.Laps > 1 ? "s" : "")}");
                boardOf = ($"{tk}|course-{lenKey}-{difficulty}-{opp}-{weather}", $"Course · {lenLabel} · {Difficulties[difficulty].name} · {opp} IA · {Race.Weathers[weather]}", false);
            }
            else if (r.Mode == Mode.TimeTrial) boardOf = ($"{tk}|chrono-{weather}", $"Contre-la-montre · {Race.Weathers[weather]}", true);
            if (boardOf is var (key, label, byLap))
            {
                var score = new Score
                {
                    Name = profile.Name, Car = my.Setup.Car, Levels = (int[])my.Setup.Levels.Clone(), Tune = my.Setup.Tune,
                    Position = position, Total = total, Best = best, Date = DateTimeOffset.UtcNow.ToUnixTimeSeconds(),
                };
                boardRank = profile.OfferScore(key, label, byLap, score);
                if (boardRank is int rk) lines.Add($"Classement local : {Hud.Ordinal(rk)} sur {label}");
            }
        }
        Save();
        var rows = order.Select(i =>
        {
            var e = r.Entrants[i];
            return new ResultRow(e.Setup.Name, e.Setup.Car, e.Setup.Paint, e.FinishTime is float t && t < float.MaxValue ? t : null, e.BestLap, i == me);
        }).ToList();
        lapRecord = false;
        outcome = new Outcome(rows, position, prize, lines);
        if (net is Host h) h.EndRace();
        // kept for "Revoir la course"
        finished?.Dispose();
        finished = r;
        demo.Clock = MathF.Min(demo.Clock, 60f);
        Go(Screen.Results);
    }

    enum ResultAction { Lobby, LeaveOnline, Replay, Table, Next, Restart, Garage }

    void Results(Nav nav)
    {
        float s = Ui.Scale();
        bool online = net is not null;
        if (outcome is not { } o)
        {
            Go(Screen.Main);
            return;
        }
        bool timed = finished is { Opts.Minutes: > 0 };
        Ui.Title("Résultats", $"Vous terminez {Hud.Ordinal(o.Position)}");
        MoneyCorner();
        float w = 860f * s, x = 60f * s, top = 180f * s;
        Panel(x, top, w, 50f * s + 40f * s * o.Rows.Count, 0.75f);
        (string label, float cx)[] cols = [("POS", 20f), ("PILOTE", 90f), ("VOITURE", 360f), ("TEMPS", 560f), ("MEILLEUR TOUR", 700f)];
        foreach (var (label, cx) in cols) Text(label, x + cx * s, top + 32f * s, 16f * s, Ui.Accent);
        for (int k = 0; k < o.Rows.Count; k++)
        {
            var r = o.Rows[k];
            float y = top + 74f * s + k * 40f * s;
            if (r.Mine) Rect(x, y - 26f * s, w, 36f * s, WithAlpha(Ui.Accent, 0.25f));
            Rect(x + 64f * s, y - 18f * s, 8f * s, 22f * s, PaintColor(r.Paint));
            Text(Hud.Ordinal(k + 1), x + 20f * s, y, 20f * s, k == 0 ? Gold : Color.White);
            Text(r.Name, x + 90f * s, y, 20f * s, Color.White);
            Text(Cars.Specs[r.Car].Name, x + 360f * s, y, 18f * s, Ui.Dim);
            // a timed race: the clock is the same for everybody, the laps tell
            int? laps = timed ? finished!.Entrants.Find(e => e.Setup.Name == r.Name)?.LapsDone : null;
            string t = (r.Time, laps) switch
            {
                (float tt, int l) => $"{FmtTime(tt)} · {l} t.",
                (float tt, null) => FmtTime(tt),
                _ => "—",
            };
            Text(t, x + 560f * s, y, 19f * s, Color.White);
            Text(r.Best is float b ? FmtTime(b) : "—", x + 700f * s, y, 19f * s, Ui.Dim);
        }
        float ly = top + 80f * s + 40f * s * o.Rows.Count;
        for (int k = 0; k < o.Lines.Count; k++) Text(o.Lines[k], x, ly + 30f * s + k * 28f * s, 21f * s, Color.White);
        Text($"Gain total : +{FmtMoney(o.Prize)}", x, ly + 30f * s + o.Lines.Count * 28f * s + 10f * s, 30f * s, Money);

        bool? champDone = champ?.Done;
        var rows = new List<(Row row, ResultAction id)>();
        if (online) rows.Add((Row.Button("Retour au salon"), ResultAction.Lobby));
        else if (champDone is not null) rows.Add((Row.Button("Classement du championnat"), ResultAction.Table));
        else
        {
            rows.Add((Row.Button("Continuer"), ResultAction.Next));
            rows.Add((Row.Button("Recommencer"), ResultAction.Restart));
        }
        rows.Add((Row.Button("Revoir la course").Disabled(finished is null), ResultAction.Replay));
        if (online) rows.Add((Row.Button("Quitter la partie"), ResultAction.LeaveOnline));
        else if (champDone is null) rows.Add((Row.Button("Garage"), ResultAction.Garage));
        float my = GetScreenHeight() - 60f * s - rows.Count * 46f * s;
        if (menu.Run(rows.Select(r => r.row).ToList(), x, my, 420f * s, nav) is not var (i, a)) return;
        bool back = a.Kind == ActionKind.Back;
        if (!Activated(a) && !back) return;
        switch (back ? rows[0].id : rows[i].id)
        {
            case ResultAction.Lobby: Go(Screen.Lobby); break;
            case ResultAction.LeaveOnline: LeaveOnline(null); break;
            case ResultAction.Table: Go(Screen.Championship); break;
            case ResultAction.Next: Go(Screen.Solo); break;
            case ResultAction.Restart: StartSolo(); break;
            case ResultAction.Replay:
                if (finished is not null)
                {
                    finished.StartReplay();
                    replaySpeed = 2;
                    replayPaused = false;
                    Go(Screen.Replay);
                }
                break;
            case ResultAction.Garage: OpenGarage(); break;
        }
    }

    /// <summary>The championship table between two rounds, and at the end.</summary>
    void ChampionshipScreen(Nav nav)
    {
        float s = Ui.Scale();
        if (champ is not { } c)
        {
            Go(Screen.Solo);
            return;
        }
        bool done = c.Done;
        string sub = done ? $"Terminé · {c.Rounds.Count} manches" : $"Après {c.Round} manche{(c.Round > 1 ? "s" : "")} sur {c.Rounds.Count}";
        Ui.Title("Championnat", sub);
        MoneyCorner();
        float x = 60f * s, top = 180f * s, w = 760f * s;
        var table = c.Ranked();
        Panel(x, top, w, 50f * s + 40f * s * table.Count, 0.75f);
        foreach (var (label, cx) in new[] { ("POS", 20f), ("PILOTE", 90f), ("VOITURE", 320f), ("VICTOIRES", 480f), ("MANCHE", 590f), ("POINTS", 680f) })
            Text(label, x + cx * s, top + 32f * s, 16f * s, Ui.Accent);
        for (int k = 0; k < table.Count; k++)
        {
            var r = table[k];
            float y = top + 74f * s + k * 40f * s;
            if (r.Mine) Rect(x, y - 26f * s, w, 36f * s, WithAlpha(Ui.Accent, 0.25f));
            Rect(x + 64f * s, y - 18f * s, 8f * s, 22f * s, PaintColor(r.Paint));
            Text(Hud.Ordinal(k + 1), x + 20f * s, y, 20f * s, k == 0 ? Gold : Color.White);
            Text(r.Name, x + 90f * s, y, 20f * s, Color.White);
            Text(Cars.Specs[Math.Min(r.Car, 2)].Name, x + 320f * s, y, 18f * s, Ui.Dim);
            Text(r.Wins.ToString(), x + 500f * s, y, 19f * s, Ui.Dim);
            Text(r.Last > 0 ? $"+{r.Last}" : "—", x + 590f * s, y, 19f * s, Ui.Dim);
            Text(r.Points.ToString(), x + 680f * s, y, 22f * s, Color.White);
        }
        // the rounds, the next one marked
        float rx = x + w + 40f * s;
        float rw = MathF.Min(GetScreenWidth() - rx - 40f * s, 420f * s);
        if (rw > 200f * s)
        {
            Panel(rx, top, rw, 50f * s + 34f * s * c.Rounds.Count, 0.7f);
            Text("MANCHES", rx + 20f * s, top + 32f * s, 16f * s, Ui.Accent);
            for (int k = 0; k < c.Rounds.Count; k++)
            {
                var (map, layout) = c.Rounds[k];
                float y = top + 70f * s + k * 34f * s;
                var (mark, col) = k < c.Round ? ("✓", Ui.Dim) : k == c.Round ? ("▶", Color.White) : ("·", Ui.Dim);
                Text(mark, rx + 20f * s, y, 18f * s, k == c.Round ? Ui.Accent : col);
                Text($"{Maps.All[map].Name} · {layout.Label()}", rx + 46f * s, y, 18f * s, col);
            }
        }
        string points = string.Join("-", ChampPoints);
        string bonus = string.Join(" / ", ChampBonus.Select(b => FmtMoney(RoundMoney(b * Difficulties[c.Difficulty].prize))));
        float infoY = top + 80f * s + 40f * s * table.Count;
        Text($"Points par manche : {points}   ·   Primes finales (1er / 2e / 3e) : {bonus}", x, infoY, 18f * s, Ui.Dim);
        Row[] rows = done
            ? [Row.Button("Terminer")]
            : [Row.Button($"Manche suivante : {Maps.All[c.Rounds[c.Round].map].Name} · {c.Rounds[c.Round].layout.Label()}"), Row.Button("Garage (pièces et préparation)"), Row.Button("Abandonner le championnat")];
        float my = GetScreenHeight() - 60f * s - rows.Length * 46f * s;
        if (menu.Run(rows, x, my, 560f * s, nav) is not var (i, a)) return;
        if (done)
        {
            if (Activated(a) || a.Kind == ActionKind.Back)
            {
                champ = null;
                Go(Screen.Solo);
            }
            return;
        }
        if (!Activated(a)) return;
        switch (i)
        {
            case 0: ChampRound(); break;
            case 1: OpenGarage(); break;
            case 2:
                champ = null;
                Say("Championnat abandonné");
                Go(Screen.Solo);
                break;
        }
    }

    /// <summary>Plays the last race back: any car, any speed, any camera.</summary>
    void ReplayFrame(float dt, Nav nav)
    {
        float s = Ui.Scale();
        if (finished is not { } r)
        {
            Go(Screen.Results);
            return;
        }
        if (r.Replay is null) r.StartReplay();
        int n = Math.Max(r.Entrants.Count, 1);
        if (nav.Left) r.ReplayFocus = (r.ReplayFocus + n - 1) % n;
        if (nav.Right) r.ReplayFocus = (r.ReplayFocus + 1) % n;
        if (nav.Up) replaySpeed = Math.Min(replaySpeed + 1, ReplaySpeeds.Length - 1);
        if (nav.Down) replaySpeed = Math.Max(replaySpeed - 1, 0);
        if (nav.Ok || IsKeyPressed(KeyboardKey.Space)) replayPaused = !replayPaused;
        if (IsKeyPressed(KeyboardKey.C)) r.CamMode = (r.CamMode + 1) % Race.CameraNames.Length;
        if (IsKeyPressed(KeyboardKey.Home) || IsKeyPressed(KeyboardKey.R)) r.Replay = 0f;
        float duration = r.Recording.Duration;
        float speed = replayPaused ? 0f : ReplaySpeeds[replaySpeed];
        if (r.Replay is float now) r.Replay = MathF.Min(now + dt * speed, duration);
        r.ReplayUpdate(dt * MathF.Max(speed, 0.05f));
        r.Draw(glows, sprite);

        // bar at the bottom: who, when, how fast
        float t = r.Replay ?? 0f;
        float w = GetScreenWidth(), h = GetScreenHeight();
        Panel(20f * s, h - 120f * s, w - 40f * s, 100f * s, 0.7f);
        var e = r.Entrants[Math.Min(r.ReplayFocus, n - 1)];
        Rect(40f * s, h - 104f * s, 8f * s, 26f * s, PaintColor(e.Setup.Paint));
        Text($"REPLAY · {e.Setup.Name} · {Cars.Specs[e.Setup.Car].Name}", 58f * s, h - 84f * s, 24f * s, Color.White);
        string state = replayPaused ? "pause" : $"×{ReplaySpeeds[replaySpeed].ToString(Inv)}";
        TextRight($"{FmtTime(t)} / {FmtTime(duration)}   {state}", w - 40f * s, h - 84f * s, 22f * s, Color.White);
        float bx = 40f * s, bw = w - 80f * s;
        Rect(bx, h - 64f * s, bw, 6f * s, Rgba(1f, 1f, 1f, 0.2f));
        Rect(bx, h - 64f * s, bw * Math.Clamp(t / MathF.Max(duration, 0.01f), 0f, 1f), 6f * s, Ui.Accent);
        Text($"Gauche / droite : voiture   ·   Haut / bas : vitesse   ·   Espace : pause   ·   C : caméra ({Race.CameraNames[r.CamMode]})   ·   R : début   ·   Échap : retour", 40f * s, h - 32f * s, 16f * s, Ui.Dim);
        if (nav.Back)
        {
            r.Replay = null;
            Go(Screen.Results);
        }
    }

    // ================================================================ screenshots

    /// <summary>Scripted tour for TORQUE_SHOT: returns the label of a frame to save.</summary>
    public string? Script(int frame)
    {
        switch (frame)
        {
            case 90: return "menu";
            case 100:
                garageCar = 1;
                garageCursor = [2, 1, 0, 0, 0];
                Go(Screen.Garage);
                menu.Sel = 3;
                return null;
            case 160: return "garage";
            case 170:
                Go(Screen.Solo);
                solo.Map = 1;
                solo.Trace = 3;
                return null;
            case 210: return "solo";
            case 215:
                Go(Screen.SoloOptions);
                menu.Sel = 3;
                return null;
            case 240: return "solo-options";
            case 250:
                solo.Kind = RaceKind;
                solo.Map = 0;
                solo.Trace = 0;
                StartSolo();
                return null;
            case 520: return "race-night-start";
            case 900: return "race-night";
            case 910:
                // rain, and the braking markers
                solo.Map = 1;
                solo.Weather = 2;
                solo.Assists = 3;
                StartSolo();
                if (race is not null) race.CamMode = 1;
                return null;
            case 1400: return "race-mountain-rain";
            case 1410:
                // reversed, alternative section, wide, rolling start
                solo.Map = 2;
                solo.Weather = 0;
                solo.Assists = 0;
                solo.Trace = 3;
                solo.Width = 1;
                solo.Rolling = true;
                StartSolo();
                return null;
            case 1900: return "race-canyon-variant";
            case 1910:
                FinishRace();
                return null;
            case 1960: return "results";
            case 1965:
                if (finished is not null)
                {
                    finished.StartReplay();
                    finished.Replay = 4f;
                    finished.ReplayFocus = 1;
                    replaySpeed = 2;
                    replayPaused = false;
                    Go(Screen.Replay);
                }
                return null;
            case 2060: return "replay";
            case 2070:
                solo.Trace = 0;
                solo.Width = 0;
                solo.Rolling = false;
                Go(Screen.Settings);
                settingsPage = KeysPage;
                menu.Sel = 2;
                bindSlot = 1;
                return null;
            case 2100: return "settings-keys";
            case 2102:
                settingsPage = PadPage;
                menu.Sel = 4;
                bindSlot = 1;
                return null;
            case 2108: return "settings-pad";
            case 2110:
                Go(Screen.Settings);
                settingsPage = 1;
                return null;
            case 2140: return "settings-graphics";
            case 2150:
                Go(Screen.Settings);
                settingsPage = 4;
                return null;
            case 2180: return "settings-wheel";
            case 2190:
                solo.Kind = TrainingKind;
                solo.Map = 1;
                StartSolo();
                return null;
            case 2500: return "training";
            case 2510:
                paused = true;
                pauseMenu = new Menu { Sel = 2 };
                return null;
            case 2540: return "pause";
            case 2550:
                inSettings = true;
                settingsPage = 0;
                menu = new Menu();
                return null;
            case 2580: return "pause-settings";
            case 2590:
                solo.Kind = ChampionshipKind;
                solo.Opponents = 5;
                solo.Rounds = 2 * Maps.Count;
                solo.Map = 0;
                StartSolo();
                return null;
            case 2800:
                FinishRace();
                return null;
            case 2850: return "championship-results";
            case 2860:
                Go(Screen.Championship);
                return null;
            case 2900: return "championship";
            case 2910:
                champ = null;
                Go(Screen.Multi);
                return null;
            case 3000: return "multi";
            case 3010:
                // the long stages, with the frames per second and the chunks drawn
                profile.Settings.ShowFps = true;
                solo.Kind = RaceKind;
                solo.Map = 3;
                solo.Trace = 0;
                solo.Width = 0;
                solo.Rolling = false;
                solo.Rounds = Maps.Count;
                StartSolo();
                return null;
            case 3700: return "race-combes";
            case 3710:
                solo.Map = 4;
                StartSolo();
                if (race is not null) race.CamMode = 1;
                return null;
            case 4400: return "race-snow";
            case 4410: return "end";
            default: return null;
        }
    }

    /// <summary>The rounds of a championship: each circuit once with the chosen layout,
    /// then (twice as many rounds) each circuit again the other way round.</summary>
    static List<(int map, Layout layout)> ChampRounds(int count, Layout b)
    {
        var rounds = Enumerable.Range(0, Maps.Count).Select(m => (m, b)).ToList();
        if (count > Maps.Count) rounds.AddRange(Enumerable.Range(0, Maps.Count).Select(m => (m, new Layout(!b.Reverse, b.Width, b.Alt))));
        return rounds;
    }

    /// <summary>"1ra" -> (1, reversed with the alternative section).</summary>
    static (int map, Layout layout) ParseTrackKey(string tk)
    {
        int map = tk.Length > 0 && char.IsAsciiDigit(tk[0]) ? Math.Min(tk[0] - '0', Maps.Count - 1) : 0;
        return (map, Layout.FromCode(tk.Length > 1 ? tk[1..] : ""));
    }
}
