//! finds the game's pictures of buttons for zakuro_gpu::buttons, which shows those of a controller or the keyboard in their place
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use zakuro_gpu::buttons::{self, Button, Look, Place, SHEET_SIZE, Signs};

use super::jarc;

/// on menus and in battles
const MENUS: (&str, &str) = ("pac/root.jarc", "ui/common/icon_button_");
/// in texts
const TEXTS: (&str, &str) = ("pac/system.jarc", "message/icon.jarc/icon_msg_");
/// a jIMG's header, the pixels follow. In it: the size of the picture, which can be smaller than the texture
const HEADER: usize = 0x80;
const PICTURE_SIZE: usize = 0x30;

/// A over people and machines of the field and the radar's R are in a sheet with other signs. It is a jIMG whose header (its size is at 4) lists
/// them: how many at 0x18, and from 0x28 on for each the number of its name, then left, top, width and height as halfwords
const FIELD: &str = "pac/adv_comm.jarc";
/// the American and European games' (all languages), the Japanese ones'
const FIELD_SHEETS: [&str; 2] = ["ui/adventure/en/atlas.jtex", "ui/adventure/atlas.jtex"];
/// told by looking at the sheet; the same numbers in all versions of the game
const FIELD_BUTTONS: [(u32, Button); 2] = [(0x6F0B_594A, Button::A), (0x716B_4463, Button::R)];

/// the buttons in a sheet, and its pixels
fn sheet(file: &[u8]) -> Option<(Vec<Place>, &[u8])> {
    let half = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?) as usize);
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let pixels = file.get(half(4)?..)?;
    let mut places = Vec::new();
    for at in (0..half(0x18)?).map(|index| 0x28 + index * 12) {
        let name = word(at)?;
        if let Some(&(_, button)) = FIELD_BUTTONS.iter().find(|(id, _)| *id == name) {
            places.push(Place { button, left: half(at + 4)?, top: half(at + 6)?, width: half(at + 8)?, height: half(at + 10)? });
        }
    }
    let (width, height) = (SHEET_SIZE.0 as usize, SHEET_SIZE.1 as usize);
    let inside = |place: &Place| place.width > 0 && place.height > 0 && place.left + place.width <= width && place.top + place.height <= height;
    (pixels.len() == width * height * 4 && places.iter().all(inside)).then_some((places, pixels))
}

/// the names go on like this, then .jtex (all versions of the game)
const PICTURES: [((&str, &str), &str, Button, Look); 24] = [
    (MENUS, "a01", Button::A, Look::Normal),
    (MENUS, "a01_disabled", Button::A, Look::Disabled),
    (MENUS, "a02", Button::A, Look::Normal),
    (MENUS, "a02_color02", Button::A, Look::Normal),
    (MENUS, "a03", Button::A, Look::Disabled),
    (MENUS, "x01", Button::X, Look::Normal),
    (MENUS, "x01_disabled", Button::X, Look::Disabled),
    (MENUS, "y01", Button::Y, Look::Normal),
    (MENUS, "y01_disabled", Button::Y, Look::Disabled),
    (MENUS, "l01", Button::L, Look::Normal),
    (MENUS, "r01", Button::R, Look::Normal),
    (MENUS, "start01_normal", Button::Start, Look::Normal),
    (MENUS, "start01_normal_disabled", Button::Start, Look::Disabled),
    (MENUS, "slidepad01", Button::CirclePad, Look::Normal),
    (TEXTS, "default01_a01", Button::A, Look::Normal),
    (TEXTS, "sp01_l_a01", Button::A, Look::Normal),
    (TEXTS, "default01_b01", Button::B, Look::Normal),
    (TEXTS, "default01_x01", Button::X, Look::Normal),
    (TEXTS, "default01_y01", Button::Y, Look::Normal),
    (TEXTS, "default01_l01", Button::L, Look::Normal),
    (TEXTS, "default01_r01", Button::R, Look::Normal),
    (TEXTS, "default01_start01", Button::Start, Look::Normal),
    (TEXTS, "default01_slide01", Button::CirclePad, Look::Normal),
    (TEXTS, "default01_juji01", Button::DPad, Look::Normal),
];

/// for tests, which have no settings page: xbox, ps or keys, each with the buttons the port starts with
const VARIABLE: &str = "FUSIONS_BUTTONS";

/// the signs of a controller (xbox or ps) whose buttons lie as on a 3DS
pub fn controller(family: &str) -> Signs {
    let sign = |name: &str| vec![format!("{family}_{name}")];
    Signs::from([
        (Button::A, sign("east")),
        (Button::B, sign("south")),
        (Button::X, sign("north")),
        (Button::Y, sign("west")),
        (Button::L, sign("l1")),
        (Button::R, sign("r1")),
        (Button::Start, sign("start")),
        (Button::CirclePad, sign("stick")),
        (Button::DPad, sign("dpad")),
    ])
}

fn for_tests(name: &str) -> Option<Signs> {
    let keys = |names: &[&str]| names.iter().map(|name| format!("key_{name}")).collect();
    match name {
        "xbox" | "ps" => Some(controller(name)),
        "keys" => Some(Signs::from([
            (Button::A, keys(&["x"])),
            (Button::B, keys(&["z"])),
            (Button::X, keys(&["s"])),
            (Button::Y, keys(&["a"])),
            (Button::L, keys(&["q"])),
            (Button::R, keys(&["w"])),
            (Button::Start, keys(&["enter"])),
            (Button::CirclePad, keys(&["i", "k", "j", "l"])),
            (Button::DPad, keys(&["arrow_up", "arrow_down", "arrow_left", "arrow_right"])),
        ])),
        _ => None,
    }
}

/// the game starts; read: its own files, before mods. A mod's button pictures aren't among them, so they stay
pub fn begin(read: &dyn Fn(&[String]) -> Vec<Option<Vec<u8>>>) {
    let archives = [MENUS.0, TEXTS.0, FIELD];
    let contents = read(&archives.map(str::to_owned));
    let mut found = Vec::new();
    for ((archive, start), name, button, look) in PICTURES {
        let content = archives.iter().zip(&contents).find(|(path, _)| **path == archive).and_then(|(_, content)| content.as_deref());
        let Some(content) = content else { continue };
        match jarc::find(content, &format!("{start}{name}.jtex")) {
            Ok(Some(file)) if file.len() > HEADER => {
                let half = |at: usize| u16::from_le_bytes([file[at], file[at + 1]]) as usize;
                found.push((button, look, (half(PICTURE_SIZE), half(PICTURE_SIZE + 2)), &file[HEADER..]));
            }
            Ok(_) => log::debug!("buttons: the game has no {start}{name}"),
            Err(error) => log::warn!("buttons: {start}{name} can't be read: {error}"),
        }
    }
    let count = buttons::set_textures(found.into_iter());
    let field = contents.get(2).and_then(|content| content.as_deref()).unwrap_or_default();
    let sheets: Vec<_> = FIELD_SHEETS.iter().filter_map(|name| jarc::find(field, name).ok().flatten()).collect();
    let in_sheets = buttons::set_sheets(sheets.iter().filter_map(|file| sheet(file)));
    log::info!("buttons: {count} of the game's pictures of buttons found, {in_sheets} more in the field's signs");
    if let Some(signs) = std::env::var(VARIABLE).ok().and_then(|name| for_tests(&name)) {
        buttons::show(Some(signs));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_says_where_its_buttons_are() {
        // the header's size, two signs: the A and one that is no button; numbers as in the game's
        let mut file = vec![0u8; 0x280 + 512 * 256 * 4];
        file[..8].copy_from_slice(b"jIMG\x80\x02\x08\x00");
        file[0x18] = 2;
        file[0x28..0x34].copy_from_slice(&[0x4A, 0x59, 0x0B, 0x6F, 0xB4, 1, 38, 0, 28, 0, 28, 0]);
        file[0x34..0x40].copy_from_slice(&[1, 2, 3, 4, 0, 0, 0, 0, 14, 0, 14, 0]);
        let (places, pixels) = sheet(&file).unwrap();
        assert_eq!(places, [Place { button: Button::A, left: 436, top: 38, width: 28, height: 28 }]);
        assert_eq!(pixels.len(), 512 * 256 * 4);
        file[0x2C] = 0xF0; // 496 + 28 is outside
        assert!(sheet(&file).is_none());
        assert!(sheet(&file[..0x100]).is_none() && sheet(&[]).is_none());
    }

    #[test]
    fn every_sign_is_there() {
        for family in ["xbox", "ps", "keys"] {
            let signs = for_tests(family).unwrap();
            assert_eq!(signs.len(), 9);
            for name in signs.values().flatten() {
                assert!(buttons::has_sign(name), "{name}");
            }
        }
    }
}
