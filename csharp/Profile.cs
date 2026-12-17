// The player's save: money, garage (upgrades bought, loadouts, paint),
// settings, lap records and leaderboards. JSON file shared with the Rust port.
// Older files are migrated on load (see Migrate).
// Port twin: ../rust/src/profile.rs.

using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace TorqueCircuit;

/// <summary>A saved setup of a car: which levels are fitted, and the chassis preparation.</summary>
public sealed class Loadout
{
    public string Name { get; set; } = Cars.Tunes[0];
    public int[] Equipped { get; set; } = new int[Cars.PartCount];
    /// <summary>index in Cars.Tunes</summary>
    public int Tune { get; set; }

    /// <summary>The three loadouts of a new car: neutral, road, dirt.</summary>
    public static List<Loadout> Defaults(int[] equipped) =>
        new[] { "Polyvalent", "Route", "Terre" }.Select((n, k) => new Loadout { Name = n, Equipped = (int[])equipped.Clone(), Tune = k }).ToList();
}

public sealed class CarSave
{
    /// <summary>highest level bought, per part (0..3)</summary>
    public int[] Levels { get; set; } = new int[Cars.PartCount];
    /// <summary>level fitted, per part (0..Levels[i]): the active loadout's, kept in step</summary>
    public int[] Equipped { get; set; } = new int[Cars.PartCount];
    public int Color { get; set; }
    /// <summary>missing in a version 1 save: made from Equipped by Sanitize</summary>
    public List<Loadout> Loadouts { get; set; } = [];
    /// <summary>index of the loadout in use</summary>
    public int Active { get; set; }

    public int Tune() => Active >= 0 && Active < Loadouts.Count ? Loadouts[Active].Tune : 0;

    /// <summary>Fits equipped in the active loadout.</summary>
    public void SetEquipped(int[] equipped)
    {
        Equipped = (int[])equipped.Clone();
        if (Active >= 0 && Active < Loadouts.Count) Loadouts[Active].Equipped = (int[])equipped.Clone();
    }

    /// <summary>Switches to loadout k.</summary>
    public void Select(int k)
    {
        Active = Math.Clamp(k, 0, Math.Max(Loadouts.Count - 1, 0));
        if (Active < Loadouts.Count) Equipped = (int[])Loadouts[Active].Equipped.Clone();
    }
}

/// <summary>One line of a leaderboard.</summary>
public sealed class Score
{
    public string Name { get; set; } = "";
    public int Car { get; set; }
    public int[] Levels { get; set; } = new int[Cars.PartCount];
    public int Tune { get; set; }
    /// <summary>finishing position (1 in a time trial)</summary>
    public int Position { get; set; }
    /// <summary>race time (s); the session time in a time trial</summary>
    public float Total { get; set; }
    /// <summary>best lap (s)</summary>
    public float Best { get; set; }
    /// <summary>seconds since 1970</summary>
    public long Date { get; set; }
}

/// <summary>The best results of one circuit layout and race configuration.</summary>
public sealed class Board
{
    /// <summary>what the configuration is, for the screen ("Course · 3 tours · Normal · 5 IA")</summary>
    public string Label { get; set; } = "";
    /// <summary>ranked by best lap instead of position and time</summary>
    public bool ByLap { get; set; }
    public List<Score> Scores { get; set; } = [];
}

public sealed class Settings
{
    public float MasterVolume { get; set; } = 0.8f;
    public float EngineVolume { get; set; } = 0.7f;
    public float EffectsVolume { get; set; } = 0.8f;
    /// <summary>0 = low, 1 = medium, 2 = high</summary>
    public int Quality { get; set; } = 2;
    public bool Fullscreen { get; set; }
    public bool ShowFps { get; set; }
    /// <summary>0..1, how sharp the steering stays at speed</summary>
    public float SteerSensitivity { get; set; } = 0.5f;
    /// <summary>0..1, counter-steer help when the rear slides</summary>
    public float Assist { get; set; } = 0.75f;
    /// <summary>gamepad stick dead zone</summary>
    public float Deadzone { get; set; } = 0.12f;
    /// <summary>window size when not in fullscreen: index in Resolutions</summary>
    public int Resolution { get; set; } = 2;
    /// <summary>camera field of view at rest (degrees)</summary>
    public float Fov { get; set; } = 55f;
    /// <summary>0 = short, 1 = medium, 2 = far: fog and how far scenery is drawn</summary>
    public int ViewDistance { get; set; } = 2;
    /// <summary>0..1, gamepad steering response (0.5 = linear)</summary>
    public float PadSensitivity { get; set; } = 0.5f;
    /// <summary>keyboard: action id -> key names (see Controls.Actions)</summary>
    public SortedDictionary<string, List<string>> Keys { get; set; } = Controls.DefaultKeys();
    /// <summary>gamepad: action id -> button names (see Controls.PadButtons)</summary>
    public SortedDictionary<string, List<string>> PadButtons { get; set; } = Controls.DefaultButtons();
    /// <summary>a steering wheel (or any pad) read on raw axes instead of the stick and triggers</summary>
    public bool Wheel { get; set; }
    /// <summary>axis indices (see Controls.Axes) of the wheel and the pedals</summary>
    public int WheelAxis { get; set; }
    public int ThrottleAxis { get; set; } = 5;
    public int BrakeAxis { get; set; } = 4;
    /// <summary>pedals that read +1 at rest and -1 pressed</summary>
    public bool PedalsInverted { get; set; }
    /// <summary>share of the wheel's travel that gives full lock (0.2..1)</summary>
    public float WheelRange { get; set; } = 0.5f;
    /// <summary>vibration / force feedback strength (0..1)</summary>
    public float Rumble { get; set; } = 0.7f;

    /// <summary>Window sizes offered in the settings.</summary>
    public static readonly (int w, int h)[] Resolutions = [(1280, 720), (1366, 768), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160)];

    public Handling Handling() => new(SteerSensitivity, Assist);
}

public sealed class Profile
{
    public const int StartMoney = 2000;
    /// <summary>1: first release. 2: loadouts, records by layout, car and parts, leaderboards.</summary>
    public const int ProfileVersion = 2;
    /// <summary>Scores kept per leaderboard.</summary>
    public const int LeaderboardSize = 10;
    /// <summary>Loadouts per car.</summary>
    public const int Loadouts = 3;

    public int Version { get; set; } = ProfileVersion;
    public string Name { get; set; } = "Pilote";
    public int Money { get; set; } = StartMoney;
    /// <summary>car chosen in the garage</summary>
    public int Car { get; set; }
    public List<CarSave> Garage { get; set; } = Cars.Specs.Select(s => new CarSave { Color = s.DefaultPaint }).ToList();
    public Settings Settings { get; set; } = new();
    /// <summary>best lap per "track-car-levels-tune" (see RecordKey), in seconds</summary>
    public SortedDictionary<string, float> Records { get; set; } = new(StringComparer.Ordinal);
    /// <summary>best results per "track|configuration"</summary>
    public SortedDictionary<string, Board> Leaderboards { get; set; } = new(StringComparer.Ordinal);
    /// <summary>last address typed to join an online game</summary>
    public string LastHost { get; set; } = "127.0.0.1";

    public static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        WriteIndented = true,
        NumberHandling = JsonNumberHandling.AllowReadingFromString,
    };

    public static string? Path()
    {
        string? dir;
        if (OperatingSystem.IsWindows()) dir = Environment.GetEnvironmentVariable("APPDATA");
        else
        {
            dir = Environment.GetEnvironmentVariable("XDG_DATA_HOME");
            if (string.IsNullOrEmpty(dir))
            {
                string? home = Environment.GetEnvironmentVariable("HOME");
                dir = home is null ? null : System.IO.Path.Combine(home, ".local", "share");
            }
        }
        return string.IsNullOrEmpty(dir) ? null : System.IO.Path.Combine(dir, "torque-circuit", "profile.json");
    }

    /// <summary>Set when the save could not be read: never write over it then.</summary>
    [JsonIgnore] public bool NoSave { get; set; }

    /// <summary>Reads the save without repairing or moving anything (window settings at start-up).</summary>
    public static Profile Peek()
    {
        Profile? p = null;
        try
        {
            string? path = Path();
            if (path is not null && File.Exists(path)) p = FromJson(File.ReadAllText(path));
        }
        catch (Exception) { }
        p ??= new Profile();
        p.Sanitize();
        return p;
    }

    /// <summary>Loads the save. A broken file is never dropped in silence: it is kept
    /// next to the save, the backup is restored if there is one, and the
    /// returned message tells the player what happened.</summary>
    public static (Profile profile, string? warning) Load()
    {
        string? path = Path();
        if (path is null)
        {
            var p = new Profile();
            p.Sanitize();
            return (p, null);
        }
        return LoadFrom(path);
    }

    public static (Profile profile, string? warning) LoadFrom(string path)
    {
        string backup = BackupPath(path);
        Profile p;
        string? warning = null;
        string? text = null;
        try { text = File.ReadAllText(path); }
        catch (FileNotFoundException) { }
        catch (DirectoryNotFoundException) { }
        catch (Exception e)
        {
            // the file is there but cannot be read: never write over it
            return (Unsaved(), $"Impossible de lire le profil ({e.Message}). La partie ne sera pas enregistrée.");
        }
        if (text is null)
        {
            var b = ReadProfile(backup);
            if (b is not null) warning = "Profil introuvable : la sauvegarde précédente a été restaurée.";
            p = b ?? new Profile();
        }
        else if (TryParse(text) is { } ok) p = ok;
        else
        {
            // keep the broken file for the player, then try the backup
            // never over an older broken file
            long stamp = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
            string kept = $"{path}.corrupt-{stamp}";
            for (int k = 1; File.Exists(kept); k++) kept = $"{path}.corrupt-{stamp}-{k}";
            try { File.Move(path, kept); }
            catch (Exception)
            {
                return (Unsaved(), $"Profil endommagé et impossible à mettre de côté ({path}). La partie ne sera pas enregistrée.");
            }
            var b = ReadProfile(backup);
            warning = b is not null
                ? $"Profil endommagé : la sauvegarde précédente a été restaurée. Le fichier endommagé est gardé ici : {kept}"
                : $"Profil illisible et aucune sauvegarde valide : un nouveau profil a été créé. L'ancien fichier est gardé ici : {kept}";
            p = b ?? new Profile();
        }
        p.Sanitize();
        if (warning is not null) p.SaveTo(path);
        return (p, warning);
    }

    static Profile Unsaved()
    {
        var p = new Profile { NoSave = true };
        p.Sanitize();
        return p;
    }

    static string BackupPath(string path) => System.IO.Path.ChangeExtension(path, ".json.bak");

    static Profile? TryParse(string text)
    {
        try { return FromJson(text); }
        catch (JsonException) { return null; }
    }

    static Profile? ReadProfile(string path)
    {
        try { return TryParse(File.ReadAllText(path)); }
        catch (Exception) { return null; }
    }

    /// <summary>Reads a save of any version: older files are migrated first.</summary>
    public static Profile? FromJson(string text)
    {
        var node = JsonNode.Parse(text) ?? throw new JsonException("empty profile");
        Migrate(node);
        return node.Deserialize<Profile>(Json);
    }

    /// <summary>Brings an older save up to ProfileVersion, in place:
    /// - 1 to 2: lap records were "map-car"; they keep their time under
    ///   "map-car-?????-?" (parts unknown), shown in the leaderboards only.
    ///   Loadouts are made from the fitted parts by Sanitize.</summary>
    public static void Migrate(JsonNode node)
    {
        if (node is not JsonObject obj) return;
        int version = obj["version"] is JsonValue v && v.TryGetValue(out int n) ? n : 1;
        if (version < 2 && obj["records"] is JsonObject records)
        {
            var old = records.ToList();
            records.Clear();
            foreach (var (k, t) in old)
            {
                var parts = k.Split('-');
                bool plain = parts.Length == 2 && parts.All(p => p.Length > 0 && p.All(char.IsAsciiDigit));
                records[plain ? $"{k}-?????-?" : k] = t?.DeepClone();
            }
        }
        obj["version"] = ProfileVersion;
    }
    public string ToJson() => JsonSerializer.Serialize(this, Json);

    /// <summary>Writes the save; null when done, else why it failed.</summary>
    public string? Save()
    {
        string? path = Path();
        return path is null ? "aucun dossier de données" : SaveTo(path);
    }

    /// <summary>Writes the save; the previous version becomes the backup (`profile.json.bak`).</summary>
    public string? SaveTo(string path)
    {
        if (NoSave) return "le profil n'a pas pu être lu au démarrage";
        try
        {
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            string text = ToJson();
            if (File.Exists(path))
            {
                try { File.Copy(path, BackupPath(path), true); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return $"sauvegarde de secours : {e.Message}"; }
            }
            // write then rename, so a crash never leaves half a file
            string tmp = System.IO.Path.ChangeExtension(path, ".json.tmp");
            File.WriteAllText(tmp, text);
            File.Move(tmp, path, true);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return e.Message; }
    }

    /// <summary>Repairs values a hand-edited or older file may get wrong.</summary>
    public void Sanitize()
    {
        Garage ??= [];
        while (Garage.Count < 3) Garage.Add(new CarSave());
        if (Garage.Count > 3) Garage.RemoveRange(3, Garage.Count - 3);
        for (int k = 0; k < Garage.Count; k++)
        {
            var c = Garage[k] ??= new CarSave();
            c.Levels = Fit(c.Levels);
            c.Equipped = Fit(c.Equipped);
            for (int i = 0; i < Cars.PartCount; i++)
            {
                c.Levels[i] = Math.Clamp(c.Levels[i], 0, Cars.MaxLevel);
                c.Equipped[i] = Math.Clamp(c.Equipped[i], 0, c.Levels[i]);
            }
            c.Color = ((c.Color % Cars.Paints.Length) + Cars.Paints.Length) % Cars.Paints.Length;
            c.Loadouts ??= [];
            c.Loadouts.RemoveAll(l => l is null);
            if (c.Loadouts.Count == 0) c.Loadouts = Loadout.Defaults(c.Equipped);
            if (c.Loadouts.Count > Loadouts) c.Loadouts.RemoveRange(Loadouts, c.Loadouts.Count - Loadouts);
            while (c.Loadouts.Count < Loadouts) c.Loadouts.Add(Loadout.Defaults(c.Equipped)[c.Loadouts.Count]);
            foreach (var l in c.Loadouts)
            {
                l.Equipped = Fit(l.Equipped);
                for (int i = 0; i < Cars.PartCount; i++) l.Equipped[i] = Math.Clamp(l.Equipped[i], 0, c.Levels[i]);
                l.Tune = Math.Clamp(l.Tune, 0, Cars.Tunes.Length - 1);
                l.Name = CleanName(l.Name);
            }
            c.Active = Math.Clamp(c.Active, 0, Loadouts - 1);
            c.Equipped = (int[])c.Loadouts[c.Active].Equipped.Clone();
        }
        Version = ProfileVersion;
        Records ??= new(StringComparer.Ordinal);
        foreach (var k in Records.Where(r => !float.IsFinite(r.Value) || r.Value <= 0f).Select(r => r.Key).ToList()) Records.Remove(k);
        Leaderboards ??= new(StringComparer.Ordinal);
        foreach (var b in Leaderboards.Values)
        {
            b.Label ??= "";
            b.Scores ??= [];
            b.Scores.RemoveAll(sc => sc is null || !float.IsFinite(sc.Total) || !float.IsFinite(sc.Best));
            if (b.Scores.Count > LeaderboardSize) b.Scores.RemoveRange(LeaderboardSize, b.Scores.Count - LeaderboardSize);
            foreach (var sc in b.Scores)
            {
                sc.Car = Math.Clamp(sc.Car, 0, 2);
                sc.Tune = Math.Clamp(sc.Tune, 0, Cars.Tunes.Length - 1);
                sc.Levels = Fit(sc.Levels);
                sc.Name ??= "";
            }
        }
        Car = Math.Clamp(Car, 0, 2);
        Money = Math.Max(Money, 0);
        var s = Settings ??= new Settings();
        s.Quality = Math.Clamp(s.Quality, 0, 2);
        s.MasterVolume = Math.Clamp(s.MasterVolume, 0f, 1f);
        s.EngineVolume = Math.Clamp(s.EngineVolume, 0f, 1f);
        s.EffectsVolume = Math.Clamp(s.EffectsVolume, 0f, 1f);
        s.SteerSensitivity = Math.Clamp(s.SteerSensitivity, 0f, 1f);
        s.Assist = Math.Clamp(s.Assist, 0f, 1f);
        s.Deadzone = Math.Clamp(s.Deadzone, 0f, 0.5f);
        s.Resolution = Math.Clamp(s.Resolution, 0, Settings.Resolutions.Length - 1);
        s.Fov = float.IsFinite(s.Fov) ? Math.Clamp(s.Fov, 45f, 90f) : 55f;
        s.ViewDistance = Math.Clamp(s.ViewDistance, 0, 2);
        s.PadSensitivity = float.IsFinite(s.PadSensitivity) ? Math.Clamp(s.PadSensitivity, 0f, 1f) : 0.5f;
        s.Keys = Controls.SanitizeKeys(s.Keys);
        s.PadButtons = Controls.SanitizeButtons(s.PadButtons);
        int axes = Controls.Axes.Length;
        s.WheelAxis = Math.Clamp(s.WheelAxis, 0, axes - 1);
        s.ThrottleAxis = Math.Clamp(s.ThrottleAxis, 0, axes - 1);
        s.BrakeAxis = Math.Clamp(s.BrakeAxis, 0, axes - 1);
        s.WheelRange = float.IsFinite(s.WheelRange) ? Math.Clamp(s.WheelRange, 0.2f, 1f) : 0.5f;
        s.Rumble = float.IsFinite(s.Rumble) ? Math.Clamp(s.Rumble, 0f, 1f) : 0.7f;
        LastHost ??= "127.0.0.1";
        Name = CleanName(Name);
    }

    static int[] Fit(int[]? a)
    {
        var r = new int[Cars.PartCount];
        if (a is not null) Array.Copy(a, r, Math.Min(a.Length, r.Length));
        return r;
    }

    /// <summary>Key of a lap record: circuit layout (Layout.TrackKey), car, fitted levels and preparation.</summary>
    public static string RecordKey(string track, int car, int[] levels, int tune) =>
        $"{track}-{car}-{string.Concat(levels.Select(v => (char)('0' + Math.Min(v, 9))))}-{tune}";

    public float? Record(string key) => Records.TryGetValue(key, out float t) ? t : null;

    /// <summary>Stores a lap time; true when it beats the old record.</summary>
    public bool OfferRecord(string key, float time)
    {
        if (Records.TryGetValue(key, out float b) && time >= b) return false;
        Records[key] = time;
        return true;
    }

    /// <summary>The best lap on a circuit layout with a car, whatever the parts.</summary>
    public float? BestRecord(string track, int car)
    {
        string prefix = $"{track}-{car}-";
        float? best = null;
        foreach (var (k, t) in Records)
            if (k.StartsWith(prefix, StringComparison.Ordinal)) best = best is { } b ? MathF.Min(b, t) : t;
        return best;
    }

    /// <summary>Puts a result in its leaderboard; returns its rank (1 = best) if it made the list.</summary>
    public int? OfferScore(string key, string label, bool byLap, Score score)
    {
        if (!Leaderboards.TryGetValue(key, out var board)) Leaderboards[key] = board = new Board();
        board.Label = label;
        board.ByLap = byLap;
        board.Scores.Add(score);
        // a stable sort, as in the Rust port
        var sorted = byLap
            ? board.Scores.OrderBy(sc => sc.Best).ToList()
            : board.Scores.OrderBy(sc => sc.Position).ThenBy(sc => sc.Total).ToList();
        board.Scores = sorted.Take(LeaderboardSize).ToList();
        int k = board.Scores.IndexOf(score);
        return k < 0 ? null : k + 1;
    }

    /// <summary>Folder of the ghost laps, next to the save.</summary>
    public static string? GhostDir() => Path() is { } p ? System.IO.Path.Combine(System.IO.Path.GetDirectoryName(p)!, "ghosts") : null;

    /// <summary>Player names: printable, at most 16 characters, never empty.</summary>
    public static string CleanName(string? name)
    {
        var sb = new StringBuilder();
        int count = 0;
        foreach (var r in (name ?? "").EnumerateRunes())
        {
            if (Rune.IsControl(r)) continue;
            if (count++ == 16) break;
            sb.Append(r.ToString());
        }
        string s = sb.ToString().Trim();
        return s.Length == 0 ? "Pilote" : s;
    }
}
