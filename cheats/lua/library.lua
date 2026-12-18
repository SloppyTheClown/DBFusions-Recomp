-- What the cheat scripts share: where the game (USA, v2.2.0) keeps its things and how to get at them.
--
-- Nothing in here is a heap address. Those move with the size of the game's files and tables, which is what broke
-- the old codes on a raised character limit. Everything starts at a global variable of the game, or is asked from one of
-- the game's own functions. Both are at the same place in the normal game and in one with a raised character limit.
--
-- The port itself provides:
--   cheat{ name = "Folder / Name", notes = "...", every = 1, run = function() ... end }
--        run is called once per frame while the cheat is on, or with every = 30 once in 30 frames
--   mem.read8 read16 read32 readfloat (address), mem.write8 write16 write32 writefloat (address, value),
--   mem.mapped (address, size)
--   game.call(address, ...)   calls a function of the game with up to 4 numbers, gives back what it returns
--   game.wait("reason")       ends the cheat for this frame, it's tried again in the next. Reading where nothing is does the same
--   pad.bits()                the buttons held, pad.held below is easier
--   print(...)                writes to the log
-- and Lua's own string, table, math and utf8.

local GLOBAL = {
  save_manager = 0x6FD854,  -- the save's fields, below
  characters   = 0x6FC1D0,  -- parameters of every character (base_param) and of the main characters
  looks        = 0x6FC140,  -- colours and parts of every character's model
  fighters     = 0x6FBD28,  -- the fighters of a battle, 0 outside one
  ultra_gauge  = 0x6FBF88,  -- both sides' ultra gauge, 0 outside a battle
}

local FUNCTION = {
  find_field      = 0x12ABF0,  -- (field table, crc of its name, 0) -> its 16 byte entry or 0
  own_character   = 0x42D678,  -- (address of the pointer to the owned array, character id): marks it met, puts it last in the list
  index_of_id     = 0x58FFF4,  -- (characters, id) -> index or -1
  record_of_index = 0x5904F0,  -- (characters, index) -> its parameters, they start with its id
  look_of_id      = 0x58D1F0,  -- (looks, crc) -> its look
}

local NONE16, NONE32 = 0xFFFF, 0xFFFFFFFF

-- a global that points at something, which may not be there yet
local function pointer(address, what)
  local value = mem.read32(address)
  if value == 0 then game.wait(what .. " isn't there yet") end
  return value
end

---------------------------------------------------------------------------------------------------- buttons
local BUTTON = { A = 0, B = 1, SELECT = 2, START = 3, RIGHT = 4, LEFT = 5, UP = 6, DOWN = 7, R = 8, L = 9, X = 10, Y = 11 }

-- pad.held("L", "UP"): are all of them held
function pad.held(...)
  local bits = pad.bits()
  for _, name in ipairs { ... } do
    local bit = BUTTON[name] or error("there's no button " .. tostring(name), 2)
    if bits & (1 << bit) == 0 then return false end
  end
  return true
end

---------------------------------------------------------------------------------------------------- the save
-- the save manager holds one table of fields per save file, a field is found by the crc32 of its name
local TABLE = { system = 0x55C, game = 0x578, character = 0x594, network = 0x5B0 }

save = {}

-- the 16 byte entry of a field: +0 crc, +4 type, +6 size in bytes, +8 its value, or the address of its data
function save.entry(file, crc)
  local entry = game.call(FUNCTION.find_field, pointer(GLOBAL.save_manager, "the save") + TABLE[file], crc, 0)
  if entry == 0 then game.wait(("the save has no field %08X yet"):format(crc)) end
  return entry
end

-- address and size of a field's data
function save.data(file, crc)
  local entry = save.entry(file, crc)
  return pointer(entry + 8, "the save's data"), mem.read16(entry + 6)
end

local FIELD = {
  events     = { "game", 0x768A76B7 },       -- 4096 u32, energies, dragon balls, training and story flags among them
  streetpass = { "game", 0x9C82D866 },       -- the character shown on StreetPass, right in the entry
  heroes     = { "character", 0x04B8EA06 },  -- the created main characters, 3 x 0x228
  owned      = { "character", 0x622B6251 },  -- 0x10 per character, as many as the character limit
  teams      = { "character", 0xAA0BF71B },
  moves      = { "character", 0x792C770E },  -- special move storage
  clothing   = { "character", 0x5A8012E7 },
}

local function entry_of(name) return save.entry(table.unpack(FIELD[name])) end
local function data_of(name) return save.data(table.unpack(FIELD[name])) end

-- offsets in the events field
EVENT = {
  energies      = 0x147C,  -- what you have of each
  energy_caps   = 0x14A4,  -- what you can have
  energy_totals = 0x1544,  -- collected altogether
  dragon_balls  = 0x14D8,  -- 1 = found
  trainings     = 0x3254,  -- 4 x 32 bits, 1 = done
  gohanks       = 0x0DAC,  -- bit 2 (value 4): Gohanks' QR code was scanned
}
function save.events()
  local address = data_of("events")
  return address
end

-- energy 1 to 5
function save.set_energy(energy, value) mem.write32(save.events() + EVENT.energies + (energy - 1) * 4, value) end

-- owns the pieces of clothing with these numbers, 0 to 133
CLOTHES = 134
function save.own_clothing(...)
  local bits = data_of("clothing") + 0x14
  for _, item in ipairs { ... } do
    local byte = bits + (item >> 3)
    mem.write8(byte, mem.read8(byte) | 1 << (item & 7))
  end
end

-- puts a special move in every free slot of the storage
function save.fill_moves(id)
  local SLOTS = 30
  local storage = data_of("moves") + 0x40  -- +0 how many, +4 their ids, u16
  local count = mem.read8(storage)
  for slot = count, SLOTS - 1 do mem.write16(storage + 4 + slot * 2, id) end
  if count < SLOTS then mem.write8(storage, SLOTS) end
end

-- puts a character on a team, team 1 is A, slot from 1
function save.set_team(team, slot, id)
  local PER_TEAM = 5
  mem.write32(data_of("teams") + 0xAC + ((team - 1) * PER_TEAM + slot - 1) * 4, id)
end

function save.set_streetpass(id) mem.write32(entry_of("streetpass") + 8, id) end

---------------------------------------------------------------------------------------------------- characters
characters = {}

local function parameters() return pointer(GLOBAL.characters, "the character data") end

-- number of a character in the tables, nil when the game has none with this id
function characters.index(id)
  local index = game.call(FUNCTION.index_of_id, parameters(), id)
  if index == NONE32 then return nil end
  return index
end

-- what the game sets on a character that joined, bit 0 alone is one you've met
local RECRUITED = 0x0B

-- entry of a character in the save: +0 experience, +4 +6 +8 its moves, +A place in the list, +C flags
function characters.entry(index)
  local owned, size = data_of("owned")
  if index >= size // 16 then error("the save has no character " .. index, 2) end
  return owned + index * 16
end

-- for index, entry in characters.all() do: every character but the main ones, as many as this game's character limit has.
-- Leaves out what the game's own character list does too: the giants, and numbers that only fill the table up
function characters.all()
  local RECORD, NAME = 0x54, 0x4C
  local owned, size = data_of("owned")
  local records = pointer(parameters() + 0x78, "the character data")
  local last = math.min(size // 16, mem.read32(parameters() + 0x7C)) - 1
  local index = 1
  return function()
    while index < last do
      index = index + 1
      if mem.read16(records + index * RECORD + NAME) ~= NONE16 then return index, owned + index * 16 end
    end
  end
end

function characters.met(entry) return mem.read8(entry + 0xC) & 1 ~= 0 end
function characters.recruited(entry) return mem.read8(entry + 0xC) & RECRUITED == RECRUITED end

-- marks a character as met, with the game's function for it
function characters.meet(id) game.call(FUNCTION.own_character, entry_of("owned") + 8, id) end

-- makes a character join, false when it already had
function characters.recruit(index)
  local entry = characters.entry(index)
  if characters.recruited(entry) then return false end
  characters.meet(mem.read32(game.call(FUNCTION.record_of_index, parameters(), index)))
  mem.write8(entry + 0xC, mem.read8(entry + 0xC) | RECRUITED)
  return true
end

-- experience, the game makes the level from it
LEVEL = { LOWEST = 1, THIRTY = 0x36DEE, HIGHEST = 0x2FFFFFF }
function characters.set_experience(entry, experience) mem.write32(entry, experience) end
-- slot 1 to 3
function characters.set_move(entry, slot, id) mem.write16(entry + 2 + slot * 2, id) end

---------------------------------------------------------------------------------------------------- the main character (CAC)
hero = {}

function hero.record()
  local address = data_of("heroes")
  return address
end

-- it keeps three looks: what it was made with, a second one, and the present one
hero.ORIGINAL, hero.SECOND, hero.PRESENT = 0x110, 0x164, 0x1B8
local LOOK = { top = 0x0, bottom = 0x4, boots = 0x8, hair = 0xC, accessory = 0x10, face = 0x14, size = 0x50 }
function hero.set_look(look, part, value)
  local address = hero.record() + look + LOOK[part]
  if part == "size" then
    mem.write8(address, value)
  elseif part == "face" then
    mem.write16(address, value)
  else
    mem.write32(address, value)
  end
end

hero.POWER, hero.TECH, hero.SPEED = 0, 1, 2
function hero.set_type(type) mem.write8(hero.record() + 0x5C, type) end

-- rank and moves are there twice, 0x60 apart
function hero.set_rank(rank)
  mem.write8(hero.record() + 0x55, rank)
  mem.write8(hero.record() + 0xB5, rank)
end
-- slot 1 to 3
function hero.set_move(slot, id)
  mem.write16(hero.record() + 0xA2 + slot * 2, id)
  mem.write16(hero.record() + 0x102 + slot * 2, id)
end

-- in the main character's own line of the character data
function hero.set_race(race) mem.write8(parameters() + 0x356, race) end
function hero.set_gender(gender) mem.write8(parameters() + 0x358, gender) end

---------------------------------------------------------------------------------------------------- models
looks = {}

-- ids of the main character's models, from the list at 0x5E0DCC in the game's code (there numbers 0, 17, 19 and 21)
looks.HERO, looks.DEFAULT, looks.FUSED, looks.SECOND = 0x1677722F, 0x521095BA, 0xDA6F3934, 0x3362C489

function looks.find(id)
  local look = game.call(FUNCTION.look_of_id, pointer(GLOBAL.looks, "the model data"), id)
  if look == 0 then game.wait("the model data isn't there yet") end
  return look
end

-- red, green and blue from 0 to 255
local COLOUR = { primary_hair = 0x38, secondary_hair = 0x44, tail = 0x98 }
function looks.set_colour(id, part, red, green, blue)
  local address = looks.find(id) + COLOUR[part]
  mem.writefloat(address, red / 255)
  mem.writefloat(address + 4, green / 255)
  mem.writefloat(address + 8, blue / 255)
end

local PART = { top = 0xF8, face = 0x108, size = 0x114 }
function looks.set_part(id, part, value)
  local address = looks.find(id) + PART[part]
  if part == "size" then
    mem.write8(address, value)
  elseif part == "face" then
    mem.write16(address, value)
  else
    mem.write32(address, value)
  end
end

---------------------------------------------------------------------------------------------------- battles
battle = {}

-- for fighter in battle.fighters(true) do: those on the player's side, false for the enemy's
function battle.fighters(players)
  local MOST = 10
  local manager = pointer(GLOBAL.fighters, "a battle")
  local count = math.min(mem.read32(manager + 0x2C), MOST)
  local index = 0
  return function()
    while index < count do
      index = index + 1
      local fighter = mem.read32(manager + index * 4)
      if fighter ~= 0 and (mem.read8(fighter + 0x2568) == 0) == players then return fighter end
    end
  end
end

-- what it has at +2588, the most it can have at +258C
function battle.fill_ki(fighter) mem.write32(fighter + 0x2588, mem.read32(fighter + 0x258C)) end

function battle.set_zenkai(fighter, points)
  local status = mem.read32(fighter + 0x25E8)
  if status ~= 0 then mem.write32(status + 0x5B4, points) end
end

-- sets a side's ultra gauge, without a value as full as it gets
-- +4 the player's, +8 the enemy's, +C what an ultra attack costs, +10 the most it holds, 16 bits as the old codes wrote them
function battle.set_ultra_gauge(players, value)
  local gauge = pointer(GLOBAL.ultra_gauge, "a battle")
  mem.write16(gauge + (players and 4 or 8), value or mem.read16(gauge + 0x10))
end
