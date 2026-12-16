//! Keyboard and gamepad: driving controls and menu navigation.
//! QWERTY (WASD) and AZERTY (ZQSD) layouts both work.
//! Port twin: ../csharp/Controls.cs.

use crate::physics::Input;
use gilrs::{Axis, Button, EventType, Gilrs};
use macroquad::prelude::*;

/// Menu actions for one frame.
#[derive(Default, Clone, Copy, Debug)]
pub struct Nav {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub ok: bool,
    pub back: bool,
}

/// Race actions pressed this frame (besides driving).
#[derive(Default, Clone, Copy, Debug)]
pub struct RaceKeys {
    pub pause: bool,
    pub camera: bool,
    pub respawn: bool,
}

pub struct Controls {
    gilrs: Option<Gilrs>,
    pad_nav: Nav,
    pad_keys: RaceKeys,
    stick_was: (i32, i32),
    pub pad_connected: bool,
    pad_steer: f32,
    pad_throttle: f32,
    pad_brake: f32,
    pad_handbrake: bool,
}

impl Controls {
    pub fn new() -> Controls {
        Controls {
            gilrs: Gilrs::new().ok(),
            pad_nav: Nav::default(),
            pad_keys: RaceKeys::default(),
            stick_was: (0, 0),
            pad_connected: false,
            pad_steer: 0.0,
            pad_throttle: 0.0,
            pad_brake: 0.0,
            pad_handbrake: false,
        }
    }

    /// Reads the gamepad; call once at the start of each frame.
    pub fn poll(&mut self, deadzone: f32) {
        self.pad_nav = Nav::default();
        self.pad_keys = RaceKeys::default();
        let Some(g) = self.gilrs.as_mut() else { return };
        while let Some(ev) = g.next_event() {
            if let EventType::ButtonPressed(button, _) = ev.event {
                match button {
                    Button::DPadUp => self.pad_nav.up = true,
                    Button::DPadDown => self.pad_nav.down = true,
                    Button::DPadLeft => self.pad_nav.left = true,
                    Button::DPadRight => self.pad_nav.right = true,
                    Button::South => self.pad_nav.ok = true,
                    Button::East => self.pad_nav.back = true,
                    Button::Start => {
                        self.pad_keys.pause = true;
                        self.pad_nav.ok = true;
                    }
                    Button::North => self.pad_keys.camera = true,
                    Button::Select => self.pad_keys.respawn = true,
                    _ => {}
                }
            }
        }
        self.pad_connected = false;
        if let Some((_, gp)) = g.gamepads().next() {
            self.pad_connected = true;
            let x = gp.value(Axis::LeftStickX);
            let y = gp.value(Axis::LeftStickY);
            self.pad_steer = if x.abs() < deadzone { 0.0 } else { (x.abs() - deadzone) / (1.0 - deadzone) * x.signum() };
            self.pad_throttle = gp.button_data(Button::RightTrigger2).map_or(0.0, |d| d.value());
            self.pad_brake = gp.button_data(Button::LeftTrigger2).map_or(0.0, |d| d.value());
            self.pad_handbrake = gp.is_pressed(Button::South) || gp.is_pressed(Button::RightTrigger);
            // the stick also moves through menus, one step per push
            let sx = if x > 0.6 { 1 } else if x < -0.6 { -1 } else { 0 };
            let sy = if y > 0.6 { 1 } else if y < -0.6 { -1 } else { 0 };
            if sx != self.stick_was.0 {
                self.pad_nav.right |= sx == 1;
                self.pad_nav.left |= sx == -1;
            }
            if sy != self.stick_was.1 {
                self.pad_nav.up |= sy == 1;
                self.pad_nav.down |= sy == -1;
            }
            self.stick_was = (sx, sy);
        }
    }

    pub fn nav(&self) -> Nav {
        let p = |keys: &[KeyCode]| keys.iter().any(|k| is_key_pressed(*k));
        let n = self.pad_nav;
        Nav {
            up: n.up || p(&[KeyCode::Up, KeyCode::W, KeyCode::Z]),
            down: n.down || p(&[KeyCode::Down, KeyCode::S]),
            left: n.left || p(&[KeyCode::Left, KeyCode::A, KeyCode::Q]),
            right: n.right || p(&[KeyCode::Right, KeyCode::D]),
            ok: n.ok || p(&[KeyCode::Enter, KeyCode::KpEnter, KeyCode::Space]),
            back: n.back || p(&[KeyCode::Escape, KeyCode::Backspace]),
        }
    }

    pub fn race_keys(&self) -> RaceKeys {
        let k = self.pad_keys;
        RaceKeys {
            pause: k.pause || is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P),
            camera: k.camera || is_key_pressed(KeyCode::C),
            respawn: k.respawn || is_key_pressed(KeyCode::R),
        }
    }

    pub fn drive(&self) -> Input {
        let down = |keys: &[KeyCode]| keys.iter().any(|k| is_key_down(*k));
        let mut input = Input {
            throttle: if down(&[KeyCode::W, KeyCode::Z, KeyCode::Up]) { 1.0 } else { 0.0 },
            brake: if down(&[KeyCode::S, KeyCode::Down]) { 1.0 } else { 0.0 },
            steer: 0.0,
            handbrake: down(&[KeyCode::Space]),
        };
        if down(&[KeyCode::A, KeyCode::Q, KeyCode::Left]) {
            input.steer -= 1.0;
        }
        if down(&[KeyCode::D, KeyCode::Right]) {
            input.steer += 1.0;
        }
        if self.pad_connected {
            input.throttle = input.throttle.max(self.pad_throttle);
            input.brake = input.brake.max(self.pad_brake);
            if input.steer == 0.0 {
                input.steer = self.pad_steer;
            }
            input.handbrake |= self.pad_handbrake;
        }
        input
    }
}
