// Online races: the host checks the other players instead of trusting them.
// From the states it receives, it rejects impossible moves (teleports,
// speeds no car can reach), follows each car through the checkpoints in
// order, counts the laps and times the finish with its own clock. The host
// then sends the official progress and finish times to everybody.
// Port twin: ../rust/src/referee.rs.

using System.Numerics;

namespace TorqueCircuit;

/// <summary>What the host does with a state it received.</summary>
public abstract record Verdict
{
    /// <summary>a believable state: relay it with this official progress</summary>
    public sealed record Accept(float Progress) : Verdict;
    /// <summary>a believable state that completes the race</summary>
    public sealed record Finished(float Progress, float Time) : Verdict;
    /// <summary>an impossible move: do not relay it</summary>
    public sealed record Drop : Verdict;
    /// <summary>too many impossible moves</summary>
    public sealed record Kick : Verdict;
}

public sealed class Referee
{
    /// <summary>Margin over the fastest the car could go with every upgrade.</summary>
    internal const float SpeedMargin = 1.25f;
    /// <summary>Distance always allowed between two states (m): network jitter, collisions.</summary>
    internal const float Slack = 10f;
    /// <summary>Distance a car may creep from its grid box before the start (m).</summary>
    internal const float GridSlack = 4f;
    /// <summary>Impossible states before the player is sent away.</summary>
    public const int MaxStrikes = 15;

    sealed class Judged
    {
        public byte Id;
        public Vector2 Grid, Pos;
        public float Seen = -10f, T;
        public int Index, NextCp, LastCpIndex, LapsDone, Strikes;
        public bool Started;
        public float? Finish;
        public float Vmax;
    }

    readonly Track track;
    readonly int laps;
    readonly List<Judged> cars = [];

    /// <summary>`players` in grid order, as in the start message (player 0, the host, is not checked).</summary>
    public Referee(int map, Layout layout, int laps, IReadOnlyList<PlayerInfo> players)
    {
        var m = Maps.All[Math.Min(map, Maps.Count - 1)];
        track = Track.ForMap(m, layout);
        this.laps = laps;
        for (int slot = 0; slot < players.Count; slot++)
        {
            var p = players[slot];
            if (p.Id == 0) continue;
            var (idx, lane) = World.GridSlot(track, slot);
            var grid = track.Lateral(idx, lane);
            var spec = Cars.Specs[Math.Clamp(p.Car, 0, 2)];
            float top = Cars.Measure(Cars.BuildParams(spec, Enumerable.Repeat(Cars.MaxLevel, Cars.PartCount).ToArray(), new Handling())).TopSpeedKmh / 3.6f;
            cars.Add(new Judged { Id = p.Id, Grid = grid, Pos = grid, Index = track.Locate(grid).Index, LastCpIndex = idx, Vmax = top * SpeedMargin });
        }
    }

    /// <summary>Judges the state of player `id` at position `pos`, received at race time `clock`
    /// (negative during the countdown).</summary>
    public Verdict Observe(byte id, Vector2 pos, float clock)
    {
        int n = track.Len;
        var c = cars.Find(c => c.Id == id);
        if (c is null) return new Verdict.Drop();
        if (!V2.Finite(pos)) return Strike(c);
        float elapsed = MathF.Max(clock - c.Seen, 0f);
        bool plausible;
        if (clock < 0f)
        {
            // the cars wait on the grid until the lights go out
            plausible = Vector2.Distance(pos, c.Grid) <= GridSlack;
        }
        else
        {
            float reach = c.Vmax * elapsed + Slack;
            // "back on the road" puts the car at its last checkpoint; the car may
            // have passed the next one a moment before the host saw it
            bool Near(int i) => Vector2.Distance(pos, track.Center[i % n]) <= track.Width * 0.5f + 6f;
            int next = track.CheckpointIndex(c.NextCp);
            bool respawn = Near(c.LastCpIndex) || (Near(next) && Vector2.Distance(c.Pos, track.Center[next]) < 60f);
            plausible = Vector2.Distance(pos, c.Pos) <= reach || respawn;
        }
        if (!plausible) return Strike(c);
        c.Pos = pos;
        c.Seen = MathF.Max(clock, c.Seen);
        var tp = track.LocateNear(pos, c.Index);
        c.Index = tp.Index;
        c.T = tp.T;
        if (c.Finish.HasValue) return new Verdict.Accept(laps + 0.01f);

        // checkpoints in order, as in Race.UpdateLaps
        float? finished = null;
        if (clock >= 0f)
        {
            int cpIndex = track.CheckpointIndex(c.NextCp);
            int rel = (tp.Index + n - cpIndex) % n;
            if (rel < 10 && tp.Dist < track.Width * 0.5f + 14f)
            {
                c.LastCpIndex = cpIndex;
                if (c.NextCp == 0)
                {
                    if (!c.Started) c.Started = true;
                    else
                    {
                        c.LapsDone++;
                        if (c.LapsDone >= laps)
                        {
                            c.Finish = clock;
                            finished = clock;
                        }
                    }
                }
                c.NextCp = (c.NextCp + 1) % Track.Checkpoints;
            }
        }
        float frac = (c.Index + c.T) / n;
        float progress = c.Finish.HasValue ? laps + 0.01f : c.Started ? c.LapsDone + frac : frac - 1f;
        return finished is float time ? new Verdict.Finished(progress, time) : new Verdict.Accept(progress);
    }

    static Verdict Strike(Judged c) => ++c.Strikes >= MaxStrikes ? new Verdict.Kick() : new Verdict.Drop();
}
