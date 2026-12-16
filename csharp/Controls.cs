// Keyboard and gamepad: driving controls and menu navigation.
// QWERTY (WASD) and AZERTY (ZQSD) layouts both work.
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
    Nav padNav;
    RaceKeys padKeys;
    (int x, int y) stickWas;
    public bool PadConnected;
    float padSteer, padThrottle, padBrake;
    bool padHandbrake;
    // raylib reports a trigger as 0 (half-pressed) until it is first moved: ignore it until then
    bool rtSeen, ltSeen;

    /// <summary>Reads the gamepad; call once at the start of each frame.</summary>
    public void Poll(float deadzone)
    {
        padNav = default;
        padKeys = default;
        PadConnected = IsGamepadAvailable(0);
        if (!PadConnected) return;
        bool P(GamepadButton b) => IsGamepadButtonPressed(0, b);
        padNav.Up = P(GamepadButton.LeftFaceUp);
        padNav.Down = P(GamepadButton.LeftFaceDown);
        padNav.Left = P(GamepadButton.LeftFaceLeft);
        padNav.Right = P(GamepadButton.LeftFaceRight);
        padNav.Ok = P(GamepadButton.RightFaceDown);
        padNav.Back = P(GamepadButton.RightFaceRight);
        if (P(GamepadButton.MiddleRight))
        {
            padKeys.Pause = true;
            padNav.Ok = true;
        }
        padKeys.Camera = P(GamepadButton.RightFaceUp);
        padKeys.Respawn = P(GamepadButton.MiddleLeft);

        float x = GetGamepadAxisMovement(0, GamepadAxis.LeftX);
        // raylib's stick Y grows downward
        float y = -GetGamepadAxisMovement(0, GamepadAxis.LeftY);
        padSteer = MathF.Abs(x) < deadzone ? 0f : (MathF.Abs(x) - deadzone) / (1f - deadzone) * MathF.Sign(x);
        float rt = GetGamepadAxisMovement(0, GamepadAxis.RightTrigger);
        float lt = GetGamepadAxisMovement(0, GamepadAxis.LeftTrigger);
        rtSeen |= rt < -0.5f;
        ltSeen |= lt < -0.5f;
        padThrottle = rtSeen ? Math.Clamp((rt + 1f) * 0.5f, 0f, 1f) : 0f;
        padBrake = ltSeen ? Math.Clamp((lt + 1f) * 0.5f, 0f, 1f) : 0f;
        padHandbrake = IsGamepadButtonDown(0, GamepadButton.RightFaceDown) || IsGamepadButtonDown(0, GamepadButton.RightTrigger1);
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
    static bool AnyDown(params KeyboardKey[] keys) => keys.Any(k => IsKeyDown(k));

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
            Pause = k.Pause || AnyPressed(KeyboardKey.Escape, KeyboardKey.P),
            Camera = k.Camera || AnyPressed(KeyboardKey.C),
            Respawn = k.Respawn || AnyPressed(KeyboardKey.R),
        };
    }

    public Input Drive()
    {
        var input = new Input
        {
            Throttle = AnyDown(KeyboardKey.W, KeyboardKey.Z, KeyboardKey.Up) ? 1f : 0f,
            Brake = AnyDown(KeyboardKey.S, KeyboardKey.Down) ? 1f : 0f,
            Handbrake = AnyDown(KeyboardKey.Space),
        };
        if (AnyDown(KeyboardKey.A, KeyboardKey.Q, KeyboardKey.Left)) input.Steer -= 1f;
        if (AnyDown(KeyboardKey.D, KeyboardKey.Right)) input.Steer += 1f;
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
