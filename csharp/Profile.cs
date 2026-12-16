// The player's save: money, garage (upgrades bought and fitted, paint),
// settings and lap records. JSON file shared with the Rust port.
// Port twin: ../rust/src/profile.rs.

using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace TorqueCircuit;

public sealed class CarSave
{
    /// <summary>highest level bought, per part (0..3)</summary>
    public int[] Levels { get; set; } = new int[Cars.PartCount];
    /// <summary>level fitted, per part (0..Levels[i])</summary>
    public int[] Equipped { get; set; } = new int[Cars.PartCount];
    public int Color { get; set; }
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

    /// <summary>Window sizes offered in the settings.</summary>
    public static readonly (int w, int h)[] Resolutions = [(1280, 720), (1366, 768), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160)];

    public Handling Handling() => new(SteerSensitivity, Assist);
}

public sealed class Profile
{
    public const int StartMoney = 1500;

    public int Version { get; set; } = 1;
    public string Name { get; set; } = "Pilote";
    public int Money { get; set; } = StartMoney;
    /// <summary>car chosen in the garage</summary>
    public int Car { get; set; }
    public List<CarSave> Garage { get; set; } = Cars.Specs.Select(s => new CarSave { Color = s.DefaultPaint }).ToList();
    public Settings Settings { get; set; } = new();
    /// <summary>best lap per "map-car", in seconds</summary>
    public SortedDictionary<string, float> Records { get; set; } = new(StringComparer.Ordinal);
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

    public static Profile? FromJson(string text) => JsonSerializer.Deserialize<Profile>(text, Json);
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
        Records ??= new(StringComparer.Ordinal);
        LastHost ??= "127.0.0.1";
        Name = CleanName(Name);
    }

    static int[] Fit(int[]? a)
    {
        var r = new int[Cars.PartCount];
        if (a is not null) Array.Copy(a, r, Math.Min(a.Length, r.Length));
        return r;
    }

    public static string RecordKey(int map, int car) => $"{map}-{car}";

    public float? Record(int map, int car) => Records.TryGetValue(RecordKey(map, car), out float t) ? t : null;

    /// <summary>Stores a lap time; true when it beats the old record.</summary>
    public bool OfferRecord(int map, int car, float time)
    {
        string key = RecordKey(map, car);
        if (Records.TryGetValue(key, out float b) && time >= b) return false;
        Records[key] = time;
        return true;
    }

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
