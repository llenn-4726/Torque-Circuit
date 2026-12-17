// Menu widgets: a list of rows (keyboard, gamepad and mouse), the map
// preview, the car turntable and the stat bars.
// Port twin: ../rust/src/ui.rs.

using System.Globalization;
using System.Numerics;
using System.Text;
using Raylib_cs;
using static Raylib_cs.Raylib;
using static TorqueCircuit.Gfx;

namespace TorqueCircuit;

/// <summary>One line of a menu: a label and, for settings, a value changed with left/right.</summary>
public sealed class Row(string label, string? value = null, bool enabled = true)
{
    public readonly string Label = label;
    public readonly string? Value = value;
    public bool Enabled = enabled;

    public static Row Button(string label) => new(label);
    public static Row Val(string label, string value) => new(label, value);
    public Row Disabled(bool off) { Enabled = !off; return this; }
}

public enum ActionKind { Adjust, Activate, Back }

/// <summary>A menu action: Adjust carries -1 (left) or +1 (right).</summary>
public readonly record struct UiAction(ActionKind Kind, int Dir = 0)
{
    public static UiAction Adjust(int d) => new(ActionKind.Adjust, d);
    public static readonly UiAction Activate = new(ActionKind.Activate);
    public static readonly UiAction Back = new(ActionKind.Back);
}

/// <summary>Selection state of a row list.</summary>
public sealed class Menu
{
    public int Sel;
    Vector2 lastMouse = new(-1f, -1f);
    /// <summary>row height at scale 1 (46 by default)</summary>
    public float RowHeight = 46f;

    /// <summary>Draws the rows in a column and returns the action of this frame, if any.</summary>
    public (int row, UiAction action)? Run(IReadOnlyList<Row> rows, float x, float y, float w, Nav nav)
    {
        float s = Ui.Scale();
        float rowH = RowHeight * s;
        int count = rows.Count;
        if (count == 0) return null;
        Sel = Math.Min(Sel, count - 1);
        int Step(int sel, int d)
        {
            int k = sel;
            for (int i = 0; i < count; i++)
            {
                k = ((k + d) % count + count) % count;
                if (rows[k].Enabled) break;
            }
            return k;
        }
        if (!rows[Sel].Enabled) Sel = Step(Sel, 1);
        (int, UiAction)? action = null;
        if (nav.Up) Sel = Step(Sel, -1);
        if (nav.Down) Sel = Step(Sel, 1);
        if (nav.Left && rows[Sel].Value is not null) action = (Sel, UiAction.Adjust(-1));
        if (nav.Right && rows[Sel].Value is not null) action = (Sel, UiAction.Adjust(1));
        if (nav.Ok) action = (Sel, rows[Sel].Value is not null ? UiAction.Adjust(1) : UiAction.Activate);
        if (nav.Back) action = (Sel, UiAction.Back);

        // mouse: hover selects, click activates (or steps a value on its arrows)
        var m = GetMousePosition();
        bool moved = Vector2.Distance(m, lastMouse) > 0.5f;
        lastMouse = m;
        for (int i = 0; i < count; i++)
        {
            var r = rows[i];
            float ry = y + i * rowH;
            bool inside = m.X >= x && m.X <= x + w && m.Y >= ry && m.Y < ry + rowH - 4f;
            if (!inside || !r.Enabled) continue;
            if (moved) Sel = i;
            if (IsMouseButtonPressed(MouseButton.Left))
            {
                Sel = i;
                action = (i, r.Value is not null ? UiAction.Adjust(m.X < x + w * 0.62f ? -1 : 1) : UiAction.Activate);
            }
        }

        for (int i = 0; i < count; i++)
        {
            var r = rows[i];
            float ry = y + i * rowH;
            bool selected = i == Sel;
            if (selected)
            {
                Rect(x, ry, w, rowH - 4f, WithAlpha(Ui.Accent, 0.85f));
                Rect(x, ry, 5f * s, rowH - 4f, Color.White);
            }
            else Rect(x, ry, w, rowH - 4f, Rgba(0.02f, 0.03f, 0.06f, 0.6f));
            var c = !r.Enabled ? WithAlpha(Ui.Dim, 0.4f) : selected ? Color.White : Ui.Dim;
            Text(r.Label, x + 20f * s, ry + rowH * 0.62f, 22f * s, c);
            if (r.Value is { } v) TextRight(selected ? $"‹  {v}  ›" : v, x + w - 18f * s, ry + rowH * 0.62f, 21f * s, c);
        }
        return action;
    }
}

public static class Ui
{
    public static readonly Color Accent = Rgba(1f, 0.45f, 0.12f, 1f);
    public static readonly Color Dim = Rgba(0.75f, 0.77f, 0.82f, 1f);

    /// <summary>UI scale for the window height (1 at 900 px).</summary>
    public static float Scale() => Math.Clamp(GetScreenHeight() / 900f, 0.7f, 1.6f);

    public static void Title(string t, string sub)
    {
        float s = Scale();
        Text(t, 60f * s, 92f * s, 52f * s, Color.White);
        Rect(60f * s, 108f * s, MathF.Min(TextWidth(t, 52f * s), 500f * s), 4f * s, Accent);
        Text(sub, 60f * s, 142f * s, 20f * s, Dim);
    }

    /// <summary>Darkens the background so menus stay readable over the demo race.</summary>
    public static void ShadeLeft(float width)
    {
        int h = GetScreenHeight();
        var dark = Rgba(0f, 0f, 0.03f, 0.78f);
        var clear = Rgba(0f, 0f, 0.03f, 0f);
        int mid = (int)(width * 0.45f);
        DrawRectangle(0, 0, mid, h, dark);
        DrawRectangleGradientH(mid, 0, (int)width - mid, h, dark, clear);
    }

    /// <summary>Track outline of a map, fitted into a box.</summary>
    public static void DrawMapPreview(int mapIndex, Layout layout, float x, float y, float w, float h, float? record)
    {
        float s = Scale();
        var map = Maps.All[mapIndex];
        var accent = World.MapAccent(map);
        Panel(x, y, w, h, 0.7f);
        Text(map.Name, x + 20f * s, y + 40f * s, 30f * s, Color.White);
        Text(map.Subtitle, x + 20f * s, y + 66f * s, 18f * s, accent);
        var track = Track.ForMap(map, layout);
        TextRight(layout.Label(), x + w - 20f * s, y + 40f * s, 18f * s, Dim);
        Vector2 lo = new(float.MaxValue), hi = new(float.MinValue);
        foreach (var p in track.Center)
        {
            lo = Vector2.Min(lo, p);
            hi = Vector2.Max(hi, p);
        }
        float ax = x + 20f * s, ay = y + 84f * s, aw = w - 40f * s, ah = h - 190f * s;
        var span = hi - lo;
        float k = MathF.Min(aw / span.X, ah / span.Y);
        var off = new Vector2(ax + (aw - span.X * k) * 0.5f, ay + (ah - span.Y * k) * 0.5f);
        Vector2 Pt(Vector2 p) => new(off.X + (hi.X - p.X) * k, off.Y + (hi.Y - p.Y) * k);
        int n = track.Len;
        for (int i = 0; i < n; i++) DrawLineEx(Pt(track.Center[i]), Pt(track.Center[(i + 1) % n]), 9f * s, Rgba(0f, 0f, 0f, 0.5f));
        for (int i = 0; i < n; i++) DrawLineEx(Pt(track.Center[i]), Pt(track.Center[(i + 1) % n]), 5f * s, accent);
        DrawCircleV(Pt(track.Center[0]), 6f * s, Color.White);
        // which way the cars go: an arrow a little after the start
        int ia = Math.Max(n / 30, 1);
        Vector2 pa = Pt(track.Center[ia]), pb = Pt(track.Center[ia + 2]);
        var d = pb - pa;
        d = d.LengthSquared() > 0f ? Vector2.Normalize(d) : Vector2.Zero;
        var side = new Vector2(-d.Y, d.X);
        var tip = pb + d * 10f * s;
        Vector2 c1 = pb - d * 6f * s + side * 8f * s, c2 = pb - d * 6f * s - side * 8f * s;
        // raylib draws one winding only: both, whichever way the arrow points
        DrawTriangle(tip, c1, c2, Color.White);
        DrawTriangle(tip, c2, c1, Color.White);
        // description, wrapped
        float ly = y + h - 96f * s;
        foreach (var line in Wrap(map.Description, 17f * s, w - 40f * s))
        {
            Text(line, x + 20f * s, ly, 17f * s, Dim);
            ly += 22f * s;
        }
        string rec = record is float r ? FmtTime(r) : "aucun";
        Text($"Longueur {(track.Length / 1000f).ToString("0.00", CultureInfo.InvariantCulture)} km   ·   Record : {rec}", x + 20f * s, y + h - 22f * s, 17f * s, Color.White);
    }

    /// <summary>A word wider than `width` (a file path) is cut anywhere.</summary>
    static IEnumerable<string> SplitLong(string word, float size, float width)
    {
        if (TextWidth(word, size) <= width)
        {
            yield return word;
            yield break;
        }
        var piece = new StringBuilder();
        foreach (var r in word.EnumerateRunes())
        {
            piece.Append(r.ToString());
            if (piece.Length > r.Utf16SequenceLength && TextWidth(piece.ToString(), size) > width)
            {
                piece.Length -= r.Utf16SequenceLength;
                yield return piece.ToString();
                piece.Clear().Append(r.ToString());
            }
        }
        yield return piece.ToString();
    }

    /// <summary>Splits a text into lines no wider than `width`.</summary>
    public static List<string> Wrap(string t, float size, float width)
    {
        var lines = new List<string>();
        string line = "";
        foreach (var word in t.Split(' ').SelectMany(w => SplitLong(w, size, width)))
        {
            string candidate = line.Length == 0 ? word : $"{line} {word}";
            if (line.Length > 0 && TextWidth(candidate, size) > width)
            {
                lines.Add(line);
                line = word;
            }
            else line = candidate;
        }
        lines.Add(line);
        return lines;
    }

    static string F(float v, string fmt) => v.ToString(fmt, CultureInfo.InvariantCulture);

    /// <summary>The four stat bars; preview shows what an upgrade would change.</summary>
    public static void DrawStats(Stats stats, Stats? preview, float x, float y, float w)
    {
        float s = Scale();
        var bars = stats.Bars();
        string[] values =
        [
            $"{F(stats.TopSpeedKmh, "0")} km/h",
            $"0-100 en {F(stats.ZeroTo100, "0.00")} s",
            $"{F(stats.GripG, "0.00")} g",
            $"100-0 en {F(stats.Braking100M, "0.0")} m",
        ];
        for (int k = 0; k < 4; k++)
        {
            float ry = y + k * 52f * s;
            Text(Cars.StatNames[k], x, ry + 18f * s, 18f * s, Color.White);
            TextRight(values[k], x + w, ry + 18f * s, 16f * s, Dim);
            float by = ry + 26f * s;
            Rect(x, by, w, 12f * s, Rgba(1f, 1f, 1f, 0.12f));
            if (preview is { } p)
            {
                float pb = p.Bars()[k];
                var c = pb >= bars[k] ? Rgba(0.3f, 1f, 0.45f, 0.9f) : Rgba(1f, 0.3f, 0.25f, 0.9f);
                Rect(x, by, w * pb, 12f * s, c);
            }
            Rect(x, by, w * bars[k], 12f * s, Accent);
            for (int t = 1; t < 10; t++) Rect(x + w * t * 0.1f, by, 2f, 12f * s, Rgba(0f, 0f, 0f, 0.35f));
        }
    }

    /// <summary>A car on a turntable in the left part of the screen (garage, car choice).</summary>
    public static void DrawTurntable(int car, int paint, float angle, bool night)
    {
        var spec = Cars.Specs[car];
        // background: dark studio
        ClearBackground(Rgba(0.09f, 0.1f, 0.13f, 1f));
        const float dist = 8f;
        var pos = new Vector3(MathF.Sin(angle) * dist, 2.4f, MathF.Cos(angle) * dist);
        var look = new Vector3(0f, 0.7f, 0f);
        var d = Vector3.Normalize(look - pos);
        var right = Vector3.Normalize(Vector3.Cross(d, Vector3.UnitY));
        var cam = new Camera3D { Position = pos, Target = look + right * 2.6f, Up = Vector3.UnitY, FovY = 45f, Projection = CameraProjection.Perspective };
        Rlgl.SetClipPlanes(0.2, 200.0);
        BeginMode3D(cam);
        Rlgl.DisableBackfaceCulling();
        var old = Gfx.Light;
        Gfx.Light = Light.Studio;
        Begin();
        // floor: concentric rings
        for (int k = 5; k >= 0; k--)
        {
            float r = 3.5f + k * 0.6f, g = 0.22f - k * 0.025f;
            var c = Rgba(g, g, g + 0.02f, 1f);
            Disc(new Vector3(0f, k * -0.001f, 0f), r, 40, c, c);
        }
        Disc(new Vector3(0f, 0.002f, 0f), 3.4f, 40, Rgba(0.3f, 0.31f, 0.34f, 1f), Rgba(0.25f, 0.26f, 0.29f, 1f));
        var pose = new CarPose { Steer = 0.25f };
        World.DrawCar(null, spec, paint, pose, night);
        End();
        Rlgl.DrawRenderBatchActive();
        Rlgl.EnableBackfaceCulling();
        Gfx.Light = old;
        EndMode3D();
    }

    /// <summary>Footer hint line.</summary>
    public static void Hint(string t)
    {
        float s = Scale();
        TextCenter(t, GetScreenWidth() * 0.5f, GetScreenHeight() - 20f * s, 16f * s, WithAlpha(Dim, 0.8f));
    }

    /// <summary>Short message at the top of the screen.</summary>
    public static void Toast(string msg, float age)
    {
        if (age > 3f) return;
        float s = Scale();
        float a = MathF.Min(3f - age, 1f);
        float w = TextWidth(msg, 22f * s) + 50f * s;
        float x = (GetScreenWidth() - w) * 0.5f;
        Rect(x, 24f * s, w, 48f * s, Rgba(0.05f, 0.05f, 0.08f, 0.85f * a));
        Rect(x, 24f * s, w, 3f, WithAlpha(Accent, a));
        TextCenter(msg, GetScreenWidth() * 0.5f, 56f * s, 22f * s, WithAlpha(Color.White, a));
    }
}
