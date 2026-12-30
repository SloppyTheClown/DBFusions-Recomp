//! which buttons the game shows: those of what the player pressed last, a controller of some make or the keyboard. The signs are of the
//! buttons and keys that the game's are on in the settings, so with the usual ones the 3DS's A, on the right, is B on an Xbox controller
//! put into Zakuro by fix_zakuro.py as a module of zakuro, zakuro_gpu::buttons draws them

use gilrs::Button as Pad;
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;
use zakuro_gpu::buttons::{Button, Signs};

use crate::settings::{Keys, PadButtons};

/// the setting
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonPictures {
    /// of what was used last
    #[default]
    Follow,
    Nintendo,
    Xbox,
    PlayStation,
    Keyboard,
}

impl ButtonPictures {
    pub const ALL: [ButtonPictures; 5] =
        [ButtonPictures::Follow, ButtonPictures::Nintendo, ButtonPictures::Xbox, ButtonPictures::PlayStation, ButtonPictures::Keyboard];

    pub fn name(self) -> &'static str {
        match self {
            ButtonPictures::Follow => "What you use",
            ButtonPictures::Nintendo => "Nintendo",
            ButtonPictures::Xbox => "Xbox",
            ButtonPictures::PlayStation => "PlayStation",
            ButtonPictures::Keyboard => "Keyboard",
        }
    }
}

/// what a button was pressed on
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Device {
    /// the game's own pictures, also before anything is pressed
    #[default]
    Nintendo,
    Xbox,
    PlayStation,
    Keyboard,
}

const NINTENDO: u16 = 0x057E;
const SONY: u16 = 0x054C;

impl Device {
    /// Most controllers have the letters of an Xbox one, and Windows gives many of them out as one
    pub fn of_controller(vendor: Option<u16>, name: &str) -> Device {
        let name = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        match vendor {
            Some(NINTENDO) => Device::Nintendo,
            Some(SONY) => Device::PlayStation,
            _ if has(&["nintendo", "switch", "joy-con", "pro controller"]) => Device::Nintendo,
            _ if has(&["playstation", "dualsense", "dualshock", "ps3", "ps4", "ps5", "sony"]) => Device::PlayStation,
            _ => Device::Xbox,
        }
    }
}

/// what the game shows now, None = its own pictures
pub fn signs(setting: ButtonPictures, last: Device, keys: &Keys, pad: &PadButtons) -> Option<Signs> {
    let device = match setting {
        ButtonPictures::Follow => last,
        ButtonPictures::Nintendo => Device::Nintendo,
        ButtonPictures::Xbox => Device::Xbox,
        ButtonPictures::PlayStation => Device::PlayStation,
        ButtonPictures::Keyboard => Device::Keyboard,
    };
    match device {
        Device::Nintendo => None,
        Device::Xbox => Some(of_controller("xbox", pad)),
        Device::PlayStation => Some(of_controller("ps", pad)),
        Device::Keyboard => Some(of_keys(keys)),
    }
}

fn of_controller(family: &str, pad: &PadButtons) -> Signs {
    let of = |button: Pad| pad_sign(button).map(|name| vec![format!("{family}_{name}")]);
    let bound = [
        (Button::A, of(pad.a)),
        (Button::B, of(pad.b)),
        (Button::X, of(pad.x)),
        (Button::Y, of(pad.y)),
        (Button::L, of(pad.l)),
        (Button::R, of(pad.r)),
        (Button::Start, of(pad.start)),
        // the left stick is always the circle pad, and the D-pad's own directions work whatever is bound
        (Button::CirclePad, Some(vec![format!("{family}_stick")])),
        (Button::DPad, Some(vec![format!("{family}_dpad")])),
    ];
    bound.into_iter().filter_map(|(button, sign)| Some((button, sign?))).collect()
}

/// where it is on the controller, None for one that no controller has a sign for
fn pad_sign(button: Pad) -> Option<&'static str> {
    Some(match button {
        Pad::South => "south",
        Pad::East => "east",
        Pad::North => "north",
        Pad::West => "west",
        Pad::LeftTrigger => "l1",
        Pad::RightTrigger => "r1",
        Pad::LeftTrigger2 => "l2",
        Pad::RightTrigger2 => "r2",
        Pad::Select => "select",
        Pad::Start => "start",
        Pad::LeftThumb => "l3",
        Pad::RightThumb => "r3",
        Pad::DPadUp => "up",
        Pad::DPadDown => "down",
        Pad::DPadLeft => "left",
        Pad::DPadRight => "right",
        _ => return None,
    })
}

fn of_keys(keys: &Keys) -> Signs {
    let of = |bound: &[KeyCode]| bound.iter().map(|&key| key_sign(key)).collect();
    Signs::from([
        (Button::A, of(&[keys.a])),
        (Button::B, of(&[keys.b])),
        (Button::X, of(&[keys.x])),
        (Button::Y, of(&[keys.y])),
        (Button::L, of(&[keys.l])),
        (Button::R, of(&[keys.r])),
        (Button::Start, of(&[keys.start])),
        (Button::CirclePad, of(&[keys.circle_up, keys.circle_down, keys.circle_left, keys.circle_right])),
        (Button::DPad, of(&[keys.up, keys.down, keys.left, keys.right])),
    ])
}

/// the name of the key's sign, "any" for one that has none
fn key_sign(key: KeyCode) -> String {
    let name = format!("{key:?}");
    let name = ["Key", "Digit"].iter().find_map(|start| name.strip_prefix(start)).unwrap_or(&name);
    let sign = match name {
        "ArrowUp" => "arrow_up",
        "ArrowDown" => "arrow_down",
        "ArrowLeft" => "arrow_left",
        "ArrowRight" => "arrow_right",
        "ShiftLeft" | "ShiftRight" => "shift",
        "ControlLeft" | "ControlRight" => "ctrl",
        "AltLeft" | "AltRight" => "alt",
        "Quote" => "apostrophe",
        "BracketLeft" => "bracket_open",
        "BracketRight" => "bracket_close",
        "Slash" => "slash_forward",
        "Backslash" => "slash_back",
        "Backquote" => "tilde",
        "Equal" => "equals",
        "PageUp" => "page_up",
        "PageDown" => "page_down",
        "NumpadEnter" => "numpad_enter",
        "NumpadAdd" => "numpad_plus",
        "NumpadSubtract" => "minus",
        "NumpadMultiply" => "asterisk",
        "NumpadDivide" => "slash_forward",
        "NumpadDecimal" => "period",
        _ => name.strip_prefix("Numpad").unwrap_or(name),
    };
    let sign = format!("key_{}", sign.to_lowercase());
    if zakuro_gpu::buttons::has_sign(&sign) { sign } else { "key_any".to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign(signs: &Option<Signs>, button: Button) -> String {
        signs.as_ref().unwrap()[&button].join(" ")
    }

    /// 3DS X = Xbox Y = PlayStation triangle, 3DS A = Xbox B = PlayStation circle (user, 2026-12-28)
    #[test]
    fn buttons_go_by_their_place() {
        let (keys, pad) = (Keys::default(), PadButtons::default());
        let shown = |last| signs(ButtonPictures::Follow, last, &keys, &pad);
        assert!(shown(Device::Nintendo).is_none());
        let xbox = shown(Device::Xbox); // xbox_east is the sign B, xbox_north Y
        assert_eq!((sign(&xbox, Button::A), sign(&xbox, Button::X)), ("xbox_east".into(), "xbox_north".into()));
        let station = shown(Device::PlayStation);
        assert_eq!((sign(&station, Button::A), sign(&station, Button::X)), ("ps_east".into(), "ps_north".into()));
        for name in [&xbox, &station].into_iter().flat_map(|signs| signs.as_ref().unwrap().values().flatten()) {
            assert!(zakuro_gpu::buttons::has_sign(name), "{name}");
        }
    }

    #[test]
    fn the_keyboard_shows_the_keys_of_the_settings() {
        let keys = Keys { a: KeyCode::Space, l: KeyCode::Numpad7, r: KeyCode::F24, ..Keys::default() };
        let shown = signs(ButtonPictures::Keyboard, Device::Xbox, &keys, &PadButtons::default());
        assert_eq!(sign(&shown, Button::A), "key_space");
        assert_eq!(sign(&shown, Button::B), "key_z");
        assert_eq!(sign(&shown, Button::L), "key_7");
        assert_eq!(sign(&shown, Button::R), "key_any");
        assert_eq!(sign(&shown, Button::DPad), "key_arrow_up key_arrow_down key_arrow_left key_arrow_right");
        for mut keys in [keys, Keys::default()] {
            for (name, key) in keys.all_mut() {
                assert!(*key == KeyCode::F24 || key_sign(*key) != "key_any", "{name}");
            }
        }
    }

    #[test]
    fn a_controller_is_known_by_its_maker_or_name() {
        for (vendor, name, device) in [
            (Some(0x054C), "Wireless Controller", Device::PlayStation),
            (Some(0x057E), "Pro Controller", Device::Nintendo),
            (Some(0x045E), "Xbox Series Controller", Device::Xbox),
            (None, "DualSense Wireless Controller", Device::PlayStation),
            (None, "Xbox 360 Controller", Device::Xbox),
            (Some(0x2DC8), "8BitDo", Device::Xbox),
        ] {
            assert_eq!(Device::of_controller(vendor, name), device, "{name}");
        }
    }
}
