//! what mod packages change in battles: in-battle fusions (like Goten and Trunks to Gotenks) and transformations
//! nothing of it is in saves, so it has no slots: both start with a battle and end with it
//! a transformation takes one of the four the game has complete but never gives anyone, Super Saiyan 2 to Super Saiyan God;
//! who gets it and what it looks like is for the game's code, mods/battle_forms/battle_forms.c, which reads FUSIONS_FORMS
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::BTreeMap;

use serde::Deserialize;

use super::characters::{row_with, BASE, BASE_ROW, UNUSED_FILLER};
use super::moves::OwnScene;
use super::parts::{crc32, put_word, resolve, whole, word, Ids, Tables, Value, NO_PART, SHOWN, SHOWN_ROW};
use super::unlocks::{Known, Of, Unlock};
use super::CpkFile;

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
pub const MOVE_ENERGY: usize = 0xCC;

/// what is shown of a move outside of its use
pub const EQUIPS: &str = "battle/pac/ex_skill_equip_param.bin";
pub const EQUIP_ROW: usize = 0x3C;
/// the own id of each version of a move, all the game's pairs name these
pub const EQUIP_VERSION: usize = 4;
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
pub const MOST_ENERGY: u32 = 10;
/// what fits over a fighter's head
const LONGEST_LABEL: usize = 8;
/// what battle_forms.c has room for
/// Kamehameha has the most users of the game's moves, 34
pub const MOST_LEARNERS: usize = 64;
const MOST_STOPS: usize = 12;
/// of a gradient's round; faster would only flicker
const ROUND_SECONDS: std::ops::RangeInclusive<f32> = 0.2..=60.0;

/// the hairs of looks, and the kind in their ids
const HAIRS: &str = "chara/param/part_vhair.bin";
const HAIR_KIND: u32 = 0xB;
/// in LOOK_SLOTS
const HAIR_SLOT: usize = 3;

/// what a look wears, in the order of its part ids (LOOK_PARTS), which is also that of the kinds in part ids
pub const LOOK_SLOTS: [&str; 7] = ["body", "leg", "head", "hair", "face", "exfp", "item"];
/// the colours of a look a form can change, by the number battle_forms.c knows them by (LOOK_COLOURS of mod_converter.rs); hair and eyes
/// have fields of their own, and the aura is an effect here
pub const FORM_COLOURS: [(&str, usize); 9] =
    [("skin", 0), ("gloves", 1), ("top", 4), ("top_2", 5), ("bottom", 6), ("bottom_2", 7), ("boots", 8), ("boots_2", 9), ("tail", 10)];
/// in part_changes: whatever part it is, when no other line has it
const ANY_PART: &str = "*";
/// in part_changes and parts: no part at all
const NOTHING: &str = "none";
/// in LOOK_SLOTS
const BODY_SLOT: usize = 0;
/// an aura that isn't there
const NO_AURA: &str = "none";
/// the four forms together have to fit in one variable (features.rs), so each can have a quarter of it
const LONGEST_FORM: usize = super::features::LONGEST_VALUE / UNUSED_FORMS.len() - 1;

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
    /// the gradient battle_forms.c has itself; `gradient` goes before it
    pub rainbow: bool,
    pub gradient: Option<Gradient>,
    /// slot (LOOK_SLOTS): what someone wears there -> what it becomes; "*" is everything else
    pub part_changes: BTreeMap<String, BTreeMap<String, String>>,
    /// the other colours of the look (FORM_COLOURS)
    pub colors: BTreeMap<String, String>,
    /// the id of the effect that is the aura, or "none"; missing = Super Saiyan's
    pub aura_effect: Option<Value>,
    pub scene: Option<OwnScene>,
    pub learners: Vec<Learner>,
    /// what else has to be done before they have it
    pub needs: Vec<Unlock>,
}

/// colours that aura and body run through, round and round
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    pub stops: Vec<Stop>,
    /// one round
    #[serde(default = "three_seconds")]
    pub seconds: f32,
    /// percent of a round each flame is ahead of the one before it
    #[serde(default)]
    pub spread: u32,
    /// do the flames have it? Else they keep the aura's colour
    #[serde(default = "yes")]
    pub aura: bool,
    /// percent, how strongly it dyes the body; 0: the body keeps the glow
    #[serde(default = "thirty")]
    pub body: u32,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    /// percent of a round, 0 to 99
    pub at: u32,
    pub color: String,
}

fn three_seconds() -> f32 {
    3.0
}
fn yes() -> bool {
    true
}
fn thirty() -> u32 {
    30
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
    /// slot: what this character wears there in the form, whatever part_changes says
    #[serde(default)]
    pub parts: BTreeMap<String, String>,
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

/// g=<a round in hundredths of a second>/<spread>/<1: the aura has it>/<body>/<place>-RRGGBB/..., the places going up
fn gradient_text(gradient: &Gradient) -> Result<String, String> {
    let mut stops = gradient.stops.iter().map(|stop| Ok((stop.at, colour(&stop.color)?))).collect::<Result<Vec<_>, String>>()?;
    stops.sort();
    if !(2..=MOST_STOPS).contains(&stops.len()) {
        return Err(format!("a gradient has 2 to {MOST_STOPS} colours"));
    }
    if stops.windows(2).any(|pair| pair[0].0 == pair[1].0) || stops.iter().any(|(at, _)| *at > 99) {
        return Err("the colours of a gradient have different places from 0 to 99".into());
    }
    if !ROUND_SECONDS.contains(&gradient.seconds) || gradient.spread > 100 || gradient.body > 100 {
        return Err("a gradient's round takes 0.2 to 60 seconds, spread and body are 0 to 100".into());
    }
    let stops = stops.iter().map(|(at, colour)| format!("/{at}-{colour:06X}")).collect::<String>();
    Ok(format!("g={:.0}/{}/{}/{}{stops}", gradient.seconds * 100.0, gradient.spread, u32::from(gradient.aura), gradient.body))
}

/// The rest of a form's text, after a "|", nothing when there is nothing: entries with commas between them.
/// slot=from>to, with * for any part; slot@character>to; c<number of FORM_COLOURS>=RRGGBB; e=<effect>, 0 is none; g=<gradient_text>.
/// The first entry that fits counts, so a character's own come first and * last
/// shown: the id a look has for a part in a slot, an error when there is no such part
fn changes_text(
    form: &Form,
    characters: &[u32],
    ids: &Ids,
    shown: &mut dyn FnMut(usize, u32) -> Result<u32, String>,
) -> Result<String, String> {
    let slot_of = |name: &str| {
        let slot = LOOK_SLOTS.iter().position(|slot| *slot == name);
        slot.ok_or_else(|| format!("{name:?} is nothing a character wears, there are {}", LOOK_SLOTS.join(", ")))
    };
    // None: it is another mod's that isn't there, which the player is told; the rest of the form works
    let mut part = |slot: usize, text: &str| -> Result<Option<u32>, String> {
        if text == NOTHING {
            // looks of the game have it for every part but the body
            return if slot == BODY_SLOT { Err("nobody can be without a body".into()) } else { Ok(Some(NO_PART)) };
        }
        if text.strip_prefix('@').is_some_and(|key| key.contains('/') && !ids.contains_key(key)) {
            log::warn!("mods: {}: {text} isn't there, the {} it is for stays as it is", form.key, LOOK_SLOTS[slot]);
            return Ok(None);
        }
        let (id, kind) = (resolve(text, ids)?, slot as u32 + 1);
        if id & 0xF != kind && id & 0xF != kind + SHOWN {
            return Err(format!("{text:?} is no {}", LOOK_SLOTS[slot]));
        }
        shown(slot, id).map(Some).map_err(|error| format!("{text:?}: {error}"))
    };
    let changes_hair = form.part_changes.contains_key("hair") || form.learners.iter().any(|learner| learner.parts.contains_key("hair"));
    if form.hair == Hair::SuperSaiyan && changes_hair {
        return Err("with the hair super_saiyan the game picks the hair, so part_changes can't have hairs; use own".into());
    }
    let mut entries = Vec::new();
    for (learner, character) in form.learners.iter().zip(characters) {
        for (name, to) in &learner.parts {
            let slot = slot_of(name)?;
            entries.extend(part(slot, to)?.map(|to| format!("{slot}@{character:X}>{to:X}")));
        }
    }
    for (name, changes) in &form.part_changes {
        let slot = slot_of(name)?;
        for (from, to) in changes.iter().filter(|(from, _)| *from != ANY_PART) {
            if let (Some(from), Some(to)) = (part(slot, from)?, part(slot, to)?) {
                entries.push(format!("{slot}={from:X}>{to:X}"));
            }
        }
        if let Some(to) = changes.get(ANY_PART) {
            entries.extend(part(slot, to)?.map(|to| format!("{slot}=*>{to:X}")));
        }
    }
    for (name, text) in &form.colors {
        let known = FORM_COLOURS.iter().find(|(known, _)| known == name);
        let (_, number) = known.ok_or_else(|| format!("{name:?} is no colour of a look that a form can change"))?;
        entries.push(format!("c{number}={:06X}", colour(text)?));
    }
    match &form.aura_effect {
        None => {}
        Some(Value::Text(text)) if text == NO_AURA => entries.push("e=0".into()),
        Some(effect) => entries.push(format!("e={:X}", whole(effect, 4, ids)?)),
    }
    if let Some(gradient) = &form.gradient {
        entries.push(gradient_text(gradient)?);
    }
    Ok(if entries.is_empty() { String::new() } else { format!("|{}", entries.join(",")) })
}

/// one form for battle_forms.c: level,move,hair,hair's colour,its second,eyes,aura,glow,running:character@level,...
/// running: 1 when the colours run, through the gradient of changes_text or, without one, the rainbow; hair: own, super or the id of one; a colour that stays as it is: -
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
    let running = u32::from(form.rainbow || form.gradient.is_some());
    Ok(format!("{level},{:X},{hair},{colours},{aura:06X},{glow:06X},{running}:{learners}", UNUSED_FORMS[level - 1]))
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

    pub fn change_form(&mut self, owner: &str, title: &str, form: &Form, known: &Known) -> Result<Option<CpkFile>, String> {
        let ids = known.ids;
        let level = self.made.forms.len() + 1;
        let Some(&id) = UNUSED_FORMS.get(level - 1) else {
            return Err(format!("the game has room for {} transformations, the mods above it have them all", UNUSED_FORMS.len()));
        };
        if form.boost > MOST_BOOST || !(-100..=MOST_BOOST as i32).contains(&form.speed) {
            return Err(format!("the boost goes from 0 to {MOST_BOOST}, the speed from -100 to {MOST_BOOST}"));
        }
        if form.turns > MOST_TURNS || form.energy > MOST_ENERGY {
            return Err(format!("it can last 1 to {MOST_TURNS} turns, or 0 for the whole battle, and cost 0 to {MOST_ENERGY} Ki"));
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
                let id = self.shown(HAIR_SLOT, resolve(part, ids)?)?;
                if id & 0xF != HAIR_KIND || row_with(self.rows(HAIRS, SHOWN_ROW)?, SHOWN_ROW, 0, id).is_none() {
                    return Err(format!("{part:?} is no hair"));
                }
                Some(id)
            }
            _ => None,
        };
        let characters: Vec<u32> = learners.iter().map(|(character, _)| *character).collect();
        let mut shown = |slot: usize, id: u32| if self.has_part(id)? { self.shown(slot, id) } else { Err("the game has no such part".to_string()) };
        let text = form_text(level, form, hair, &learners)? + &changes_text(form, &characters, ids, &mut shown)?;
        if text.len() > LONGEST_FORM {
            return Err(format!("it changes too many parts: the list has {} letters, {LONGEST_FORM} fit", text.len()));
        }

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
        // no end set: until the battle is over, as the game's own Super Saiyan 2 to God have it
        put_word(effect, EFFECT_END, if form.turns > 0 { AFTER_TURNS } else { 0 });
        put_word(effect, EFFECT_END_VALUE, form.turns);

        log::info!("mods: {title}: {} is transformation {level} of {}", form.key, UNUSED_FORMS.len());
        self.made.forms.push(text);
        self.note_needs(id, &form.needs, Of::Battle, known)?;
        // a transformation is a move too, it can have a film of its own
        let Some(scene) = &form.scene else { return Ok(None) };
        let row = self.rows(MOVES, MOVE_ROW)?.chunks_exact(MOVE_ROW).position(|row| word(row, MOVE_IDS[0]) == id).ok_or("its move is gone")?;
        self.give_scene(row, scene).map(Some)
    }

    pub fn check_character(&mut self, id: u32) -> Result<(), String> {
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
            gradient: None,
            part_changes: BTreeMap::new(),
            colors: BTreeMap::new(),
            aura_effect: None,
            scene: None,
            learners: Vec::new(),
            needs: Vec::new(),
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
    fn what_a_form_changes_is_told_too() {
        let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(from, to)| (from.to_string(), to.to_string())).collect::<BTreeMap<_, _>>();
        let ids = Ids::from([("coat".to_string(), 0x11)]);
        let id = |name: &str| super::super::parts::part_id(name).unwrap();
        let changes_text = |form: &Form, characters: &[u32]| super::changes_text(form, characters, &ids, &mut |_, id| Ok(id));
        assert_eq!(changes_text(&form(), &[]).unwrap(), "");
        let changed = Form {
            part_changes: BTreeMap::from([
                ("hair".to_string(), map(&[("*", "vhair_039a"), ("vhair_001a", "hair_003a")])),
                ("body".to_string(), map(&[("*", "@coat")])),
            ]),
            colors: map(&[("top_2", "#102030")]),
            aura_effect: Some(Value::Text("none".into())),
            learners: vec![Learner { character: Value::Whole(0x100), level: 1, parts: map(&[("hair", "vhair_002a")]) }],
            ..form()
        };
        let (own, from, to, rest) = (id("vhair_002a"), id("vhair_001a"), id("hair_003a"), id("vhair_039a"));
        let wanted = format!("|3@100>{own:X},0=*>11,3={from:X}>{to:X},3=*>{rest:X},c5=102030,e=0");
        assert_eq!(changes_text(&changed, &[0x100]).unwrap(), wanted);
        for (slot, to) in [("hair", "body_01_a0_m_a_0"), ("cape", "vhair_001a"), ("hair", "@coat"), ("hair", "@nobody")] {
            let wrong = Form { part_changes: BTreeMap::from([(slot.to_string(), map(&[("*", to)]))]), ..form() };
            assert!(changes_text(&wrong, &[]).is_err(), "{slot} {to}");
        }
        assert!(changes_text(&Form { colors: map(&[("hair", "#102030")]), ..form() }, &[]).is_err());
        // a part of a mod that isn't installed leaves out only what it is for
        let missing = Form { part_changes: BTreeMap::from([("hair".to_string(), map(&[("*", "@other mod/hair"), ("vhair_001a", "vhair_002a")]))]), ..form() };
        assert_eq!(changes_text(&missing, &[]).unwrap(), format!("|3={from:X}>{own:X}"));
        // nothing at all is something too, but for the body
        let bare = |slot: &str| Form { part_changes: BTreeMap::from([(slot.to_string(), map(&[("*", "none")]))]), ..form() };
        assert_eq!(changes_text(&bare("head"), &[]).unwrap(), "|2=*>FFFFFFFF");
        assert!(changes_text(&bare("body"), &[]).is_err());
    }

    #[test]
    fn a_gradient_is_told_too() {
        let read = |text: &str| serde_json::from_str::<Gradient>(text).map_err(|error| error.to_string()).and_then(|gradient| gradient_text(&gradient));
        let two = r##""stops": [{"at": 50, "color": "#20F0FF"}, {"at": 0, "color": "#FF2BC6"}]"##;
        assert_eq!(read(&format!("{{{two}}}")).unwrap(), "g=300/0/1/30/0-FF2BC6/50-20F0FF");
        let all = format!(r#"{{{two}, "seconds": 1.25, "spread": 9, "aura": false, "body": 0}}"#);
        assert_eq!(read(&all).unwrap(), "g=125/9/0/0/0-FF2BC6/50-20F0FF");
        let form = Form { rainbow: false, gradient: serde_json::from_str(&all).unwrap(), ..form() };
        assert!(form_text(1, &form, None, &[(0, 1)]).unwrap().ends_with(",1:0@1"));
        assert_eq!(super::changes_text(&form, &[], &Ids::new(), &mut |_, id| Ok(id)).unwrap(), "|g=125/9/0/0/0-FF2BC6/50-20F0FF");
        let one = r##"{"stops": [{"at": 0, "color": "#20F0FF"}]}"##.to_string();
        let same = r##"{"stops": [{"at": 7, "color": "#20F0FF"}, {"at": 7, "color": "#FF2BC6"}]}"##.to_string();
        let late = r##"{"stops": [{"at": 0, "color": "#20F0FF"}, {"at": 100, "color": "#FF2BC6"}]}"##.to_string();
        let more = |field: &str| format!("{{{two}, {field}}}");
        for wrong in [one, same, late, more(r#""seconds": 0"#), more(r#""seconds": 61"#), more(r#""spread": 101"#), more(r#""body": 101"#), more(r#""speed": 1"#)] {
            assert!(read(&wrong).is_err(), "{wrong}");
        }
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
