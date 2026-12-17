// Race HUD: position, laps and times, sectors and live gap to the best lap,
// standings, braking hint, weather, minimap, speedometer, countdown and
// short messages.
// Port twin: ../rust/src/hud.rs.

using System.Numerics;
using Raylib_cs;
using static Raylib_cs.Raylib;
using static TorqueCircuit.Gfx;

namespace TorqueCircuit;

public sealed class Hud
{
    static readonly Color Gold = Rgba(1f, 0.82f, 0.25f, 1f);
    static readonly Color Green = Rgba(0.4f, 1f, 0.55f, 1f);
    static readonly Color Red = Rgba(1f, 0.3f, 0.25f, 1f);
    static readonly Color LightGray = Rgba(0.78f, 0.78f, 0.78f, 1f);
    /// <summary>Best sector of the session.</summary>
    static readonly Color Purple = Rgba(0.78f, 0.45f, 1f, 1f);

    sealed class Popup(string text, Color color)
    {
        public readonly string Text = text;
        public readonly Color Color = color;
        public float Age;
    }

    readonly List<Popup> popups = [];
    float goTimer;
    /// <summary>training: highest speed reached (km/h)</summary>
    float topSpeed;

    /// <summary>"1er", "2e", "3e"...</summary>
    public static string Ordinal(int n) => n == 1 ? "1er" : $"{n}e";

    void Add(string text, Color color)
    {
        popups.Add(new Popup(text, color));
        if (popups.Count > 3) popups.RemoveAt(0);
    }

    /// <summary>Turns race events into messages; record is true when the lap beat the saved record.</summary>
    public void OnEvents(Race race, float dt, bool record)
    {
        foreach (var p in popups) p.Age += dt;
        popups.RemoveAll(p => p.Age >= 2.2f);
        goTimer += dt;
        if (race.Player is not int me) return;
        topSpeed = MathF.Max(topSpeed, race.Entrants[me].Car.Speed * 3.6f);
        foreach (var ev in race.Events)
        {
            switch (ev)
            {
                case RaceEvent.Go:
                    goTimer = 0f;
                    break;
                case RaceEvent.Lap lap when lap.Entrant == me:
                {
                    var e = race.Entrants[me];
                    if (record) Add($"RECORD DU TOUR  {FmtTime(lap.Time)}", Rgba(1f, 0.4f, 0.9f, 1f));
                    else if (lap.Best) Add($"MEILLEUR TOUR  {FmtTime(lap.Time)}", Green);
                    else Add($"TOUR  {FmtTime(lap.Time)}", Color.White);
                    if (!e.FinishTime.HasValue && e.LapsDone + 1 == race.Laps && race.Laps > 1) Add("DERNIER TOUR", Gold);
                    break;
                }
                case RaceEvent.Finish fin when fin.Entrant == me:
                    if (race.Mode == Mode.TimeTrial) Add("SESSION TERMINÉE", Gold);
                    else Add($"ARRIVÉE : {Ordinal(race.PositionOf(me))}", Gold);
                    break;
            }
        }
    }

    /// <summary>Training: no clock, only what helps to feel the car.</summary>
    /// <summary>Sector times of the lap in progress (or the last one), coloured against
    /// the reference lap, and the live gap to it.</summary>
    static void DrawSectors(Race race, float cx, float y, float s)
    {
        if (race.Player is not int me) return;
        var e = race.Entrants[me];
        if (!e.Started) return;
        var reference = race.Reference();
        var ghost = reference is null ? null : race.GhostSectors(reference);
        // just after the line the new lap has no sector yet: show the last lap's
        bool fresh = race.SectorTimes.All(t => !t.HasValue);
        var shown = fresh || e.FinishTime.HasValue ? race.LastSectors : race.SectorTimes;
        float bw = 118f * s;
        float x0 = cx - bw * Race.Sectors * 0.5f;
        Panel(x0, y, bw * Race.Sectors, 52f * s, 0.5f);
        for (int k = 0; k < Race.Sectors; k++)
        {
            float x = x0 + bw * k;
            Text($"S{k + 1}", x + 10f * s, y + 20f * s, 15f * s, WithAlpha(Color.White, 0.6f));
            if (shown[k] is not float t)
            {
                TextRight("--.---", x + bw - 10f * s, y + 42f * s, 20f * s, WithAlpha(Color.White, 0.4f));
                continue;
            }
            bool best = race.BestSectors[k] is float b && MathF.Abs(b - t) < 1e-4f;
            Color col = best && !fresh ? Purple
                : ghost?[k] is float g ? (t <= g ? Green : Gold)
                : Color.White;
            if (fresh) col = WithAlpha(col, 0.55f);
            TextRight(t.ToString("0.000", System.Globalization.CultureInfo.InvariantCulture), x + bw - 10f * s, y + 42f * s, 20f * s, col);
        }
        if (race.LiveDelta() is float d && reference is not null)
        {
            var col = d <= 0f ? Green : Red;
            string what = ReferenceEquals(race.RecordGhost, reference) ? "record" : "meilleur tour";
            TextCenter($"{(d <= 0f ? "−" : "+")}{MathF.Abs(d).ToString("0.00", System.Globalization.CultureInfo.InvariantCulture)}", cx, y + 92f * s, 34f * s, col);
            TextCenter($"écart au {what}", cx, y + 112f * s, 15f * s, WithAlpha(Color.White, 0.6f));
        }
    }

    /// <summary>Next corner: distance, advised speed, and "FREINEZ" when it is time.</summary>
    static void DrawCornerHint(Race race, float cx, float y, float s)
    {
        if (race.NextCorner() is not { } c || race.Player is not int me) return;
        float kmh = race.Entrants[me].Car.Speed * 3.6f;
        if (c.Dist > 260f || c.Dist < 0f) return;
        float pw = 300f * s;
        Panel(cx - pw * 0.5f, y, pw, 62f * s, 0.5f);
        string arrow = c.Left ? "◀" : "▶";
        TextCenter($"{arrow}  {c.Dist:0} m  ·  {c.Kmh:0} km/h", cx, y + 26f * s, 22f * s, Color.White);
        if (kmh > c.Kmh + 5f && c.BrakeIn <= 0f) TextCenter("FREINEZ", cx, y + 52f * s, 24f * s, Red);
        else if (kmh > c.Kmh + 5f && c.BrakeIn < 40f) TextCenter($"freinage dans {c.BrakeIn:0} m", cx, y + 52f * s, 20f * s, Gold);
    }

    /// <summary>Weather and how much grip the road has now, under the minimap.</summary>
    static void DrawWeather(Race race, float x, float y, float w)
    {
        var wt = race.Weather;
        if (wt.Kind == 0) return;
        float s = Math.Clamp(GetScreenHeight() / 900f, 0.7f, 1.6f);
        Panel(x, y, w, 70f * s, 0.5f);
        bool loose = race.World.Map.Road.Loose > 0.5f;
        string state = wt.Rain > 0.05f ? "pluie" : wt.Wet > 0.5f ? "piste mouillée" : wt.Wet > 0.1f ? "piste humide" : "piste sèche";
        Text($"{Race.Weathers[Math.Clamp(wt.Kind, 0, Race.Weathers.Length - 1)]} · {state}", x + 12f * s, y + 21f * s, 16f * s, Color.White);
        float line = wt.Grip(true, loose), off = wt.Grip(false, loose);
        Text($"Adhérence trajectoire : {line * 100f:0} %", x + 12f * s, y + 42f * s, 14f * s, WithAlpha(Color.White, 0.7f));
        Text($"Adhérence ailleurs : {off * 100f:0} %", x + 12f * s, y + 61f * s, 14f * s, WithAlpha(Color.White, 0.7f));
    }

    void DrawTraining(Race race, int me, Color accent, float s, float pw)
    {
        var e = race.Entrants[me];
        Panel(16f * s, 16f * s, pw, 170f * s, 0.55f);
        float x = 30f * s;
        Text("ENTRAÎNEMENT", x, 50f * s, 24f * s, accent);
        string F0(float v) => v.ToString("0", System.Globalization.CultureInfo.InvariantCulture);
        (string label, string value)[] rows =
        [
            ("VITESSE", $"{F0(e.Car.Speed * 3.6f)} km/h"),
            ("VITESSE MAX", $"{F0(topSpeed)} km/h"),
            ("DÉRIVE", $"{F0(e.Car.Speed > 3f ? MathF.Abs(e.Car.SlipAngle()) * 180f / MathF.PI : 0f)}°"),
            ("ACCÉL. LATÉRALE", $"{(MathF.Abs(e.Car.AccelLat) / 9.81f).ToString("0.00", System.Globalization.CultureInfo.InvariantCulture)} g"),
        ];
        for (int k = 0; k < rows.Length; k++)
        {
            float y = (102f + k * 22f) * s;
            Text(rows[k].label, x, y, 18f * s, WithAlpha(Color.White, 0.75f));
            TextRight(rows[k].value, 16f * s + pw - 14f * s, y, 20f * s, Color.White);
        }
    }

    public void Draw(Race race, float? record, bool showFps)
    {
        float w = GetScreenWidth(), h = GetScreenHeight();
        float s = Math.Clamp(h / 900f, 0.7f, 1.6f);
        if (race.Player is not int me) return;
        var e = race.Entrants[me];
        var accent = World.MapAccent(race.World.Map);

        float pw = 300f * s;
        if (race.Mode == Mode.Training)
        {
            DrawTraining(race, me, accent, s, pw);
            DrawMinimap(race, w - 250f * s, 16f * s, 234f * s);
            DrawWeather(race, w - 250f * s, 262f * s, 234f * s);
            DrawSpeedometer(race, w - 160f * s, h - 150f * s, 125f * s);
            if (race.Opts.Markers) DrawCornerHint(race, w * 0.5f, h - 130f * s, s);
            if (e.WrongWay) TextCenter("SENS INVERSE", w * 0.5f, h * 0.6f, 46f * s, Red);
            else if (e.OffRoad && e.Car.Speed > 3f && !race.World.Map.Barriers) TextCenter("HORS PISTE", w * 0.5f, h * 0.6f, 36f * s, Gold);
            Text($"Échap : menu   {race.KeyHints.camera} : caméra ({Race.CameraNames[race.CamMode]})   {race.KeyHints.respawn} : replacer", 18f * s, h - 16f * s, 16f * s, WithAlpha(Color.White, 0.55f));
            if (showFps) TextRight($"{GetFPS()} i/s · {race.World.Drawn.shown}/{race.World.Drawn.all} blocs", w - 18f * s, h - 290f * s, 18f * s, WithAlpha(Color.White, 0.6f));
            return;
        }

        // --- top left: position, lap, times
        Panel(16f * s, 16f * s, pw, 170f * s, 0.55f);
        float x = 30f * s;
        if (race.Mode == Mode.TimeTrial) Text("CONTRE-LA-MONTRE", x, 50f * s, 24f * s, accent);
        else
        {
            int pos = race.PositionOf(me);
            Text(Ordinal(pos), x, 72f * s, 56f * s, pos == 1 ? Gold : Color.White);
            Text($"/ {race.Entrants.Count}", x + 95f * s, 70f * s, 26f * s, LightGray);
        }
        bool timed = race.Opts.Minutes > 0;
        string lapLabel = timed ? $"TOUR {e.LapsDone + 1}" : $"TOUR {Math.Min(e.LapsDone + 1, race.Laps)}/{race.Laps}";
        TextRight(lapLabel, 16f * s + pw - 14f * s, 50f * s, 24f * s, Color.White);
        float now = race.Clock < 0f ? 0f : e.FinishTime is float ft ? ft - MathF.Min(e.LapStart, ft) : race.Clock - e.LapStart;
        // a timed race shows the time left, then "last lap" once the flag is out
        (string, string, Color) clockRow;
        if (timed && !e.FinishTime.HasValue)
        {
            float left = race.Opts.Minutes * 60f - MathF.Max(race.Clock, 0f);
            clockRow = left > 0f ? ("RESTE", FmtTime(left), Color.White) : ("DERNIER TOUR", "--", Gold);
        }
        else clockRow = ("TEMPS", FmtTime(e.FinishTime ?? MathF.Max(race.Clock, 0f)), Color.White);
        (string label, string value, Color c)[] rows =
        [
            clockRow,
            ("TOUR", FmtTime(now), Color.White),
            ("MEILLEUR", e.BestLap is float b ? FmtTime(b) : "-:--.---", Green),
            ("RECORD", record is float r ? FmtTime(r) : "-:--.---", Rgba(1f, 0.55f, 0.9f, 1f)),
        ];
        for (int k = 0; k < rows.Length; k++)
        {
            float y = (102f + k * 22f) * s;
            Text(rows[k].label, x, y, 18f * s, WithAlpha(rows[k].c, 0.75f));
            TextRight(rows[k].value, 16f * s + pw - 14f * s, y, 20f * s, rows[k].c);
        }

        // --- left: standings
        if (race.Mode != Mode.TimeTrial)
        {
            var order = race.Standings();
            float rowH = 26f * s, top = 200f * s;
            Panel(16f * s, top, pw, rowH * order.Count + 14f * s, 0.45f);
            for (int k = 0; k < order.Count; k++)
            {
                int i = order[k];
                var en = race.Entrants[i];
                float y = top + 7f * s + rowH * (k + 0.75f);
                bool mine = i == me;
                if (mine) Rect(16f * s, y - rowH * 0.75f, pw, rowH, WithAlpha(accent, 0.25f));
                var (pr, pg, pb) = Cars.Paint(en.Setup.Paint);
                Rect(26f * s, y - 14f * s, 6f * s, 16f * s, new Color(pr, pg, pb, (byte)255));
                Text($"{k + 1}", 40f * s, y, 18f * s, k == 0 ? Gold : Color.White);
                string name = en.Setup.Driver == Driver.Remote ? $"{en.Setup.Name} ⇄" : en.Setup.Name;
                Text(name, 66f * s, y, 18f * s, mine ? Color.White : LightGray);
                float right = 16f * s + pw - 12f * s;
                if (en.FinishTime is float t)
                {
                    if (t < float.MaxValue) TextRight(FmtTime(t), right, y, 16f * s, Green);
                }
                else TextRight(Cars.Specs[en.Setup.Car].Name, right, y, 15f * s, WithAlpha(LightGray, 0.7f));
            }
        }

        DrawMinimap(race, w - 250f * s, 16f * s, 234f * s);
        DrawWeather(race, w - 250f * s, 262f * s, 234f * s);
        DrawSpeedometer(race, w - 160f * s, h - 150f * s, 125f * s);
        DrawSectors(race, w * 0.5f, 16f * s, s);
        if (race.Opts.Markers && !e.FinishTime.HasValue && race.Started) DrawCornerHint(race, w * 0.5f, h - 130f * s, s);

        // --- countdown and GO
        if (race.Clock < 0f)
        {
            int c = (int)MathF.Ceiling(-race.Clock);
            if (c <= 3)
            {
                float f = -race.Clock - (c - 1);
                TextCenter(c.ToString(), w * 0.5f, h * 0.36f, (90f + 50f * f) * s, WithAlpha(Color.White, Math.Clamp(f, 0.3f, 1f)));
            }
            else TextCenter("PRÊT ?", w * 0.5f, h * 0.36f, 60f * s, Color.White);
        }
        else if (goTimer < 1.2f && race.Clock < 2f)
        {
            float a = 1f - goTimer / 1.2f;
            TextCenter("GO !", w * 0.5f, h * 0.36f, (110f + 40f * goTimer) * s, WithAlpha(Green, a));
        }

        // --- messages
        for (int i = 0; i < popups.Count; i++)
        {
            var p = popups[i];
            float a = Math.Clamp(1f - p.Age / 2.2f, 0f, 1f) * MathF.Min(p.Age * 6f, 1f);
            TextCenter(p.Text, w * 0.5f, h * 0.27f + i * 42f * s - p.Age * 18f * s, 34f * s, WithAlpha(p.Color, a));
        }
        if (!e.FinishTime.HasValue && race.Clock > 0f)
        {
            if (e.WrongWay) TextCenter("SENS INVERSE", w * 0.5f, h * 0.6f, 46f * s, Red);
            else if (e.OffRoad && e.Car.Speed > 3f && !race.World.Map.Barriers) TextCenter("HORS PISTE", w * 0.5f, h * 0.6f, 36f * s, Gold);
        }
        if (e.FinishTime is float done && race.Mode != Mode.TimeTrial)
        {
            TextCenter($"ARRIVÉE  {Ordinal(race.PositionOf(me))}  ·  {FmtTime(done)}", w * 0.5f, h * 0.2f, 44f * s, Gold);
            TextCenter("Les autres pilotes terminent...  (Entrée : résultats)", w * 0.5f, h * 0.2f + 36f * s, 20f * s, LightGray);
        }

        Text($"Échap : pause   {race.KeyHints.camera} : caméra ({Race.CameraNames[race.CamMode]})   {race.KeyHints.respawn} : replacer", 18f * s, h - 16f * s, 16f * s, WithAlpha(Color.White, 0.55f));
        if (showFps) TextRight($"{GetFPS()} i/s · {race.World.Drawn.shown}/{race.World.Drawn.all} blocs", w - 18f * s, h - 290f * s, 18f * s, WithAlpha(Color.White, 0.6f));
    }

    /// <summary>Map seen from above, matching the world (x to the right, z down the screen flipped).</summary>
    static void DrawMinimap(Race race, float x0, float y0, float size)
    {
        Panel(x0, y0, size, size, 0.5f);
        var world = race.World;
        var span = world.Max - world.Min;
        float sc = (size - 28f) / MathF.Max(span.X, span.Y);
        var off = new Vector2((size - span.X * sc) * 0.5f, (size - span.Y * sc) * 0.5f);
        // world -x is screen right with this camera convention, as in the race view
        Vector2 Map(Vector2 p) => new(x0 + off.X + (world.Max.X - p.X) * sc, y0 + off.Y + (world.Max.Y - p.Y) * sc);
        var t = world.Track;
        int n = t.Len;
        float roadW = Math.Clamp(t.Width * sc, 3f, 8f);
        for (int i = 0; i < n; i++) DrawLineEx(Map(t.Center[i]), Map(t.Center[(i + 1) % n]), roadW + 2f, Rgba(0f, 0f, 0f, 0.6f));
        for (int i = 0; i < n; i++) DrawLineEx(Map(t.Center[i]), Map(t.Center[(i + 1) % n]), roadW, Rgba(0.85f, 0.86f, 0.9f, 0.95f));
        DrawLineEx(Map(t.Lateral(0, t.Width * 0.5f)), Map(t.Lateral(0, -t.Width * 0.5f)), 3f, Color.Black);
        DrawCircleV(Map(t.Center[0]), 2f, Color.White);
        int? me = race.Player;
        for (int i = race.Entrants.Count - 1; i >= 0; i--)
        {
            var e = race.Entrants[i];
            var (r, g, b) = Cars.Paint(e.Setup.Paint);
            var c = Map(e.Car.Pos);
            bool mine = me == i;
            float rad = mine ? 6.5f : 4.5f;
            DrawCircleV(c, rad + 1.5f, mine ? Color.White : Color.Black);
            DrawCircleV(c, rad, new Color(r, g, b, (byte)255));
        }
    }

    /// <summary>Round gauge: needle, speed in digits, gear, rev bar.</summary>
    static void DrawSpeedometer(Race race, float cx, float cy, float r)
    {
        if (race.Player is not int me) return;
        var e = race.Entrants[me];
        float kmh = e.Car.Speed * 3.6f;
        float max = MathF.Ceiling(e.TopKmh * 1.1f / 20f) * 20f;
        DrawCircleV(new(cx, cy), r + 10f, Rgba(0.02f, 0.03f, 0.06f, 0.6f));
        DrawRing(new(cx, cy), r + 9f, r + 11f, 0f, 360f, 64, Rgba(1f, 1f, 1f, 0.15f));
        // dial from 225° (0) to -45° (max), clockwise
        float Angle(float v) => MathF.PI * 1.25f - Math.Clamp(v / max, 0f, 1f) * MathF.PI * 1.5f;
        int ticks = (int)(max / 20f);
        for (int k = 0; k <= ticks; k++)
        {
            float a = Angle(k * 20f);
            float sn = MathF.Sin(a), cs = MathF.Cos(a);
            bool major = k % 2 == 0;
            float r0 = major ? r * 0.80f : r * 0.87f;
            DrawLineEx(new(cx + cs * r0, cy - sn * r0), new(cx + cs * r * 0.95f, cy - sn * r * 0.95f), major ? 3f : 1.5f, Rgba(1f, 1f, 1f, 0.8f));
            if (major)
            {
                float lr = r * 0.66f;
                TextCenter($"{k * 20}", cx + cs * lr, cy - sn * lr + 6f, r * 0.13f, WithAlpha(Color.White, 0.75f));
            }
        }
        var (gear, rpm) = Race.GearAndRpm(kmh, e.TopKmh, e.Car.Wheelspin);
        float na = Angle(kmh);
        DrawLineEx(new(cx, cy), new(cx + MathF.Cos(na) * r * 0.9f, cy - MathF.Sin(na) * r * 0.9f), 4f, Red);
        DrawCircleV(new(cx, cy), r * 0.09f, Rgba(0.15f, 0.15f, 0.18f, 1f));
        TextCenter($"{AiDriver.RoundAway(kmh):0}", cx, cy + r * 0.5f, r * 0.36f, Color.White);
        TextCenter("km/h", cx, cy + r * 0.68f, r * 0.13f, LightGray);
        var (vx, _) = e.Car.LocalVelocity();
        TextCenter(vx < -0.5f ? "R" : gear.ToString(), cx + r * 0.55f, cy + r * 0.12f, r * 0.3f, Gold);
        // rev bar under the dial
        float bw = r * 1.6f, bx = cx - bw * 0.5f, by = cy + r + 20f;
        Rect(bx, by, bw, 8f, Rgba(1f, 1f, 1f, 0.15f));
        Rect(bx, by, bw * rpm, 8f, rpm > 0.9f ? Red : Gold);
    }
}
