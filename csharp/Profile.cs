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

    /// <summary>Loads the save, or a fresh profile when there is none (or it is broken).</summary>
    public static Profile Load()
    {
        Profile p;
        try
        {
            string? path = Path();
            p = path is not null && File.Exists(path) ? FromJson(File.ReadAllText(path)) ?? new Profile() : new Profile();
        }
        catch (Exception) { p = new Profile(); }
        p.Sanitize();
        return p;
    }

    public static Profile? FromJson(string text) => JsonSerializer.Deserialize<Profile>(text, Json);
    public string ToJson() => JsonSerializer.Serialize(this, Json);

    public void Save()
    {
        string? path = Path();
        if (path is null) return;
        try
        {
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            // write then rename, so a crash never leaves half a file
            string tmp = path + ".tmp";
            File.WriteAllText(tmp, ToJson());
            File.Move(tmp, path, true);
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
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
