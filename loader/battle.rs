//! what mod packages change in battles: in-battle fusions (like Goten and Trunks to Gotenks) and transformations
//! nothing of it is in saves, so it has no slots: both start with a battle and end with it
//! a transformation takes one of the four the game has complete but never gives anyone, Super Saiyan 2 to Super Saiyan God;
//! who gets it and what it looks like is for the game's code, mods/battle_forms/battle_forms.c, which reads FUSIONS_FORMS
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use serde::Deserialize;

use super::characters::{row_with, BASE, BASE_ROW, UNUSED_FILLER};
use super::parts::{crc32, put_word, resolve, whole, word, Ids, Tables, Value, SHOWN_ROW};

/// the pairs that can fuse in a battle: the two, the result, the result of the stronger move, the move, then the result's
/// three moves for each ten levels, each the own id of a version of a move (EQUIPS +4); a general move id works too, but the
/// game (0x40C8B4) then takes the move's first version, rank C and the weakest. The game looks through all rows, for either order of the two (0x4810B8)
pub const PAIRS: &str = "chara/param/fusion_chara_no_param.bin";
pub const PAIR_ROW: usize = 0x8C;
const PAIR_RESULT: usize = 8;
const PAIR_STRONGER_RESULT: usize = 0xC;
const PAIR_MOVE: usize = 0x10;
const PAIR_BANDS: usize = 0x14;
const BANDS: usize = 10;
const BAND_MOVES: usize = 3;
/// "Fusion", for 5 Ki
const FUSION_MOVE: u32 = 0x28BE_E6B1;

/// the moves: the id, texts, energy and so on; an id can have several rows
pub const MOVES: &str = "battle/pac/ex_skill_param.bin";
pub const MOVE_ROW: usize = 0x158;
pub const MOVE_IDS: [usize; 2] = [0xA0, 0xA4];
pub const MOVE_NAME: usize = 0xAC;
pub const MOVE_DESCRIPTION: usize = 0xB0;
const MOVE_ENERGY: usize = 0xCC;

/// what is shown of a move outside of its use
pub const EQUIPS: &str = "battle/pac/ex_skill_equip_param.bin";
pub const EQUIP_ROW: usize = 0x3C;
/// the own id of each version of a move, all the game's pairs name these
const EQUIP_VERSION: usize = 4;
pub const EQUIP_MOVE: usize = 8;
pub const EQUIP_NAME: usize = 0xC;

/// the effects of moves; the row's first word is its number
pub const EFFECTS: &str = "battle/pac/ailment_param.bin";
pub const EFFECT_ROW: usize = 0x70;
pub const SUPER_SAIYAN_EFFECT: u32 = 0x12;
/// a message: the short name over the fighter's head and in the list of effects, like "SS2"
pub const EFFECT_LABEL: usize = 8;
/// percent on top of melee, Ki blasts and guard, and of speed
const EFFECT_BOOST: usize = 0x34;
const EFFECT_SPEED: usize = 0x38;
/// the first of three ways it ends: 2 = after so many turns
const EFFECT_END: usize = 0x40;
const EFFECT_END_VALUE: usize = 0x44;
const AFTER_TURNS: u32 = 2;
/// Super Saiyan 2, 3, 4 and God: complete, but nobody learns them. Their levels are 1 to 4, their effects follow 0x12.
/// Super Saiyan God Super Saiyan isn't there, the game always refuses it (0x4C9C74)
pub const UNUSED_FORMS: [u32; 4] = [0x3C3B_6FF1, 0x8487_0894, 0x1950_302D, 0x2F4A_E9F7];

/// more than the game's own Super Saiyan God has would only overflow the damage
const MOST_BOOST: u32 = 1600;
const MOST_TURNS: u32 = 99;
/// no character has more Ki than this in a battle
const MOST_ENERGY: u32 = 10;
/// what fits over a fighter's head
const LONGEST_LABEL: usize = 8;
/// what battle_forms.c has room for
const MOST_LEARNERS: usize = 32;

/// the hairs of looks, and the kind in their ids
const HAIRS: &str = "chara/param/part_vhair.bin";
const HAIR_KIND: u32 = 0xB;

/// two characters that become one for a few turns; instead of what the game has for the two, if it has something
pub struct BattleFusion {
    pub key: String,
    pub result: Value,
    pub first: Value,
    pub second: Value,
    /// the move that does it, else "Fusion"
    pub fusion_move: Option<Value>,
    /// the result's three moves (versions, see PAIRS) at levels 1-10, 11-20 and so on; the last ones are for all levels after it
    pub moves: Vec<[Value; BAND_MOVES]>,
}

/// a transformation, as in mod.json
pub struct Form {
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    /// what stands over the fighter's head; missing = the first letters of the name
    pub label: Option<String>,
    pub boost: u32,
    pub speed: i32,
    pub turns: u32,
    pub energy: u32,
    pub hair: Hair,
    /// of the hair and its second colour (missing = the first), and of the eyes; missing = the character's own
    pub hair_color: Option<String>,
    pub hair_color_2: Option<String>,
    pub eyes: Option<String>,
    pub aura: String,
    pub glow: Option<String>,
    pub rainbow: bool,
    pub learners: Vec<Learner>,
}

/// "own", "super_saiyan" (the character's Super Saiyan hair, gold, with green eyes) or a hair: "@key", "vhair_039a"
#[derive(Deserialize, Clone, Default, PartialEq)]
#[serde(from = "String")]
pub enum Hair {
    #[default]
    Own,
    SuperSaiyan,
    Part(String),
}

impl From<String> for Hair {
    fn from(text: String) -> Self {
        match text.as_str() {
            "own" => Self::Own,
            "super_saiyan" => Self::SuperSaiyan,
            _ => Self::Part(text),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Learner {
    pub character: Value,
    /// has it from this level on
    #[serde(default = "first_level")]
    pub level: u32,
}

fn first_level() -> u32 {
    1
}

/// "#FFCC00"
fn colour(text: &str) -> Result<u32, String> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()));
    digits.and_then(|digits| u32::from_str_radix(digits, 16).ok()).ok_or_else(|| format!("{text:?} is no colour like \"#FFCC00\""))
}

/// "Potential Unleashed": PU; a name of one word is its own label, as far as it fits
fn label_of(name: &str) -> String {
    let words = name.split_whitespace().collect::<Vec<_>>();
    match words[..] {
        [word] => word.chars().take(LONGEST_LABEL).collect(),
        _ => words.iter().filter_map(|word| word.chars().next()).flat_map(char::to_uppercase).take(LONGEST_LABEL).collect(),
    }
}

/// one form for battle_forms.c: level,move,hair,hair's colour,its second,eyes,aura,glow,rainbow:character@level,...
/// hair: own, super or the id of one; a colour that stays as it is: -
fn form_text(level: usize, form: &Form, hair: Option<u32>, learners: &[(u32, u32)]) -> Result<String, String> {
    let aura = colour(&form.aura)?;
    let glow = form.glow.as_deref().map_or(Ok(aura), colour)?;
    let learners = learners.iter().map(|(id, level)| format!("{id:X}@{level}")).collect::<Vec<_>>().join(",");
    let painted = [&form.hair_color, if form.hair_color_2.is_some() { &form.hair_color_2 } else { &form.hair_color }, &form.eyes];
    if form.hair == Hair::SuperSaiyan && painted.iter().any(|colour| colour.is_some()) {
        return Err("the Super Saiyan hair has its own colours, name a hair to choose them".into());
    }
    let mut colours = Vec::new();
    for text in painted {
        colours.push(text.as_deref().map_or(Ok("-".to_string()), |text| colour(text).map(|colour| format!("{colour:06X}")))?);
    }
    let colours = colours.join(",");
    let hair = match (&form.hair, hair) {
        (_, Some(id)) => format!("{id:X}"),
        (Hair::SuperSaiyan, _) => "super".into(),
        _ => "own".into(),
    };
    let rainbow = u32::from(form.rainbow);
    Ok(format!("{level},{:X},{hair},{colours},{aura:06X},{glow:06X},{rainbow}:{learners}", UNUSED_FORMS[level - 1]))
}

impl Tables {
    pub fn change_battle_fusion(&mut self, title: &str, fusion: &BattleFusion, ids: &Ids) -> Result<(), String> {
        let (result, first, second) = (whole(&fusion.result, 4, ids)?, whole(&fusion.first, 4, ids)?, whole(&fusion.second, 4, ids)?);
        for id in [result, first, second] {
            self.check_character(id)?;
        }
        if first == second || result == first || result == second {
            return Err("it needs three different characters".into());
        }
        if !(1..=BANDS).contains(&fusion.moves.len()) {
            return Err(format!("it needs the result's moves for 1 to {BANDS} times ten levels"));
        }
        let mut row = [0; PAIR_ROW];
        put_word(&mut row, 0, first);
        put_word(&mut row, 4, second);
        put_word(&mut row, PAIR_RESULT, result);
        put_word(&mut row, PAIR_STRONGER_RESULT, result);
        put_word(&mut row, PAIR_MOVE, fusion.fusion_move.as_ref().map_or(Ok(FUSION_MOVE), |id| whole(id, 4, ids))?);
        for band in 0..BANDS {
            let moves = &fusion.moves[band.min(fusion.moves.len() - 1)];
            for (n, id) in moves.iter().enumerate() {
                put_word(&mut row, PAIR_BANDS + (band * BAND_MOVES + n) * 4, whole(id, 4, ids)?);
            }
        }
        let equips = self.rows(EQUIPS, EQUIP_ROW)?;
        for at in (PAIR_MOVE..PAIR_ROW).step_by(4) {
            let id = word(&row, at);
            if [EQUIP_VERSION, EQUIP_MOVE].iter().all(|&at| row_with(equips, EQUIP_ROW, at, id).is_none()) {
                return Err(format!("the game has no move {id:#X}"));
            }
        }
        let is_pair = |row: &[u8]| {
            let pair = (word(row, 0), word(row, 4));
            pair == (first, second) || pair == (second, first)
        };
        let pairs = self.rows(PAIRS, PAIR_ROW)?;
        if let Some(old) = pairs.chunks_exact_mut(PAIR_ROW).find(|row| is_pair(row)) {
            old.copy_from_slice(&row);
            log::info!("mods: {title}: {} changes an in-battle fusion that is already there", fusion.key);
        } else {
            pairs.extend(row);
        }
        Ok(())
    }

    pub fn change_form(&mut self, owner: &str, title: &str, form: &Form, ids: &Ids) -> Result<(), String> {
        let level = self.made.forms.len() + 1;
        let Some(&id) = UNUSED_FORMS.get(level - 1) else {
            return Err(format!("the game has room for {} transformations, the mods above it have them all", UNUSED_FORMS.len()));
        };
        if form.boost > MOST_BOOST || !(-100..=MOST_BOOST as i32).contains(&form.speed) {
            return Err(format!("the boost goes from 0 to {MOST_BOOST}, the speed from -100 to {MOST_BOOST}"));
        }
        if !(1..=MOST_TURNS).contains(&form.turns) || form.energy > MOST_ENERGY {
            return Err(format!("it can last 1 to {MOST_TURNS} turns and cost 0 to {MOST_ENERGY} Ki"));
        }
        if !(1..=MOST_LEARNERS).contains(&form.learners.len()) {
            return Err(format!("it needs 1 to {MOST_LEARNERS} characters that have it"));
        }
        let label = form.label.clone().unwrap_or_else(|| label_of(&form.name));
        if !(1..=LONGEST_LABEL).contains(&label.chars().count()) {
            return Err(format!("its label needs 1 to {LONGEST_LABEL} letters"));
        }
        let mut learners = Vec::new();
        for learner in &form.learners {
            let character = whole(&learner.character, 4, ids)?;
            self.check_character(character)?;
            learners.push((character, learner.level));
        }
        let hair = match &form.hair {
            Hair::Part(part) => {
                let id = resolve(part, ids)?;
                if id & 0xF != HAIR_KIND || row_with(self.rows(HAIRS, SHOWN_ROW)?, SHOWN_ROW, 0, id).is_none() {
                    return Err(format!("{part:?} is no hair"));
                }
                Some(id)
            }
            _ => None,
        };
        let text = form_text(level, form, hair, &learners)?;

        let key = format!("mod:{owner}:{}", form.key);
        let description_key = format!("{key}_description");
        self.put_message(&key, &form.name)?;
        // as the game's own: who it is for, then what it does
        let usual = || format!("Self\n{}", form.name);
        self.put_message(&description_key, &form.description.clone().unwrap_or_else(usual))?;
        let label_key = format!("{key}_label");
        self.put_message(&label_key, &label)?;
        let (name, description) = (crc32(key.as_bytes()), crc32(description_key.as_bytes()));

        let mut found = false;
        for row in self.rows(MOVES, MOVE_ROW)?.chunks_exact_mut(MOVE_ROW).filter(|row| MOVE_IDS.iter().any(|&at| word(row, at) == id)) {
            put_word(row, MOVE_NAME, name);
            put_word(row, MOVE_DESCRIPTION, description);
            put_word(row, MOVE_ENERGY, form.energy);
            found = true;
        }
        for row in self.rows(EQUIPS, EQUIP_ROW)?.chunks_exact_mut(EQUIP_ROW).filter(|row| word(row, EQUIP_MOVE) == id) {
            put_word(row, EQUIP_NAME, name);
        }
        let effects = self.rows(EFFECTS, EFFECT_ROW)?;
        let ends = row_with(effects, EFFECT_ROW, 0, SUPER_SAIYAN_EFFECT).map(|row| row[EFFECT_END..].to_vec());
        let own = effects.chunks_exact_mut(EFFECT_ROW).find(|row| word(row, 0) == SUPER_SAIYAN_EFFECT + level as u32);
        let (Some(ends), Some(effect), true) = (ends, own, found) else {
            return Err("this version of the game doesn't have the transformation it would take".into());
        };
        put_word(effect, EFFECT_LABEL, crc32(label_key.as_bytes()));
        put_word(effect, EFFECT_BOOST, form.boost);
        put_word(effect, EFFECT_SPEED, form.speed as u32);
        effect[EFFECT_END..].copy_from_slice(&ends);
        put_word(effect, EFFECT_END, AFTER_TURNS);
        put_word(effect, EFFECT_END_VALUE, form.turns);

        log::info!("mods: {title}: {} is transformation {level} of {}", form.key, UNUSED_FORMS.len());
        self.made.forms.push(text);
        Ok(())
    }

    fn check_character(&mut self, id: u32) -> Result<(), String> {
        if id == UNUSED_FILLER || row_with(self.rows(BASE, BASE_ROW)?, BASE_ROW, 0, id).is_none() {
            return Err(format!("the game has no character {id:#X}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Form {
        Form {
            key: "form".into(),
            name: "Form".into(),
            description: None,
            label: None,
            boost: 100,
            speed: 0,
            turns: 3,
            energy: 5,
            hair: Hair::Own,
            hair_color: None,
            hair_color_2: None,
            eyes: None,
            aura: "#FFFFFF".into(),
            glow: None,
            rainbow: true,
            learners: Vec::new(),
        }
    }

    #[test]
    fn a_form_is_told_to_the_game_as_text() {
        assert_eq!(form_text(1, &form(), None, &[(0x100, 1), (0, 20)]).unwrap(), "1,3C3B6FF1,own,-,-,-,FFFFFF,FFFFFF,1:100@1,0@20");
        let other = Form { hair: Hair::SuperSaiyan, glow: Some("#0010ff".into()), rainbow: false, ..form() };
        assert_eq!(form_text(4, &other, None, &[(0x241, 5)]).unwrap(), "4,2F4AE9F7,super,-,-,-,FFFFFF,0010FF,0:241@5");
        let painted = Form { hair_color: Some("#FF20C0".into()), ..form() };
        assert_eq!(form_text(1, &painted, Some(0xAB), &[(0, 1)]).unwrap(), "1,3C3B6FF1,AB,FF20C0,FF20C0,-,FFFFFF,FFFFFF,1:0@1");
        assert!(form_text(1, &Form { hair: Hair::SuperSaiyan, ..painted }, None, &[(0, 1)]).is_err());
    }

    #[test]
    fn a_label_is_short() {
        assert_eq!(label_of("Potential Unleashed"), "PU");
        assert_eq!(label_of("ultra instinct"), "UI");
        assert_eq!(label_of("Overpowered"), "Overpowe");
        assert_eq!(label_of("a b c d e f g h i j"), "ABCDEFGH");
        assert_eq!(label_of(""), "");
    }

    #[test]
    fn a_colour_has_six_digits() {
        assert_eq!(colour("#FFcc00"), Ok(0xFFCC00));
        for wrong in ["FFCC00", "#FFCC0", "#+FCC00", "white", ""] {
            assert!(colour(wrong).is_err(), "{wrong}");
        }
    }
}
