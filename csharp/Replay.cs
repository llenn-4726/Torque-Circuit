// Ghost laps and race replays: car poses sampled 20 times a second.
// A ghost is one lap of one car, saved next to the profile for the lap
// records; a recording is the whole race, kept in memory for the replay.
// JSON shapes shared with the Rust port.
// Port twin: ../rust/src/replay.rs.

using System.Numerics;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace TorqueCircuit;

/// <summary>One lap of one car.</summary>
public sealed class Ghost
{
    /// <summary>Seconds between two samples.</summary>
    public const float SampleEvery = 0.05f;
    /// <summary>Ghost file format.</summary>
    public const int GhostVersion = 1;
    /// <summary>A recording stops growing after this long (seconds): 20 minutes.</summary>
    public const float MaxRecording = 1200f;

    public int Version { get; set; }
    public int Car { get; set; }
    public int Paint { get; set; }
    /// <summary>lap time (s)</summary>
    public float Lap { get; set; }
    /// <summary>[x, z, heading, steer] every SampleEvery seconds from the line</summary>
    public List<float[]> Samples { get; set; } = [];
    /// <summary>lap time when each track segment was first reached (-1: not reached)</summary>
    public List<float> Splits { get; set; } = [];

    static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        NumberHandling = JsonNumberHandling.AllowReadingFromString,
    };

    public string ToJson() => JsonSerializer.Serialize(this, Json);
    public static Ghost? FromJson(string text) => JsonSerializer.Deserialize<Ghost>(text, Json);

    /// <summary>Linear blend of two samples, the heading the short way round.</summary>
    static float[] Blend(float[] a, float[] b, float u) =>
        [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + AiDriver.WrapAngle(b[2] - a[2]) * u, a[3] + (b[3] - a[3]) * u];

    /// <summary>Position, heading and steer t seconds into the lap; null once the lap is over.</summary>
    public (Vector2 pos, float heading, float steer)? PoseAt(float t)
    {
        if (Samples.Count == 0 || t < 0f || t > Lap) return null;
        float f = t / SampleEvery;
        int k = Math.Min((int)f, Samples.Count - 1);
        int next = Math.Min(k + 1, Samples.Count - 1);
        var s = Blend(Samples[k], Samples[next], Math.Clamp(f - k, 0f, 1f));
        return (new Vector2(s[0], s[1]), s[2], s[3]);
    }

    /// <summary>Lap time when the ghost was at segment index plus t of the next one.</summary>
    public float? TimeAt(int index, float t)
    {
        int n = Splits.Count;
        if (n == 0 || index < 0) return null;
        float a = Splits[index % n];
        float b = Splits[(index + 1) % n];
        if (a < 0f) return null;
        // the segment after the last one is the line again: the end of the lap
        if ((index + 1) % n == 0 || b < a) b = Lap;
        return a + (b - a) * Math.Clamp(t, 0f, 1f);
    }

    public static string? PathOf(string key) => Profile.GhostDir() is { } d ? System.IO.Path.Combine(d, key + ".json") : null;

    public static Ghost? Load(string key)
    {
        try
        {
            if (PathOf(key) is not { } path || !File.Exists(path)) return null;
            var g = FromJson(File.ReadAllText(path));
            return g is not null && g.Version == GhostVersion && g.Samples.Count > 0 && g.Samples.All(s => s is { Length: 4 }) && g.Lap > 0f ? g : null;
        }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { return null; }
    }

    /// <summary>Writes the ghost (write then rename, like the profile); null when done, else why it failed.</summary>
    public string? Save(string key)
    {
        if (PathOf(key) is not { } path) return "aucun dossier de données";
        try
        {
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            // short numbers: the file stays small (about 30 kB a minute)
            var g = new Ghost
            {
                Version = Version, Car = Car, Paint = Paint, Lap = Lap, Splits = Splits,
                Samples = Samples.Select(s => s.Select(v => MathF.Round(v * 1000f, MidpointRounding.AwayFromZero) / 1000f).ToArray()).ToList(),
            };
            string tmp = System.IO.Path.ChangeExtension(path, ".json.tmp");
            File.WriteAllText(tmp, g.ToJson());
            File.Move(tmp, path, true);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return e.Message; }
    }
}

/// <summary>Records the lap in progress of one car.</summary>
public sealed class LapRecorder
{
    public List<float[]> Samples = [];
    public List<float> Splits = [];
    float timer;

    public void Start(int segments)
    {
        Samples = [];
        Splits = Enumerable.Repeat(-1f, segments).ToList();
        timer = 0f;
    }

    /// <summary>t: time into the lap; index: the car's segment.</summary>
    public void Push(float t, int index, Vector2 pos, float heading, float steer)
    {
        if (Splits.Count == 0) return;
        if (index >= 0 && index < Splits.Count && Splits[index] < 0f) Splits[index] = t;
        while (timer <= t && timer < Ghost.MaxRecording)
        {
            Samples.Add([pos.X, pos.Y, heading, steer]);
            timer += Ghost.SampleEvery;
        }
    }

    public Ghost Finish(int car, int paint, float lap) =>
        new() { Version = Ghost.GhostVersion, Car = car, Paint = paint, Lap = lap, Samples = [.. Samples], Splits = [.. Splits] };
}

/// <summary>One car in one sample of a recording.</summary>
public struct Frame
{
    public Vector2 Pos;
    public float Heading, Steer, Roll, Pitch, Speed;
    public bool Braking;
}

/// <summary>The whole race: every car, every SampleEvery seconds of the race clock.</summary>
public sealed class Recording
{
    /// <summary>race clock of the first sample</summary>
    public float Start;
    public readonly List<Frame[]> Frames = [];

    public float Duration => Math.Max(Frames.Count - 1, 0) * Ghost.SampleEvery;

    /// <summary>Clock time t after the start: car's frame, blended.</summary>
    public Frame? FrameAt(float t, int car)
    {
        if (Frames.Count == 0) return null;
        float f = MathF.Max(t / Ghost.SampleEvery, 0f);
        int k = Math.Min((int)f, Frames.Count - 1);
        int next = Math.Min(k + 1, Frames.Count - 1);
        if (car < 0 || car >= Frames[k].Length || car >= Frames[next].Length) return null;
        var (a, b) = (Frames[k][car], Frames[next][car]);
        float u = Math.Clamp(f - k, 0f, 1f);
        return new Frame
        {
            Pos = a.Pos + (b.Pos - a.Pos) * u,
            Heading = a.Heading + AiDriver.WrapAngle(b.Heading - a.Heading) * u,
            Steer = a.Steer + (b.Steer - a.Steer) * u,
            Roll = a.Roll + (b.Roll - a.Roll) * u,
            Pitch = a.Pitch + (b.Pitch - a.Pitch) * u,
            Speed = a.Speed + (b.Speed - a.Speed) * u,
            Braking = u < 0.5f ? a.Braking : b.Braking,
        };
    }
}
