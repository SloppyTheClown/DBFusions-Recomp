-- The created main character (CAC): type, body, face, hair, clothes, race, gender and rank

for _, type in ipairs { { "POWER", hero.POWER }, { "TECH", hero.TECH }, { "SPEED", hero.SPEED } } do
  cheat {
    name = "Main Character Type (No more Rebirth wishes to change it) / " .. type[1],
    notes = "Requires saving and quitting to activate",
    run = function() hero.set_type(type[2]) end,
  }
end

local FOLDER = "CAC's Cosmetic Codes / "

-- in the save, and on two of the main character's models
local function set_present(part, value, other_model)
  hero.set_look(hero.PRESENT, part, value)
  looks.set_part(looks.HERO, part, value)
  looks.set_part(other_model, part, value)
end

for size = 0, 0x12 do
  cheat { name = ("%sCAC's Body Size / %X"):format(FOLDER, size), run = function() set_present("size", size, looks.DEFAULT) end }
end

for _, face in ipairs {
  { "Broly", 0x5AC }, { "Goku (Young)", 0x1C }, { "Kid Buu", 0x163C }, { "Elderly Face", 0x64C }, { "Vegito", 0x27C },
} do
  cheat { name = FOLDER .. "CAC's Face / " .. face[1], run = function() set_present("face", face[2], looks.DEFAULT) end }
end

for _, hair in ipairs {
  { "Uub", 0x15EB }, { "Raditz", 0x14CB }, { "Raditz w/ Scouter", 0x142CB }, { "Perfect 16", 0xF8B }, { "Super 17", 0x44B },
  { "Great Sayaiman Helmet", 0xCB }, { "Pinich", 0xCAB }, { "SSJ Pinich", 0x4CAB }, { "Android 19 Cap", 0x41B },
  { "Goku (Young)", 0x1B }, { "Goku (Whis Seal)", 0x2B }, { "Goku (SSJ4)", 0x5B }, { "Barlot", 0xF5B },
  { "Janembu", 0xFBB }, { "Broly", 0x5AB },
} do
  cheat {
    name = FOLDER .. "CAC's Hair / " .. hair[1],
    run = function()
      hero.set_look(hero.ORIGINAL, "hair", hair[2])
      hero.set_look(hero.SECOND, "hair", hair[2])
    end,
  }
end

local SSJ4, EX_SAIYAN_ARMOUR, ULTRA_PINICH = { "SSJ4", 0x8000B8 }, { "Ex Saiyan Armour", 0x800348 }, { "Ultra Pinich", 0x88C468 }
for _, top in ipairs { SSJ4, EX_SAIYAN_ARMOUR, ULTRA_PINICH } do
  cheat { name = FOLDER .. "CAC's Top / CAC's Original / " .. top[1], run = function() hero.set_look(hero.ORIGINAL, "top", top[2]) end }
end
for _, top in ipairs { SSJ4, EX_SAIYAN_ARMOUR } do
  cheat { name = FOLDER .. "CAC's Top / CAC's Present / " .. top[1], run = function() set_present("top", top[2], looks.SECOND) end }
end

for number, race in ipairs { "Saiyan", "Earthling", "OffWorlder", "Alien", "Namekian" } do
  cheat { name = FOLDER .. "CAC's Race / " .. race, run = function() hero.set_race(number - 1) end }
end
for number, gender in ipairs { "Male", "Female" } do
  cheat { name = FOLDER .. "CAC's Gender / " .. gender, run = function() hero.set_gender(number - 1) end }
end

for number, rank in ipairs { "C", "B", "A", "S", "G", "Glitch" } do
  cheat { name = "CAC Rank / " .. rank .. " Rank", run = function() hero.set_rank(number - 1) end }
end
