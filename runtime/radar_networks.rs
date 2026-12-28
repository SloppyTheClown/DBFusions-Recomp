//! the Wi-Fi networks the Ziku-kan Radar finds: made up, so it works on every PC and nobody's real networks are looked at
//! put into Zakuro by fix_zakuro.py, the console's wifi service (`ac:u`) answers with them

/// the game keeps ten at most (0x458D6C in v2.2.0) and makes a zone from each name
const MOST: usize = 10;
/// longest name, the game's record has 32 bytes with the zero at the end
#[cfg(test)]
const LONGEST: usize = 31;
/// one record of the console's answer
pub const RECORD_SIZE: usize = 0x34;

const HOUR: u64 = 60 * 60 * 1000;

/// plain ASCII, none twice
const NAMES: &[&str] = &[
    // over nine thousand
    "Over 9000 Mbps",
    "ITS OVER 9000 DEVICES",
    "WhatDoesTheScouterSay_5G",
    "Scouter Broke Try Again",
    "Vegeta Crushed The Router",
    "PowerLevel5 Farmer WiFi",
    "FarmerWithShotgun-Guest",
    "Raditz Weakest Signal",
    "Nappa Pulled The Plug",
    "Vegeta Look A Hotspot",
    "Ghost Nappa (Haunted)",
    "ScouterUpdateRequired",
    // Yamcha
    "Yamcha Died Here",
    "YamchaCrater-FreeWiFi",
    "Wolf Fang Fist Bump",
    "Yamcha Was MVP Once",
    "Yamcha Lost The Password",
    "Tien Forgot Yamcha",
    "YamchaBaseball-Tickets",
    // Krillin
    "Krillin Owned Count 9",
    "Krillin No Nose No Signal",
    "Destructo Disc Drive",
    "Krillin's Hair Growth Tips",
    "MarronsDadLAN",
    "Another Senzu For Krillin",
    // Kame House, Roshi, the turtle school
    "Kame House Guest",
    "RoshisSecretMagazines",
    "Turtle Hermit Fast 40kg LAN",
    "Kamehame-WiFi",
    "KameHameHaHaHotspot",
    "Jackie Chun Is Not Roshi",
    "Oolongs Stolen Panties",
    "Launch Sneezed Reboot Me",
    "Turtle Was Here First",
    "Flying Nimbus Cloud Storage",
    "Only The Pure Can Connect",
    "Milk Delivery Training 5G",
    // Goku and his family
    "Goku Doesnt Know Routers",
    "Hi Im Goku",
    "ChiChi Says Do Your Homework",
    "Goten And Trunks Snack Zone",
    "Goku Missed Another Birthday",
    "GokuGotAJob (Radishes)",
    "Goku Drivers License Fail",
    "Goku Fears Needles",
    "Kakarot Cake",
    "Grandpa Gohan 4 Star",
    "GreatSaiyamanPoseCam",
    "Gohan Dodge",
    "Mr Piccolo I Need A WiFi",
    "HeyItsMeGokuSendZeni",
    // Piccolo and the Namekians
    "PiccoloDaycareCenter",
    "Piccolo Driving School",
    "Namek Explodes In 5 Minutes",
    "5 Minutes Later Still Namek",
    "NamekSlugWater-Premium",
    "Kami Upstairs",
    "Nail Is In Here Too",
    "Mr Popo Pecking Order",
    "PopoCarpetRides",
    // Vegeta and Bulma
    "Vegetas Pride (Hidden)",
    "BadmanVegeta PinkShirt",
    "MyBulma",
    "Final Flash Drive",
    "Prince Of All WiFi",
    "VegetaBingoDance",
    "Capsule Corp Lawn BBQ",
    "CapsuleNo9 Portable Router",
    "Dr Briefs And His Cat",
    "Briefs Trunks Bra Bulma LAN",
    // Frieza's side
    "Frieza Force HR Department",
    "Friezas Fourth Form FiOS",
    "Lord Frieza 5ft Tall Honest",
    "GoldenFrieza-OutOfBattery",
    "Zarbon Do Not Transform",
    "Dodoria Bubblegum",
    "King Cold Family Plan",
    "Ginyu Force Dance Rehearsal",
    "GinyuForceChocolateParfait",
    "Captain Ginyu The Frog",
    "Body Change Now Im Your LAN",
    "Guldo Holds His Breath",
    "Burter Second Fastest WiFi",
    "Cui Who",
    // androids and Cell
    "Android 16 Bird Watching",
    "Androids 17 18 No Drivers",
    "17 The Park Ranger",
    "Dr Gero Basement 20",
    "Cell Drinks Your Bandwidth",
    "Perfect Cell Reception",
    "Cell Games Ringside",
    "Cell Jr Kindergarten",
    "Bojack Who Asked",
    // Hercule
    "Hercules Trick Lights",
    "MrSatanBeatCell-Official",
    "HerculeCity-VisitorCenter",
    "Hercule Stomach Ache",
    "Bee Is A Good Dog",
    "World Tournament Queue 2hrs",
    "World Tournament Ring Fund",
    // Buu
    "Buus Candy WiFi",
    "MajinBuuBakery",
    "Buu Ate The Router",
    "BabidiMindControl_Free",
    "Dabura Loves Flowers",
    "Spopovich Lost Weight",
    "Gotenks Super Ghost Hotspot",
    "Potara Earring Bluetooth",
    "Fat Gotenks Fusion Fail",
    "Skinny Gogeta Weak Signal",
    "Veku Snack Bar",
    // gods
    "Beerus Naps DO NOT CONNECT",
    "Beerus Wants His Pudding",
    "Whis Wants Sushi Again",
    "InstantRamenForWhis",
    "King Kais Third Death",
    "King Kai Planet 10x Gravity",
    "Bubbles And Gregory",
    "King Yemma Lost Stamp",
    "Snake Way 1000000 km",
    "Princess Snake Dinner",
    "Supreme Kai Of Buffering",
    "Old Kai Rituals 20 Hours",
    "Zeno Erased This Network",
    "Zeno Button Do Not Press",
    "Champa Cup Noodles",
    "Jiren Is Meditating",
    "Ultra Instinct Buffering",
    "Hit Skips 0.1 Seconds",
    "Zamas Hates Mortal WiFi",
    "Goku Black Is Not Goku",
    // the Dragon Balls, Pilaf, the Red Ribbon Army
    "Shenron Wishes Were Limited",
    "Shenron 1 Bar Per Wish",
    "DragonBallRadar_NotARadar",
    "Pilaf Wished For WiFi",
    "Shu And Mai Loyal Staff",
    "Eternal Dragon Voicemail",
    "Porunga Speaks Namekian Only",
    "RedRibbonArmy_TotallyGone",
    "Commander Red Wants Height",
    "General Blue Hates Mice",
    "Tao Pai Pai Pillar Airlines",
    "Korin Tower No Elevator",
    "Korins Holy Tap Water",
    "Yajirobe Ate The Senzus",
    "Senzu Bean Delivery App",
    "Puar And Oolong 5G",
    "Penguin Village Poop Stick",
    "Arale Says Ncha",
    // special attacks and rooms
    "Solar Flare My Eyes",
    "Special Beam Cannon Cable",
    "Spirit Bomb Raise Your Hands",
    "Spirit Bomb Loading 99pct",
    "Time Chamber 1 Day 1 Year",
    "Gravity Room x300 Lag",
    "Instant Transmission 1ms",
    "Charging For 3 Episodes",
    "Next Time On Dragon Ball",
    "This Isnt Even My Final LAN",
    "SuperSaiyan3 Needs More Time",
    "Tail Regrowth Clinic",
    "Do Not Look At The Moon",
    "GreatApe_NoTailNoEntry",
    // this game's own
    "Ziku-kan Free Parking",
    "EX Fusion Regret Hotline",
    "Tekka Spiky Hair Salon",
    "Pinich Lost Again",
    "Metamo-Ring Lost And Found",
    "Timespace Hole Repair Crew",
    "Karoly Black Buffet",
];

/// mixes a number up, SplitMix64
fn mixed(seed: u64) -> u64 {
    let z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// the networks at a time (milliseconds) of the console's clock. Others each hour, which is how often the radar gets a use back.
/// In three hours of four the ten that fit, else nine
fn found(time: u64) -> Vec<&'static str> {
    let hour = time / HOUR;
    let count = if mixed(hour) % 4 == 0 { MOST - 1 } else { MOST };
    let mut names = NAMES.to_vec();
    for place in 0..count {
        let other = place + mixed(hour.wrapping_mul(MOST as u64 + 1) + 1 + place as u64) as usize % (names.len() - place);
        names.swap(place, other);
    }
    names.truncate(count);
    names
}

/// the console's answer to a scan with room for so many bytes: how many networks, and their records
pub fn scan(time: u64, room: usize) -> (u32, Vec<u8>) {
    let mut bytes = Vec::new();
    let mut count = 0;
    for (place, name) in found(time).into_iter().take(room / RECORD_SIZE).enumerate() {
        let mut record = [0u8; RECORD_SIZE];
        record[..4].copy_from_slice(&(name.len() as u32).to_le_bytes());
        record[4..4 + name.len()].copy_from_slice(name.as_bytes());
        // 3 bars down to none, the game shows the strongest first
        record[0x2E] = 3 - (place * 4 / MOST) as u8;
        bytes.extend_from_slice(&record);
        count += 1;
    }
    (count, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_and_differ() {
        for (at, name) in NAMES.iter().enumerate() {
            assert!((1..=LONGEST).contains(&name.len()), "{name}");
            assert!(name.bytes().all(|letter| (b' '..=b'~').contains(&letter)), "{name}");
            assert!(!NAMES[..at].contains(name), "{name} twice");
        }
    }

    #[test]
    fn nearly_all_the_radar_can_hold_each_hour_and_others_the_next() {
        for hour in 0..1000 {
            let mut names = found(hour * HOUR);
            assert_eq!(names, found(hour * HOUR + HOUR - 1));
            assert_ne!(names, found((hour + 1) * HOUR));
            names.sort_unstable();
            names.dedup();
            assert!(names.len() >= MOST - 1);
        }
    }

    #[test]
    fn no_more_than_the_game_has_room_for() {
        let (count, bytes) = scan(0, 2 * RECORD_SIZE + 5);
        assert_eq!((count, bytes.len()), (2, 2 * RECORD_SIZE));
        assert_eq!(bytes[4 + bytes[0] as usize], 0);
    }
}
