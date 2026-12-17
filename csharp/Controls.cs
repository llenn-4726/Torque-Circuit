// Keyboard and gamepad: driving controls and menu navigation.
// The driving keys can be remapped (Paramètres > Touches); by default QWERTY
// (WASD) and AZERTY (ZQSD) both work. Échap (pause / back), Entrée and the
// arrows in menus, and F11 stay fixed. The gamepad buttons of the same actions
// can be remapped too (Paramètres > Boutons de la manette); in menus the
// D-pad, A (ok), B (back) and Start (ok) stay fixed.
// Port twin: ../rust/src/input.rs.

using Raylib_cs;
using static Raylib_cs.Raylib;

namespace TorqueCircuit;

/// <summary>Menu actions for one frame.</summary>
public struct Nav
{
    public bool Up, Down, Left, Right, Ok, Back;
}

/// <summary>Race actions pressed this frame (besides driving).</summary>
public struct RaceKeys
{
    public bool Pause, Camera, Respawn;
}

public sealed class Controls
{
    /// <summary>Remappable actions: (id in the save file, label).</summary>
    public static readonly (string id, string label)[] Actions =
    [
        ("throttle", "Accélérer"),
        ("brake", "Freiner / reculer"),
        ("left", "Tourner à gauche"),
        ("right", "Tourner à droite"),
        ("handbrake", "Frein à main"),
        ("camera", "Changer de caméra"),
        ("respawn", "Replacer la voiture"),
        ("pause", "Pause"),
    ];
    const int Throttle = 0, Brake = 1, Left = 2, Right = 3, Handbrake = 4, Camera = 5, Respawn = 6, Pause = 7;
    /// <summary>Keys per action.</summary>
    public const int MaxKeys = 3;
    static readonly string[][] DefaultKeyNames = [["Z", "W", "Up"], ["S", "Down"], ["Q", "A", "Left"], ["D", "Right"], ["Space"], ["C"], ["R"], ["P"]];

    /// <summary>Keys that can be bound: (name in the save file, label, key). The names
    /// are the same in the Rust port; Échap and F11 are left out on purpose.</summary>
    internal static readonly (string name, string label, KeyboardKey key)[] Keys =
    [
        ("A", "A", KeyboardKey.A),
        ("B", "B", KeyboardKey.B),
        ("C", "C", KeyboardKey.C),
        ("D", "D", KeyboardKey.D),
        ("E", "E", KeyboardKey.E),
        ("F", "F", KeyboardKey.F),
        ("G", "G", KeyboardKey.G),
        ("H", "H", KeyboardKey.H),
        ("I", "I", KeyboardKey.I),
        ("J", "J", KeyboardKey.J),
        ("K", "K", KeyboardKey.K),
        ("L", "L", KeyboardKey.L),
        ("M", "M", KeyboardKey.M),
        ("N", "N", KeyboardKey.N),
        ("O", "O", KeyboardKey.O),
        ("P", "P", KeyboardKey.P),
        ("Q", "Q", KeyboardKey.Q),
        ("R", "R", KeyboardKey.R),
        ("S", "S", KeyboardKey.S),
        ("T", "T", KeyboardKey.T),
        ("U", "U", KeyboardKey.U),
        ("V", "V", KeyboardKey.V),
        ("W", "W", KeyboardKey.W),
        ("X", "X", KeyboardKey.X),
        ("Y", "Y", KeyboardKey.Y),
        ("Z", "Z", KeyboardKey.Z),
        ("0", "0", KeyboardKey.Zero),
        ("1", "1", KeyboardKey.One),
        ("2", "2", KeyboardKey.Two),
        ("3", "3", KeyboardKey.Three),
        ("4", "4", KeyboardKey.Four),
        ("5", "5", KeyboardKey.Five),
        ("6", "6", KeyboardKey.Six),
        ("7", "7", KeyboardKey.Seven),
        ("8", "8", KeyboardKey.Eight),
        ("9", "9", KeyboardKey.Nine),
        ("Up", "↑", KeyboardKey.Up),
        ("Down", "↓", KeyboardKey.Down),
        ("Left", "←", KeyboardKey.Left),
        ("Right", "→", KeyboardKey.Right),
        ("Space", "Espace", KeyboardKey.Space),
        ("Enter", "Entrée", KeyboardKey.Enter),
        ("Tab", "Tab", KeyboardKey.Tab),
        ("Backspace", "Retour arr.", KeyboardKey.Backspace),
        ("Insert", "Inser", KeyboardKey.Insert),
        ("Delete", "Suppr", KeyboardKey.Delete),
        ("Home", "Début", KeyboardKey.Home),
        ("End", "Fin", KeyboardKey.End),
        ("PageUp", "Page préc.", KeyboardKey.PageUp),
        ("PageDown", "Page suiv.", KeyboardKey.PageDown),
        ("CapsLock", "Verr. maj", KeyboardKey.CapsLock),
        ("LeftShift", "Maj gauche", KeyboardKey.LeftShift),
        ("RightShift", "Maj droite", KeyboardKey.RightShift),
        ("LeftControl", "Ctrl gauche", KeyboardKey.LeftControl),
        ("RightControl", "Ctrl droit", KeyboardKey.RightControl),
        ("LeftAlt", "Alt", KeyboardKey.LeftAlt),
        ("RightAlt", "Alt Gr", KeyboardKey.RightAlt),
        ("Comma", ",", KeyboardKey.Comma),
        ("Period", ".", KeyboardKey.Period),
        ("Slash", "/", KeyboardKey.Slash),
        ("Semicolon", ";", KeyboardKey.Semicolon),
        ("Apostrophe", "'", KeyboardKey.Apostrophe),
        ("Minus", "-", KeyboardKey.Minus),
        ("Equal", "=", KeyboardKey.Equal),
        ("LeftBracket", "[", KeyboardKey.LeftBracket),
        ("RightBracket", "]", KeyboardKey.RightBracket),
        ("Backslash", "\\", KeyboardKey.Backslash),
        ("Grave", "`", KeyboardKey.Grave),
        ("Kp0", "Pavé 0", KeyboardKey.Kp0),
        ("Kp1", "Pavé 1", KeyboardKey.Kp1),
        ("Kp2", "Pavé 2", KeyboardKey.Kp2),
        ("Kp3", "Pavé 3", KeyboardKey.Kp3),
        ("Kp4", "Pavé 4", KeyboardKey.Kp4),
        ("Kp5", "Pavé 5", KeyboardKey.Kp5),
        ("Kp6", "Pavé 6", KeyboardKey.Kp6),
        ("Kp7", "Pavé 7", KeyboardKey.Kp7),
        ("Kp8", "Pavé 8", KeyboardKey.Kp8),
        ("Kp9", "Pavé 9", KeyboardKey.Kp9),
        ("KpAdd", "Pavé +", KeyboardKey.KpAdd),
        ("KpSubtract", "Pavé -", KeyboardKey.KpSubtract),
        ("KpMultiply", "Pavé *", KeyboardKey.KpMultiply),
        ("KpDivide", "Pavé /", KeyboardKey.KpDivide),
        ("KpDecimal", "Pavé .", KeyboardKey.KpDecimal),
        ("KpEnter", "Pavé Entrée", KeyboardKey.KpEnter),
    ];

    /// <summary>Gamepad buttons that can be bound: (name in the save file, label, button).
    /// The names are the same in the Rust port. LT and RT read how far they are pressed.</summary>
    public static readonly (string name, string label, GamepadButton button)[] PadButtons =
    [
        ("South", "A / Croix", GamepadButton.RightFaceDown),
        ("East", "B / Rond", GamepadButton.RightFaceRight),
        ("West", "X / Carré", GamepadButton.RightFaceLeft),
        ("North", "Y / Triangle", GamepadButton.RightFaceUp),
        ("LB", "LB / L1", GamepadButton.LeftTrigger1),
        ("RB", "RB / R1", GamepadButton.RightTrigger1),
        ("LT", "LT / L2", GamepadButton.LeftTrigger2),
        ("RT", "RT / R2", GamepadButton.RightTrigger2),
        ("Select", "Select", GamepadButton.MiddleLeft),
        ("Start", "Start", GamepadButton.MiddleRight),
        ("LStick", "Clic stick gauche", GamepadButton.LeftThumb),
        ("RStick", "Clic stick droit", GamepadButton.RightThumb),
        ("DPadUp", "Croix dir. ↑", GamepadButton.LeftFaceUp),
        ("DPadDown", "Croix dir. ↓", GamepadButton.LeftFaceDown),
        ("DPadLeft", "Croix dir. ←", GamepadButton.LeftFaceLeft),
        ("DPadRight", "Croix dir. →", GamepadButton.LeftFaceRight),
    ];
    /// <summary>Buttons per action.</summary>
    public const int MaxButtons = 2;
    /// <summary>Steering stays on the stick (or the wheel) unless buttons are bound to it.</summary>
    static readonly string[][] DefaultButtonNames = [["RT"], ["LT"], [], [], ["South", "RB"], ["North"], ["Select"], ["Start"]];

    static SortedDictionary<string, List<string>> Defaults(string[][] table)
    {
        var d = new SortedDictionary<string, List<string>>(StringComparer.Ordinal);
        for (int k = 0; k < Actions.Length; k++) d[Actions[k].id] = [.. table[k]];
        return d;
    }

    public static SortedDictionary<string, List<string>> DefaultKeys() => Defaults(DefaultKeyNames);
    public static SortedDictionary<string, List<string>> DefaultButtons() => Defaults(DefaultButtonNames);

    /// <summary>Keeps known actions and names only, at most max each, no name used
    /// twice; a missing action gets its defaults.</summary>
    static SortedDictionary<string, List<string>> Sanitize(IDictionary<string, List<string>>? binds, string[][] table, Func<string, bool> known, int max)
    {
        var used = new HashSet<string>(StringComparer.Ordinal);
        var clean = new SortedDictionary<string, List<string>>(StringComparer.Ordinal);
        for (int k = 0; k < Actions.Length; k++)
        {
            var list = binds is not null && binds.TryGetValue(Actions[k].id, out var l) && l is not null ? l : [.. table[k]];
            var kept = new List<string>();
            foreach (var name in list)
                if (kept.Count < max && name is not null && known(name) && used.Add(name)) kept.Add(name);
            clean[Actions[k].id] = kept;
        }
        return clean;
    }

    /// <summary>Keeps known actions and key names only, at most MaxKeys each, no key
    /// used twice; a missing action gets its default keys.</summary>
    public static SortedDictionary<string, List<string>> SanitizeKeys(IDictionary<string, List<string>>? keys) =>
        Sanitize(keys, DefaultKeyNames, name => Keys.Any(x => x.name == name), MaxKeys);

    /// <summary>The same for the gamepad buttons, at most MaxButtons each.</summary>
    public static SortedDictionary<string, List<string>> SanitizeButtons(IDictionary<string, List<string>>? buttons) =>
        Sanitize(buttons, DefaultButtonNames, name => PadButtons.Any(x => x.name == name), MaxButtons);

    public static string ButtonLabel(string name)
    {
        foreach (var b in PadButtons) if (b.name == name) return b.label;
        return "?";
    }

    /// <summary>The bindable gamepad button pressed this frame, if any (for "press a button").</summary>
    public static string? PressedButtonName()
    {
        if (!IsGamepadAvailable(0)) return null;
        foreach (var b in PadButtons) if (IsGamepadButtonPressed(0, b.button)) return b.name;
        return null;
    }

    public static string KeyLabel(string name)
    {
        foreach (var k in Keys) if (k.name == name) return k.label;
        return "?";
    }

    /// <summary>The bindable key pressed this frame, if any (for "press a key").</summary>
    public static string? PressedKeyName()
    {
        foreach (var k in Keys) if (IsKeyPressed(k.key)) return k.name;
        return null;
    }

    /// <summary>Raw axes a steering wheel and its pedals may use: raylib's gamepad axes, in the
    /// order of the Rust port's list.</summary>
    public static readonly (string label, GamepadAxis axis)[] Axes =
    [
        ("Axe 1 (stick gauche X)", GamepadAxis.LeftX),
        ("Axe 2 (stick gauche Y)", GamepadAxis.LeftY),
        ("Axe 3 (stick droit X)", GamepadAxis.RightX),
        ("Axe 4 (stick droit Y)", GamepadAxis.RightY),
        ("Axe 5 (gâchette gauche)", GamepadAxis.LeftTrigger),
        ("Axe 6 (gâchette droite)", GamepadAxis.RightTrigger),
    ];

    /// <summary>A pedal from its raw axis (-1..1): 0 at rest, 1 pressed.</summary>
    public static float Pedal(float v, bool inverted)
    {
        float p = inverted ? (1f - v) * 0.5f : (v + 1f) * 0.5f;
        return p < 0.03f ? 0f : MathF.Min(p, 1f);
    }

    /// <summary>Steering from a wheel's raw axis (-1..1 over its whole travel): full lock at range of it.</summary>
    public static float WheelSteer(float v, float range) => MathF.Abs(v) < 0.01f ? 0f : Math.Clamp(v / MathF.Max(range, 0.05f), -1f, 1f);

    /// <summary>raw values of Axes (shown in the settings, to set up a wheel)</summary>
    public readonly float[] AxisValues = new float[6];
    (float strong, float weak) rumbleNow;

    /// <summary>Vibration, 0..1 for each motor (the strong one for knocks and rough
    /// ground, the weak one for the tyres); sent only when it changes.</summary>
    public void SetRumble(float strong, float weak)
    {
        if (!PadConnected) return;
        strong = Math.Clamp(strong, 0f, 1f);
        weak = Math.Clamp(weak, 0f, 1f);
        bool changed = MathF.Abs(strong - rumbleNow.strong) > 0.02f || MathF.Abs(weak - rumbleNow.weak) > 0.02f
            || (strong == 0f && rumbleNow.strong != 0f) || (weak == 0f && rumbleNow.weak != 0f);
        // raylib plays a vibration for a while: renew it before it runs out
        rumbleAge += GetFrameTime();
        if (!changed && (rumbleAge < 0.2f || (strong == 0f && weak == 0f))) return;
        rumbleAge = 0f;
        rumbleNow = (strong, weak);
        SetGamepadVibration(0, strong, weak, 0.3f);
    }

    float rumbleAge;

    public bool HasRumble => PadConnected;

    /// <summary>Gamepad stick response: 0.5 is linear, lower is softer near the centre, higher sharper.</summary>
    public static float StickCurve(float x, float sensitivity)
    {
        float exponent = MathF.Pow(2f, (0.5f - Math.Clamp(sensitivity, 0f, 1f)) * 2f);
        return MathF.Pow(MathF.Abs(x), exponent) * MathF.Sign(x);
    }

    /// <summary>keys of each action, in the order of Actions</summary>
    KeyboardKey[][] binds = [];
    /// <summary>gamepad buttons of each action, in the order of Actions</summary>
    GamepadButton[][] padBinds = [];

    public Controls() => SetBindings(new Settings());

    /// <summary>Uses the keys and gamepad buttons of the profile (settings.keys, settings.pad_buttons).</summary>
    public void SetBindings(Settings st)
    {
        binds = Actions.Select(a => st.Keys.TryGetValue(a.id, out var l)
            ? l.SelectMany(n => Keys.Where(k => k.name == n).Select(k => k.key)).ToArray()
            : []).ToArray();
        padBinds = Actions.Select(a => st.PadButtons.TryGetValue(a.id, out var l)
            ? l.SelectMany(n => PadButtons.Where(b => b.name == n).Select(b => b.button)).ToArray()
            : []).ToArray();
    }

    bool PadHit(int a) => padBinds[a].Any(b => IsGamepadButtonPressed(0, b));

    bool ActionDown(int a) => binds[a].Any(k => IsKeyDown(k));
    bool ActionPressed(int a) => binds[a].Any(k => IsKeyPressed(k));

    Nav padNav;
    RaceKeys padKeys;
    (int x, int y) stickWas;
    public bool PadConnected;
    float padSteer, padThrottle, padBrake;
    bool padHandbrake;
    // raylib reports a trigger as 0 (half-pressed) until it is first moved: ignore it until then
    bool rtSeen, ltSeen;

    /// <summary>Reads the gamepad (or wheel); call once at the start of each frame.</summary>
    public void Poll(Settings st)
    {
        float deadzone = st.Deadzone, sensitivity = st.PadSensitivity;
        padNav = default;
        padKeys = default;
        PadConnected = IsGamepadAvailable(0);
        if (!PadConnected) return;
        bool P(GamepadButton b) => IsGamepadButtonPressed(0, b);
        padNav.Up = P(GamepadButton.LeftFaceUp);
        padNav.Down = P(GamepadButton.LeftFaceDown);
        padNav.Left = P(GamepadButton.LeftFaceLeft);
        padNav.Right = P(GamepadButton.LeftFaceRight);
        // menus: fixed buttons
        padNav.Ok = P(GamepadButton.RightFaceDown) || P(GamepadButton.MiddleRight);
        padNav.Back = P(GamepadButton.RightFaceRight);
        padKeys.Pause = PadHit(Pause);
        padKeys.Camera = PadHit(Camera);
        padKeys.Respawn = PadHit(Respawn);

        float x = GetGamepadAxisMovement(0, GamepadAxis.LeftX);
        // raylib's stick Y grows downward
        float y = -GetGamepadAxisMovement(0, GamepadAxis.LeftY);
        for (int k = 0; k < Axes.Length; k++) AxisValues[k] = GetGamepadAxisMovement(0, Axes[k].axis);
        float rt = GetGamepadAxisMovement(0, GamepadAxis.RightTrigger);
        float lt = GetGamepadAxisMovement(0, GamepadAxis.LeftTrigger);
        rtSeen |= rt < -0.5f;
        ltSeen |= lt < -0.5f;
        // how far the buttons of an action are pressed: LT/RT in part (not on a
        // wheel, whose pedals are axes), any other button fully
        bool wheel = st.Wheel;
        float rtValue = rtSeen ? Math.Clamp((rt + 1f) * 0.5f, 0f, 1f) : 0f;
        float ltValue = ltSeen ? Math.Clamp((lt + 1f) * 0.5f, 0f, 1f) : 0f;
        float Amount(GamepadButton[] list)
        {
            float m = 0f;
            foreach (var b in list)
            {
                float v = b switch
                {
                    GamepadButton.LeftTrigger2 or GamepadButton.RightTrigger2 when wheel => 0f,
                    GamepadButton.LeftTrigger2 => ltValue,
                    GamepadButton.RightTrigger2 => rtValue,
                    _ when IsGamepadButtonDown(0, b) => 1f,
                    _ => 0f,
                };
                m = MathF.Max(m, v);
            }
            return m;
        }
        float throttle = Amount(padBinds[Throttle]), brake = Amount(padBinds[Brake]);
        float buttonsSteer = Amount(padBinds[Right]) - Amount(padBinds[Left]);
        padHandbrake = Amount(padBinds[Handbrake]) > 0.5f;
        if (wheel)
        {
            // a wheel: raw axes, no curve; full lock at a share of the wheel's travel
            padSteer = WheelSteer(AxisValues[Math.Clamp(st.WheelAxis, 0, 5)], st.WheelRange);
            padThrottle = MathF.Max(Pedal(AxisValues[Math.Clamp(st.ThrottleAxis, 0, 5)], st.PedalsInverted), throttle);
            padBrake = MathF.Max(Pedal(AxisValues[Math.Clamp(st.BrakeAxis, 0, 5)], st.PedalsInverted), brake);
        }
        else
        {
            float pastDeadzone = MathF.Abs(x) < deadzone ? 0f : (MathF.Abs(x) - deadzone) / (1f - deadzone) * MathF.Sign(x);
            padSteer = StickCurve(pastDeadzone, sensitivity);
            padThrottle = throttle;
            padBrake = brake;
        }
        if (buttonsSteer != 0f) padSteer = buttonsSteer;
        // the stick also moves through menus, one step per push
        int sx = x > 0.6f ? 1 : x < -0.6f ? -1 : 0;
        int sy = y > 0.6f ? 1 : y < -0.6f ? -1 : 0;
        if (sx != stickWas.x)
        {
            padNav.Right |= sx == 1;
            padNav.Left |= sx == -1;
        }
        if (sy != stickWas.y)
        {
            padNav.Up |= sy == 1;
            padNav.Down |= sy == -1;
        }
        stickWas = (sx, sy);
    }

    static bool AnyPressed(params KeyboardKey[] keys) => keys.Any(k => IsKeyPressed(k));

    public Nav Nav()
    {
        var n = padNav;
        return new Nav
        {
            Up = n.Up || AnyPressed(KeyboardKey.Up, KeyboardKey.W, KeyboardKey.Z),
            Down = n.Down || AnyPressed(KeyboardKey.Down, KeyboardKey.S),
            Left = n.Left || AnyPressed(KeyboardKey.Left, KeyboardKey.A, KeyboardKey.Q),
            Right = n.Right || AnyPressed(KeyboardKey.Right, KeyboardKey.D),
            Ok = n.Ok || AnyPressed(KeyboardKey.Enter, KeyboardKey.KpEnter, KeyboardKey.Space),
            Back = n.Back || AnyPressed(KeyboardKey.Escape, KeyboardKey.Backspace),
        };
    }

    public RaceKeys RaceKeys()
    {
        var k = padKeys;
        return new RaceKeys
        {
            Pause = k.Pause || IsKeyPressed(KeyboardKey.Escape) || ActionPressed(Pause),
            Camera = k.Camera || ActionPressed(Camera),
            Respawn = k.Respawn || ActionPressed(Respawn),
        };
    }

    public Input Drive()
    {
        var input = new Input
        {
            Throttle = ActionDown(Throttle) ? 1f : 0f,
            Brake = ActionDown(Brake) ? 1f : 0f,
            Handbrake = ActionDown(Handbrake),
        };
        if (ActionDown(Left)) input.Steer -= 1f;
        if (ActionDown(Right)) input.Steer += 1f;
        if (PadConnected)
        {
            input.Throttle = MathF.Max(input.Throttle, padThrottle);
            input.Brake = MathF.Max(input.Brake, padBrake);
            if (input.Steer == 0f) input.Steer = padSteer;
            input.Handbrake |= padHandbrake;
        }
        return input;
    }
}
