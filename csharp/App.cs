// The game's screens and how they lead to each other: main menu over a demo
// race, solo setup, garage, settings, online (host / join / lobby), the race
// itself with its pause menu, and the results with the prize money.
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
    /// <summary>Windows asks before letting other computers reach a game that hosts.</summary>
    const string WindowsFirewall = "Windows : autorisez le jeu dans le pare-feu, ou lancez autoriser-pare-feu.bat";
    /// <summary>Solo modes in the order the "Mode" row cycles through them.</summary>
    static readonly (Mode mode, string name)[] SoloModes = [(Mode.Race, "Course contre l'IA"), (Mode.TimeTrial, "Contre-la-montre"), (Mode.Training, "Entraînement")];
    public static readonly (string name, float skill, int level, float prize)[] Difficulties = [("Facile", 0.86f, 0, 0.7f), ("Normal", 0.93f, 0, 1f), ("Difficile", 0.985f, 2, 1.4f)];
    static readonly string[] AiNames = ["Marco", "Yuki", "Sofia", "Kofi", "Lena"];
    static readonly string[] QualityNames = ["Basse", "Moyenne", "Haute"];
    static readonly string[] ViewDistances = ["Courte", "Moyenne", "Longue"];
    static readonly string[] SettingsPages = ["Graphismes", "Audio", "Conduite et manette", "Touches du clavier", "Profil"];
    static readonly Color Money = Rgba(1f, 0.85f, 0.3f, 1f);

    enum Screen { Main, Solo, Garage, Settings, Multi, Lobby, Race, Results }
    enum Field { Name, Host }

    /// <summary>Choices of the solo setup screen, kept between races.</summary>
    sealed class SoloSetup
    {
        public Mode Mode = Mode.Race;
        public int Map, Opponents = 5, Difficulty = 1, Laps = 3;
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
    readonly SoloSetup solo = new();
    int garageCar;
    int[] garageCursor;
    readonly Dictionary<string, Stats> statsCache = [];
    Field? editing;
    Net? net;
    List<PlayerInfo> lobbyPlayers = [];
    int lobbyMap, lobbyLaps = 3;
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
    /// <summary>keys page: (action, slot) waiting for a key press</summary>
    (int action, int slot)? binding;
    /// <summary>keys page: slot under the cursor (0..MaxKeys)</summary>
    int bindSlot;

    static RaceSetup DemoSetup(int map, int quality)
    {
        int[] paints = [0, 4, 3, 1, 2, 8];
        var setup = new RaceSetup { Map = map, Laps = 99, Mode = Mode.Race, Quality = quality };
        for (int k = 0; k < 6; k++)
            setup.Entrants.Add(new EntrantSetup(AiNames[k % 5], k % 3, paints[k], [1, 1, 1, 1, 1], Driver.Ai, 0.9f + 0.015f * k, 0));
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
        lanIp = Net.LanIp();
        controls.SetBindings(profile.Settings.Keys);
    }

    public void Dispose()
    {
        net?.Close();
        race?.Dispose();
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
    }

    Stats StatsOf(int car, int[] levels)
    {
        string key = $"{car}:{string.Join(',', levels)}";
        if (!statsCache.TryGetValue(key, out var st))
            statsCache[key] = st = Cars.Measure(Cars.BuildParams(Cars.Specs[car], levels, new Handling()));
        return st;
    }

    static int Wrap(int v, int n) => ((v % n) + n) % n;
    static int PaintIndex(int c) => Wrap(c, Cars.Paints.Length);
    static Color PaintColor(int c) { var (r, g, b) = Cars.Paint(c); return new Color(r, g, b, (byte)255); }

    // ================================================================ frame

    public void Frame()
    {
        float dt = MathF.Min(GetFrameTime(), 0.1f);
        controls.Poll(profile.Settings.Deadzone, profile.Settings.PadSensitivity);
        audio.Pump();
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
        var nav = editing is null && alert is null && binding is null ? controls.Nav() : default;
        if (editing is not null) EditText();
        if (nav.Up || nav.Down || nav.Left || nav.Right || nav.Ok) audio.Play(new Sfx.Click());

        switch (screen)
        {
            case Screen.Race:
                RaceFrame(dt);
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
                    case Screen.Settings: SettingsMenu(nav); break;
                    case Screen.Multi: Multi(nav); break;
                    case Screen.Lobby: Lobby(nav); break;
                    case Screen.Results: Results(nav); break;
                }
                break;
        }
        if (screen != Screen.Race) audio.SetCar(false, 0f, 0f, 0f);
        Ui.Toast(message.text, message.age);
        AlertBox();
    }

    /// <summary>The alert on top of everything; Entrée, Échap or a click closes it.</summary>
    void AlertBox()
    {
        if (alert is null) return;
        float s = Ui.Scale();
        float w = GetScreenWidth(), h = GetScreenHeight();
        Gfx.Rect(0f, 0f, w, h, Gfx.Rgba(0f, 0f, 0f, 0.6f));
        float bw = MathF.Min(760f * s, w - 40f);
        var lines = Ui.Wrap(alert, 20f * s, bw - 60f * s);
        float bh = 150f * s + lines.Count * 28f * s;
        float x = (w - bw) * 0.5f, y = (h - bh) * 0.5f;
        Gfx.Panel(x, y, bw, bh, 0.95f);
        Gfx.Rect(x, y, bw, 4f * s, Ui.Accent);
        Gfx.Text("Attention", x + 30f * s, y + 52f * s, 30f * s, Color.White);
        for (int k = 0; k < lines.Count; k++)
            Gfx.Text(lines[k], x + 30f * s, y + 96f * s + k * 28f * s, 20f * s, Ui.Dim);
        Gfx.TextCenter("OK  (Entrée)", w * 0.5f, y + bh - 26f * s, 20f * s, Ui.Accent);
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

    void SoloMenu(Nav nav)
    {
        float s = Ui.Scale();
        Ui.Title("Solo", "Course contre l'IA, contre-la-montre ou entraînement libre");
        MoneyCorner();
        var mode = solo.Mode;
        bool tt = mode == Mode.TimeTrial, training = mode == Mode.Training;
        int car = profile.Car;
        Row[] rows =
        [
            Row.Val("Mode", SoloModes.First(m => m.mode == mode).name),
            Row.Val("Circuit", Maps.All[solo.Map].Name),
            Row.Val("Voiture", Cars.Specs[car].Name),
            Row.Val("Adversaires", solo.Opponents.ToString()).Disabled(mode != Mode.Race),
            Row.Val("Difficulté", Difficulties[solo.Difficulty].name).Disabled(mode != Mode.Race),
            Row.Val("Tours", solo.Laps.ToString()).Disabled(training),
            Row.Button(training ? "Lancer l'entraînement" : "Lancer la course"),
            Row.Button("Retour"),
        ];
        var action = menu.Run(rows, 60f * s, 180f * s, 520f * s, nav);
        float w = GetScreenWidth();
        float pw = Math.Clamp(w - 700f * s, 300f * s, 620f * s);
        Ui.DrawMapPreview(solo.Map, w - pw - 40f * s, 110f * s, pw, 460f * s, profile.Record(solo.Map, car));
        var st = StatsOf(car, profile.Garage[car].Equipped);
        Panel(w - pw - 40f * s, 590f * s, pw, 240f * s, 0.7f);
        Text($"{Cars.Specs[car].Name} · {Cars.Specs[car].Class}", w - pw - 20f * s, 624f * s, 20f * s, Color.White);
        Ui.DrawStats(st, null, w - pw - 20f * s, 636f * s, pw - 40f * s);
        if (training) Text("Conduite libre : ni chrono, ni adversaires, ni gain.", 60f * s, 580f * s, 20f * s, Ui.Dim);
        else if (!tt)
        {
            int prize = Race.Prize(1, Difficulties[solo.Difficulty].prize, solo.Laps);
            Text($"Victoire : {FmtMoney(prize)}", 60f * s, 580f * s, 20f * s, Money);
        }
        else Text($"Récompense : {FmtMoney(300 + 50 * solo.Laps)} + 500 $ si record", 60f * s, 580f * s, 20f * s, Money);

        if (action is not var (i, a)) return;
        int d = AdjustDir(a);
        if (a.Kind == ActionKind.Back || (i == 7 && Activated(a))) { Go(Screen.Main); return; }
        switch (i)
        {
            case 0:
            {
                int k = Array.FindIndex(SoloModes, m => m.mode == mode);
                solo.Mode = SoloModes[Wrap(k + d, SoloModes.Length)].mode;
                break;
            }
            case 1: solo.Map = Wrap(solo.Map + d, 3); break;
            case 2: profile.Car = Wrap(car + d, 3); Save(); break;
            case 3: solo.Opponents = Math.Clamp(solo.Opponents + d, 1, 5); break;
            case 4: solo.Difficulty = Math.Clamp(solo.Difficulty + d, 0, 2); break;
            case 5: solo.Laps = Math.Clamp(solo.Laps + d, 1, 10); break;
            case 6 when Activated(a): StartSolo(); break;
        }
    }

    void Garage(Nav nav)
    {
        float s = Ui.Scale(), w = GetScreenWidth(), h = GetScreenHeight();
        int car = garageCar;
        var spec = Cars.Specs[car];
        Ui.Title("Garage", "Améliorations et peinture");
        MoneyCorner();
        Text(spec.Name, 60f * s, h - 150f * s, 44f * s, Color.White);
        Text(spec.Class, 60f * s, h - 118f * s, 22f * s, Ui.Accent);
        Text(spec.Description, 60f * s, h - 88f * s, 18f * s, Ui.Dim);
        if (profile.Car == car) Text("✔ Voiture de course", 60f * s, h - 60f * s, 18f * s, Rgba(0.4f, 1f, 0.55f, 1f));

        var save = profile.Garage[car];
        var rows = new List<Row> { Row.Val("Voiture", spec.Name) };
        for (int p = 0; p < Cars.PartCount; p++)
        {
            int c = garageCursor[p];
            string state = c == save.Equipped[p] ? (c == 0 ? "Série" : $"Niv. {c} monté")
                : c <= save.Levels[p] ? $"Niv. {c} : monter"
                : c == save.Levels[p] + 1 ? $"Niv. {c} : {FmtMoney(Cars.PartPrices[p][c - 1])}"
                : $"Niv. {c} : bloqué";
            rows.Add(Row.Val(Cars.PartNames[p], state));
        }
        rows.Add(Row.Val("Peinture", Cars.PaintNames[save.Color]));
        rows.Add(Row.Button(profile.Car == car ? "Retour" : "Choisir cette voiture"));
        rows.Add(Row.Button("Retour").Disabled(profile.Car == car));

        float px = w - 660f * s;
        // Entrée on a part buys or fits the level under the cursor
        if (nav.Ok && menu.Sel >= 1 && menu.Sel <= Cars.PartCount)
        {
            ApplyPart(menu.Sel - 1);
            nav.Ok = false;
        }
        var action = menu.Run(rows, px, 170f * s, 620f * s, nav);
        // level pips next to each part
        for (int p = 0; p < Cars.PartCount; p++)
        {
            float ry = 170f * s + (p + 1) * 46f * s;
            for (int l = 1; l <= Cars.MaxLevel; l++)
            {
                float x = px + 282f * s + l * 22f * s;
                var c = l <= save.Equipped[p] ? Ui.Accent : l <= save.Levels[p] ? Rgba(1f, 1f, 1f, 0.7f) : Rgba(1f, 1f, 1f, 0.15f);
                Rect(x, ry + 15f * s, 16f * s, 12f * s, c);
                if (l == garageCursor[p] && l != save.Equipped[p])
                    DrawRectangleLinesEx(new Rectangle(x - 2f, ry + 13f * s, 16f * s + 4f, 12f * s + 4f), 2f, Color.White);
            }
        }
        int sel = menu.Sel;
        if (sel >= 1 && sel <= Cars.PartCount)
            Text(Cars.PartEffects[sel - 1], px + 20f * s, 170f * s + rows.Count * 46f * s + 16f * s, 18f * s, Ui.Dim);
        // swatches
        float sy = 170f * s + 6f * 46f * s;
        for (int k = 0; k < Cars.Paints.Length; k++)
        {
            float x = px + 230f * s + k * 20f * s;
            if (k == save.Color) Rect(x - 2f, sy + 6f * s, 18f * s + 4f, 30f * s + 4f, Color.White);
            Rect(x, sy + 8f * s, 18f * s, 30f * s, PaintColor(k));
        }

        // stats with the selected change previewed
        var st = StatsOf(car, save.Equipped);
        var preview = (int[])save.Equipped.Clone();
        if (sel >= 1 && sel <= Cars.PartCount) preview[sel - 1] = garageCursor[sel - 1];
        Stats? pv = preview.SequenceEqual(save.Equipped) ? null : StatsOf(car, preview);
        float sy2 = 170f * s + rows.Count * 46f * s + 30f * s;
        Panel(px, sy2, 620f * s, 226f * s, 0.7f);
        Ui.DrawStats(st, pv, px + 20f * s, sy2 + 4f * s, 580f * s);
        Ui.Hint("Gauche / droite : choisir un niveau ou une couleur   ·   Entrée : acheter / monter   ·   Échap : retour");

        if (action is not var (i, a)) return;
        int d = AdjustDir(a);
        if (a.Kind == ActionKind.Back)
        {
            Save();
            Go(Screen.Main);
            return;
        }
        switch (i)
        {
            case 0:
                garageCar = Wrap(car + d, 3);
                garageCursor = (int[])profile.Garage[garageCar].Equipped.Clone();
                break;
            case >= 1 and <= 5 when a.Kind == ActionKind.Adjust:
                // a click on the price side of a changed part buys or fits it
                if (IsMouseButtonPressed(MouseButton.Left) && d == 1 && garageCursor[i - 1] != save.Equipped[i - 1]) ApplyPart(i - 1);
                else garageCursor[i - 1] = Math.Clamp(garageCursor[i - 1] + d, 0, Cars.MaxLevel);
                break;
            case 6:
                save.Color = PaintIndex(save.Color + d);
                Save();
                break;
            case 7 when Activated(a):
                if (profile.Car == car)
                {
                    Save();
                    Go(Screen.Main);
                }
                else
                {
                    profile.Car = car;
                    Save();
                    Say($"{spec.Name} sera votre voiture de course");
                }
                break;
            case 8 when Activated(a):
                Save();
                Go(Screen.Main);
                break;
        }
    }

    /// <summary>Buys or fits the level under the cursor of part p.</summary>
    void ApplyPart(int p)
    {
        var g = profile.Garage[garageCar];
        int c = garageCursor[p];
        if (c <= g.Levels[p])
        {
            g.Equipped[p] = c;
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
                g.Equipped[p] = c;
                Save();
                audio.Play(new Sfx.Cash());
                Say($"{Cars.PartNames[p]} niv. {c} acheté : -{FmtMoney(price)}");
            }
            else Say($"Pas assez d'argent : il manque {FmtMoney(price - profile.Money)}");
        }
        else Say($"Achetez d'abord le niveau {g.Levels[p] + 1}");
    }

    static string Pct(float v) => $"{AiDriver.RoundAway(v * 100f).ToString(CultureInfo.InvariantCulture)} %";

    void SettingsMenu(Nav nav)
    {
        float s = Ui.Scale();
        int page = settingsPage;
        Ui.Title("Paramètres", page == 0 ? "Graphismes, son, conduite et touches" : SettingsPages[page - 1]);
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
                    Row.Val("Champ de vision", $"{AiDriver.RoundAway(st.Fov).ToString(CultureInfo.InvariantCulture)}°"),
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
                rows = [];
                for (int a = 0; a < Controls.Actions.Length; a++)
                {
                    var (id, label) = Controls.Actions[a];
                    var keys = st.Keys.TryGetValue(id, out var l) ? l : [];
                    string value = binding?.action == a
                        ? "Appuyez sur une touche..."
                        : string.Join("  ", Enumerable.Range(0, Controls.MaxKeys).Select(k =>
                        {
                            string name = k < keys.Count ? Controls.KeyLabel(keys[k]) : "—";
                            return menu.Sel == a && k == bindSlot ? $"[{name}]" : name;
                        }));
                    rows.Add(Row.Val(label, value));
                }
                rows.Add(Row.Button("Touches par défaut"));
                rows.Add(Row.Button("Retour"));
                break;
            default:
            {
                string name = editing == Field.Name ? $"{profile.Name}_" : profile.Name;
                rows = [Row.Button($"Nom du pilote : {name}"), Row.Button("Retour")];
                break;
            }
        }
        int last = rows.Count - 1;

        // keys page: Entrée waits for a key, Suppr clears the slot, ←/→ pick the slot
        if (page == 4)
        {
            if (binding is var (ba, bs))
            {
                if (IsKeyPressed(KeyboardKey.Escape)) binding = null;
                else if (Controls.PressedKeyName() is { } name)
                {
                    BindKey(ba, bs, name);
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
                if (IsKeyPressed(KeyboardKey.Delete))
                {
                    if (st.Keys.TryGetValue(Controls.Actions[menu.Sel].id, out var list) && bindSlot < list.Count) list.RemoveAt(bindSlot);
                    controls.SetBindings(st.Keys);
                    Save();
                }
            }
        }

        var action = menu.Run(rows, 60f * s, 180f * s, 720f * s, nav);
        string[] help = page switch
        {
            1 => ["Qualité : densité du décor et lissage (la qualité de l'antialiasing s'applique au prochain lancement).", "Distance d'affichage : brouillard et décor lointain ; plus courte, plus fluide."],
            3 => ["Direction : à quel point elle reste vive à haute vitesse (progressive).", "Aide : contre-braque un peu pour vous quand l'arrière glisse.", "Stick : 50 % = linéaire ; moins = plus doux au centre ; plus = plus vif."],
            4 => ["Entrée : changer la touche choisie   ·   ← → : choisir l'emplacement   ·   Suppr : effacer", "Échap met toujours en pause. Une touche déjà utilisée est retirée de l'autre action.", "Manette : gâchettes RT/LT, stick gauche, A frein à main, Y caméra, Select replacer."],
            _ => [],
        };
        for (int k = 0; k < help.Length; k++) Text(help[k], 60f * s, 720f * s + k * 24f * s, 17f * s, Ui.Dim);

        if (action is not var (i, act)) return;
        bool back = act.Kind == ActionKind.Back || (i == last && Activated(act));
        if (page == 0)
        {
            if (back)
            {
                Save();
                Go(Screen.Main);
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
            case (4, var k) when k < Controls.Actions.Length:
                // ←/→ (or a click on either side) moves between the key slots
                bindSlot = Math.Clamp(bindSlot + d, 0, Controls.MaxKeys - 1);
                return;
            case (4, var k) when k == Controls.Actions.Length:
                st.Keys = Controls.DefaultKeys();
                controls.SetBindings(st.Keys);
                Say("Touches par défaut rétablies");
                break;
            case (5, 0) when Activated(act): editing = Field.Name; break;
        }
        audio.SetVolumes(st.MasterVolume, st.EngineVolume, st.EffectsVolume);
        Save();
    }

    /// <summary>Puts key name in slot of action; it leaves any other action that had it.</summary>
    void BindKey(int action, int slot, string name)
    {
        var keys = profile.Settings.Keys;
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
        controls.SetBindings(keys);
        Save();
        if (takenFrom is not null) Say($"{Controls.KeyLabel(name)} retirée de « {takenFrom} »");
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
        Row[] rows =
        [
            Row.Button($"Nom du pilote : {name}"),
            Row.Button("Héberger une partie"),
            Row.Button($"Adresse de l'hôte : {host}"),
            Row.Button("Rejoindre"),
            Row.Button("Retour"),
        ];
        var action = menu.Run(rows, 60f * s, 180f * s, 620f * s, nav);
        string ip = lanIp ?? "inconnue";
        List<string> lines =
        [
            $"Votre adresse sur le réseau local : {ip}   (port {Net.Port})",
            "Pour jouer par Internet, l'hôte doit ouvrir ce port (TCP) sur sa box.",
            $"Voiture : {Cars.Specs[profile.Car].Name} (changez-la au garage)",
            "Jusqu'à 6 joueurs ; les versions Rust et C# du jeu peuvent jouer ensemble.",
        ];
        if (OperatingSystem.IsWindows()) lines.Add(WindowsFirewall);
        for (int k = 0; k < lines.Count; k++) Text(lines[k], 60f * s, 460f * s + k * 28f * s, 19f * s, k == 0 ? Color.White : Ui.Dim);

        if (action is not var (i, a)) return;
        if (a.Kind == ActionKind.Back || (i == 4 && Activated(a))) { Go(Screen.Main); return; }
        if (!Activated(a)) return;
        switch (i)
        {
            case 0: editing = Field.Name; break;
            case 2: editing = Field.Host; break;
            case 1:
                try
                {
                    var me = new PlayerInfo(0, profile.Name, profile.Car, profile.Garage[profile.Car].Color);
                    var h = new Host(me, lobbyMap, lobbyLaps, Net.Port);
                    lobbyPlayers = h.Players();
                    net = h;
                    Go(Screen.Lobby);
                }
                catch (InvalidOperationException e) { Say($"Impossible d'héberger : {e.Message}"); }
                break;
            case 3:
            {
                // the connection comes up in the background: the lobby shows "Connexion..."
                int car = profile.Car;
                net = Client.Connect(profile.LastHost, profile.Name, car, profile.Garage[car].Color);
                Save();
                lobbyPlayers = [];
                Go(Screen.Lobby);
                break;
            }
        }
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
        Go(Screen.Multi);
        if (why is not null) Say(why);
    }

    void Lobby(Nav nav)
    {
        float s = Ui.Scale();
        bool isHost = net is Host;
        Ui.Title("Salon en ligne", isHost ? "Vous hébergez : choisissez le circuit puis lancez" : "En attente du lancement par l'hôte");
        Row[] rows = isHost
            ?
            [
                Row.Val("Circuit", Maps.All[lobbyMap].Name),
                Row.Val("Tours", lobbyLaps.ToString()),
                Row.Button("Lancer la course"),
                Row.Button("Fermer la partie"),
            ]
            : [Row.Button("Quitter le salon")];
        var action = menu.Run(rows, 60f * s, 180f * s, 520f * s, nav);
        // players
        float top = 400f * s;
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
                TextRight($"{rtt * 1000f:0} ms", 440f * s, y, 17f * s, PingColor(rtt));
        }
        if (lobbyPlayers.Count == 0) Text($"Connexion à {profile.LastHost}...", 80f * s, top + 64f * s, 19f * s, Ui.Dim);
        if (net is Client { Rtt: float myRtt })
            Text($"Ping vers l'hôte : {myRtt * 1000f:0} ms", 60f * s, 370f * s, 19f * s, PingColor(myRtt));
        float w = GetScreenWidth();
        float pw = Math.Clamp(w - 700f * s, 300f * s, 620f * s);
        Ui.DrawMapPreview(lobbyMap, w - pw - 40f * s, 110f * s, pw, 460f * s, profile.Record(lobbyMap, profile.Car));
        if (isHost)
        {
            Text($"Les autres joueurs rejoignent avec l'adresse : {lanIp ?? "?"}", 60f * s, 370f * s, 19f * s, Color.White);
            if (OperatingSystem.IsWindows()) Text(WindowsFirewall, 60f * s, 398f * s, 17f * s, Ui.Dim);
        }

        if (action is not var (i, a)) return;
        int d = AdjustDir(a);
        if (a.Kind == ActionKind.Back) { LeaveOnline(null); return; }
        if (net is not Host host)
        {
            if (i == 0 && Activated(a)) LeaveOnline(null);
            return;
        }
        switch (i)
        {
            case 0: lobbyMap = Wrap(lobbyMap + d, 3); break;
            case 1: lobbyLaps = Math.Clamp(lobbyLaps + d, 1, 10); break;
            case 2 when Activated(a):
                host.Map = lobbyMap;
                host.Laps = lobbyLaps;
                host.StartRace();
                StartOnline(host.Players(), lobbyMap, lobbyLaps);
                return;
            case 3 when Activated(a):
                LeaveOnline(null);
                return;
        }
        host.Map = lobbyMap;
        host.Laps = lobbyLaps;
        host.SendLobby();
        lobbyPlayers = host.Players();
    }

    void PollNet(float dt)
    {
        if (net is null) return;
        var events = net.Poll();
        byte? myId = net.MyId;
        foreach (var ev in events)
        {
            switch (ev)
            {
                case NetEvent.Lobby l:
                    lobbyPlayers = l.Players;
                    if (net is not Host)
                    {
                        lobbyMap = Wrap(l.Map, 3);
                        lobbyLaps = Math.Clamp(l.Laps, 1, 10);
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
                    if (j.Id == myId && net is not Host) Say("Connecté au salon");
                    break;
                case NetEvent.Start st:
                    // also from the race screen: a player still on the track (or waiting
                    // for the others) must not miss the next race
                    if (screen is Screen.Lobby or Screen.Results or Screen.Race)
                    {
                        lobbyMap = Wrap(st.Map, 3);
                        lobbyLaps = Math.Clamp(st.Laps, 1, 10);
                        StartOnline(st.Players, lobbyMap, lobbyLaps);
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
                    race?.RemoteLeft(l.Id);
                    lobbyPlayers = lobbyPlayers.Where(p => p.Id != l.Id).ToList();
                    break;
                case NetEvent.Rejected r:
                    LeaveOnline($"Refusé par l'hôte : {r.Reason}");
                    return;
                case NetEvent.Disconnected r:
                    LeaveOnline(r.Reason);
                    return;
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
        return new EntrantSetup(profile.Name, car, profile.Garage[car].Color, (int[])profile.Garage[car].Equipped.Clone(), driver, 0.95f, net?.MyId ?? 0);
    }

    void StartSolo()
    {
        var setup = new RaceSetup { Map = solo.Map, Laps = solo.Laps, Mode = solo.Mode, Handling = profile.Settings.Handling(), Quality = profile.Settings.Quality };
        var me = Me(Driver.Player);
        if (solo.Mode == Mode.Race)
        {
            var (_, skill, level, _) = Difficulties[solo.Difficulty];
            var paints = Enumerable.Range(0, Cars.Paints.Length).Where(p => p != me.Paint).ToList();
            for (int k = 0; k < solo.Opponents; k++)
            {
                int paint = k < paints.Count ? paints[k] : k;
                var levels = Enumerable.Repeat(level, Cars.PartCount).ToArray();
                setup.Entrants.Add(new EntrantSetup(AiNames[k], (profile.Car + 1 + k) % 3, paint, levels, Driver.Ai, skill - 0.012f * (k % 3), 0));
            }
        }
        // the player starts at the back of the grid
        setup.Entrants.Add(me);
        Begin(new Race(setup));
    }

    void StartOnline(List<PlayerInfo> players, int map, int laps)
    {
        byte? myId = net?.MyId;
        var setup = new RaceSetup { Map = map, Laps = laps, Mode = Mode.Online, Handling = profile.Settings.Handling(), Quality = profile.Settings.Quality };
        foreach (var p in players)
            setup.Entrants.Add(p.Id == myId
                ? Me(Driver.Player)
                : new EntrantSetup(p.Name, Math.Clamp(p.Car, 0, 2), PaintIndex(p.Color), new int[Cars.PartCount], Driver.Remote, 0f, p.Id));
        Begin(new Race(setup));
    }

    void Begin(Race r)
    {
        race?.Dispose();
        r.Fov = profile.Settings.Fov;
        r.World.View = World.ViewDistances[Math.Clamp(profile.Settings.ViewDistance, 0, 2)];
        string First(string id) => profile.Settings.Keys.TryGetValue(id, out var l) && l.Count > 0 ? Controls.KeyLabel(l[0]) : "—";
        r.KeyHints = (First("camera"), First("respawn"));
        race = r;
        hud = new Hud();
        paused = false;
        finishWait = 0f;
        outcome = null;
        Go(Screen.Race);
    }

    void RaceFrame(float dt)
    {
        var keys = controls.RaceKeys();
        bool online = net is not null;
        if (race is not { } r)
        {
            Go(Screen.Main);
            return;
        }
        if (keys.Pause)
        {
            paused = !paused;
            pauseMenu = new Menu();
        }
        if (!paused)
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

        // records, sounds, network finish
        bool record = false;
        int mapIndex = r.World.MapIndex;
        int? me = r.Player;
        foreach (var ev in r.Events.ToList())
        {
            switch (ev)
            {
                case RaceEvent.Light: audio.Play(new Sfx.Beep(false)); break;
                case RaceEvent.Go: audio.Play(new Sfx.Beep(true)); break;
                case RaceEvent.Hit h: audio.Play(new Sfx.Hit(h.Strength)); break;
                case RaceEvent.Lap l when l.Entrant == me && Autopilot is null:
                    if (profile.OfferRecord(mapIndex, r.Entrants[l.Entrant].Setup.Car, l.Time))
                    {
                        record = true;
                        lapRecord = true;
                        Save();
                    }
                    break;
                case RaceEvent.Finish f when f.Entrant == me:
                    audio.Play(new Sfx.Cash());
                    if (net?.MyId is byte id) net.Send(new Msg.Finish(id, f.Time));
                    break;
            }
        }
        hud.OnEvents(r, dt, record);

        // engine sound of the player's car
        if (r.Player is int p)
        {
            var e = r.Entrants[p];
            var (_, rpm) = Race.GearAndRpm(e.Car.Speed * 3.6f, e.TopKmh, e.Car.Wheelspin);
            float skid = MathF.Min(Math.Clamp((e.Car.RearSlide - 1.5f) / 5f, 0f, 1f) + MathF.Min(e.Car.Wheelspin, 1f) * 0.6f, 1f);
            if (e.OffRoad || r.World.Map.Road.Loose > 0.5f) skid *= 0.3f;
            float idle = r.Started ? rpm : 0.15f + e.Input.Throttle * 0.3f;
            audio.SetCar(!paused || online, idle, r.Started ? e.Input.Throttle : 0.2f, skid);
        }

        r.Draw(glows, sprite);
        float? recordTime = r.Player is int rp ? profile.Record(mapIndex, r.Entrants[rp].Setup.Car) : null;
        hud.Draw(r, recordTime, profile.Settings.ShowFps);

        // end of the race: results when everybody is in, or on demand
        if (r.PlayerFinished)
        {
            finishWait += dt;
            bool everyone = r.AllFinished;
            bool timeout = finishWait > (online ? 30f : 45f);
            bool skip = finishWait > 1f && (IsKeyPressed(KeyboardKey.Enter) || IsKeyPressed(KeyboardKey.KpEnter));
            if ((everyone && finishWait > 2.5f) || timeout || skip)
            {
                FinishRace();
                return;
            }
        }
        if (paused) PauseOverlay(online);
    }

    void PauseOverlay(bool online)
    {
        float s = Ui.Scale(), sw = GetScreenWidth();
        Rect(0f, 0f, sw, GetScreenHeight(), Rgba(0f, 0f, 0f, 0.55f));
        TextCenter("PAUSE", sw * 0.5f, 230f * s, 64f * s, Color.White);
        if (online) TextCenter("En ligne, la course continue pendant la pause", sw * 0.5f, 268f * s, 18f * s, Ui.Dim);
        bool training = race is { Mode: Mode.Training };
        string quit = online ? "Quitter la partie" : training ? "Quitter l'entraînement" : "Abandonner";
        Row[] rows = [Row.Button("Reprendre"), Row.Button("Recommencer").Disabled(online), Row.Button(quit)];
        var nav = controls.Nav();
        // Échap is read by RaceKeys to close the pause, not as "back" here
        nav.Back = false;
        float w = 420f * s;
        if (pauseMenu.Run(rows, (sw - w) * 0.5f, 320f * s, w, nav) is not var (i, a) || !Activated(a)) return;
        switch (i)
        {
            case 0: paused = false; break;
            case 1:
                paused = false;
                if (race is { Mode: not Mode.Online }) StartSolo();
                break;
            case 2:
                if (online) LeaveOnline(null);
                else
                {
                    race?.Dispose();
                    race = null;
                    paused = false;
                    Go(Screen.Solo);
                }
                break;
        }
    }

    /// <summary>Ranks everybody, pays the prize and opens the results screen.</summary>
    void FinishRace()
    {
        if (race is not { } r) return;
        race = null;
        var order = r.Standings();
        int me = r.Player ?? 0;
        int position = Math.Max(order.IndexOf(me), 0) + 1;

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
                var diff = Difficulties[solo.Difficulty];
                prize = Race.Prize(position, diff.prize, r.Laps);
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
                    prize = Race.Prize(position, 1f, r.Laps);
                    lines.Add($"{Hud.Ordinal(position)} place en ligne : {FmtMoney(prize)}");
                }
                else
                {
                    prize = 0;
                    lines.Add("Course en ligne seul : pas de prime");
                }
                break;
        }
        if (Autopilot is not null) prize = 0;
        profile.Money += prize;
        if (lapRecord && r.Mode != Mode.TimeTrial) lines.Add("Nouveau record du tour !");
        Save();
        var rows = order.Select(i =>
        {
            var e = r.Entrants[i];
            return new ResultRow(e.Setup.Name, e.Setup.Car, e.Setup.Paint, e.FinishTime is float t && t < float.MaxValue ? t : null, e.BestLap, i == me);
        }).ToList();
        lapRecord = false;
        outcome = new Outcome(rows, position, prize, lines);
        if (net is Host h) h.EndRace();
        r.Dispose();
        demo.Clock = MathF.Min(demo.Clock, 60f);
        Go(Screen.Results);
    }

    void Results(Nav nav)
    {
        float s = Ui.Scale();
        bool online = net is not null;
        if (outcome is not { } o)
        {
            Go(Screen.Main);
            return;
        }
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
            Text(Hud.Ordinal(k + 1), x + 20f * s, y, 20f * s, k == 0 ? Rgba(1f, 0.82f, 0.25f, 1f) : Color.White);
            Text(r.Name, x + 90f * s, y, 20f * s, Color.White);
            Text(Cars.Specs[r.Car].Name, x + 360f * s, y, 18f * s, Ui.Dim);
            Text(r.Time is float t ? FmtTime(t) : "—", x + 560f * s, y, 19f * s, Color.White);
            Text(r.Best is float b ? FmtTime(b) : "—", x + 700f * s, y, 19f * s, Ui.Dim);
        }
        float ly = top + 80f * s + 40f * s * o.Rows.Count;
        for (int k = 0; k < o.Lines.Count; k++) Text(o.Lines[k], x, ly + 30f * s + k * 28f * s, 21f * s, Color.White);
        Text($"Gain total : +{FmtMoney(o.Prize)}", x, ly + 30f * s + o.Lines.Count * 28f * s + 10f * s, 30f * s, Money);
        Row[] rows = online
            ? [Row.Button("Retour au salon"), Row.Button("Quitter la partie")]
            : [Row.Button("Continuer"), Row.Button("Recommencer"), Row.Button("Garage")];
        float my = GetScreenHeight() - 200f * s;
        if (menu.Run(rows, x, my, 420f * s, nav) is not var (i, a)) return;
        bool back = a.Kind == ActionKind.Back;
        if (online)
        {
            if (i == 0 && Activated(a)) Go(Screen.Lobby);
            else if ((i == 1 && Activated(a)) || back) LeaveOnline(null);
        }
        else if ((i == 0 && Activated(a)) || back) Go(Screen.Solo);
        else if (i == 1 && Activated(a)) StartSolo();
        else if (i == 2 && Activated(a)) OpenGarage();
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
                menu.Sel = 1;
                return null;
            case 160: return "garage";
            case 170:
                Go(Screen.Solo);
                solo.Map = 1;
                return null;
            case 210: return "solo";
            case 220:
                solo.Map = 0;
                StartSolo();
                return null;
            case 520: return "race-night-start";
            case 900: return "race-night";
            case 910:
                solo.Map = 1;
                StartSolo();
                if (race is not null) race.CamMode = 1;
                return null;
            case 1400: return "race-mountain";
            case 1410:
                solo.Map = 2;
                StartSolo();
                return null;
            case 1900: return "race-canyon";
            case 1910:
                FinishRace();
                return null;
            case 1960: return "results";
            case 1970:
                Go(Screen.Settings);
                settingsPage = 4;
                menu.Sel = 2;
                bindSlot = 1;
                return null;
            case 2000: return "settings-keys";
            case 2010:
                Go(Screen.Settings);
                settingsPage = 1;
                return null;
            case 2040: return "settings-graphics";
            case 2050:
                solo.Mode = Mode.Training;
                solo.Map = 1;
                StartSolo();
                return null;
            case 2400: return "training";
            case 2410: return "end";
            default: return null;
        }
    }
}
