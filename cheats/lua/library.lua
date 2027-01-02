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
--   game.call_changed(...)     the same with what mods and the port change in it. Only for functions that read or work out something
--   game.wait("reason")       ends the cheat for this frame, it's tried again in the next. Reading where nothing is does the same
--   game.ask("question")      asks the player Yes or No while the game waits: nil until there's an answer, so ask again in the
--                             next frame; more lines explain the question
--   game.version              which game this is: "2.2.0" the American one with its update, "1.0.0" without it, "eu-" and "jp-" before
--                             it for the European and the Japanese one. The addresses in the scripts are the American v2.2.0's,
--                             the port puts those of the game that runs in their place, 0 for what it doesn't have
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

-- in the character data: the table of every character, how many it has, and the main character's own line.
-- The Japanese game without its update has all of them 4 bytes earlier (its 0x586F24 against the American 0x5904F0)
local EARLIER = game.version == "jp-1.0.0" and 4 or 0
local CHARACTER_DATA = { table = 0x78 - EARLIER, count = 0x7C - EARLIER, hero = 0x350 - EARLIER }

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
  unused     = { "character", 0x9730FEAD },  -- 0x9F0 bytes the game never touches, ours for the marks below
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

-- What a cheat unlocks is there while you play and isn't saved: it gets a mark, and mods/cheat_unlocks leaves everything with one out of
-- the save file. That is for characters, clothing, training and dragon balls. When the game itself gives the same thing, the mark goes.
-- What the Save Editor, the QR codes and mods give has none.
unlocks = {}
local MARKS = { any = 0x0, clothing = 0x4, trainings = 0x18, dragon_balls = 0x28, SIZE = 0x2C }  -- in the unused field, as cheat_unlocks.c has them
local MARK, MARKED, HAD_ORDER, OLD_FLAGS = 0xE, 0x80, 0x40, 0x3F  -- of a character: a byte of the entry, with the flags from before
local by_cheat = false

local cheat_ends = setmetatable({}, { __close = function() by_cheat = false end })
local add_cheat = cheat
function cheat(description)
  local run = description.run
  if type(run) == "function" then
    description.run = function(...)
      local _ <close> = cheat_ends  -- also when it stops in the middle
      by_cheat = true
      return run(...)
    end
  end
  return add_cheat(description)
end

local function marks()
  local address = data_of("unused")
  return address
end

-- sets these bits of a word of the save. `mark`: where in the marks its bits are
function unlocks.bits(address, bits, mark)
  local now = mem.read32(address)
  local new = bits & ~now
  mark = marks() + mark
  if not by_cheat then
    mem.write32(mark, mem.read32(mark) & ~bits)
  elseif new ~= 0 then
    mem.write32(mark, mem.read32(mark) | new)
    mem.write32(marks() + MARKS.any, 1)
  end
  if new ~= 0 then mem.write32(address, now | bits) end
end

-- change() changes the flags of this character
local function unlocks_character(entry, change)
  local old, flags = mem.read8(entry + MARK), mem.read8(entry + 0xC)
  local had_order = mem.read16(entry + 0xA) ~= 0xFFFF and HAD_ORDER or 0  -- its place in the list
  change()
  if not by_cheat then
    mem.write8(entry + MARK, 0)
  elseif old ~= 0 then
    mem.write8(entry + MARK, old)
  elseif mem.read8(entry + 0xC) ~= flags then
    mem.write8(entry + MARK, MARKED | had_order | flags & OLD_FLAGS)
    mem.write32(marks() + MARKS.any, 1)
  end
end

-- everything that has a mark becomes the save's own
function unlocks.keep()
  local all = marks()
  if mem.read32(all + MARKS.any) == 0 then return end
  local owned, size = data_of("owned")
  for entry = owned, owned + size - 16, 16 do
    if mem.read8(entry + MARK) ~= 0 then mem.write8(entry + MARK, 0) end
  end
  for offset = 0, MARKS.SIZE - 4, 4 do mem.write32(all + offset, 0) end
end

function unlocks.trainings()
  local trainings = save.events() + EVENT.trainings
  for word = 0, 3 do unlocks.bits(trainings + word * 4, 0xFFFFFFFF, MARKS.trainings + word * 4) end
end

-- ball 1 to 7
function unlocks.dragon_ball(ball)
  local address, mark = save.events() + EVENT.dragon_balls + (ball - 1) * 4, marks() + MARKS.dragon_balls
  if mem.read32(address) ~= 0 then return end
  mem.write32(address, 1)
  mem.write32(mark, mem.read32(mark) | 1 << (ball - 1))
  mem.write32(marks() + MARKS.any, 1)
end

-- energy 1 to 5
function save.set_energy(energy, value) mem.write32(save.events() + EVENT.energies + (energy - 1) * 4, value) end

-- owns the pieces of clothing with these numbers, 0 to 133
CLOTHES = 134
function save.own_clothing(...)
  local owned, words = data_of("clothing") + 0x14, {}
  for _, item in ipairs { ... } do words[item >> 5] = (words[item >> 5] or 0) | 1 << (item & 31) end
  for word, bits in pairs(words) do unlocks.bits(owned + word * 4, bits, MARKS.clothing + word * 4) end
end

-- puts a special move in the free slots of the storage, at most 30 of it: the game has 30 slots, the port thousands
function save.fill_moves(id)
  local MOST = 30
  local field, size = data_of("moves")
  local storage = field + 0x40  -- +0 how many, +4 their ids, u16
  local slots = (size - 0x44) // 2
  local count = mem.read32(storage)
  local filled = math.min(slots, count + MOST)
  for slot = count, filled - 1 do mem.write16(storage + 4 + slot * 2, id) end
  if filled > count then mem.write32(storage, filled) end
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
  local records = pointer(parameters() + CHARACTER_DATA.table, "the character data")
  local last = math.min(size // 16, mem.read32(parameters() + CHARACTER_DATA.count)) - 1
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
function characters.meet(id)
  local index = characters.index(id)
  local function meet() game.call(FUNCTION.own_character, entry_of("owned") + 8, id) end
  if index then unlocks_character(characters.entry(index), meet) else meet() end
end

-- makes a character join, false when it already had
function characters.recruit(index)
  local entry = characters.entry(index)
  if characters.recruited(entry) then
    if not by_cheat then mem.write8(entry + MARK, 0) end
    return false
  end
  unlocks_character(entry, function()
    game.call(FUNCTION.own_character, entry_of("owned") + 8, mem.read32(game.call(FUNCTION.record_of_index, parameters(), index)))
    mem.write8(entry + 0xC, mem.read8(entry + 0xC) | RECRUITED)
  end)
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
    -- only its 6 bits, the 2 above belong to the tail (read by the game's 0x42C860)
    mem.write8(address, mem.read8(address) & 0xC0 | value & 0x3F)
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
function hero.set_race(race) mem.write8(parameters() + CHARACTER_DATA.hero + 6, race) end
function hero.set_gender(gender) mem.write8(parameters() + CHARACTER_DATA.hero + 8, gender) end

---------------------------------------------------------------------------------------------------- what a room shares
shared = {}

local function set_of(list)
  local set = {}
  for _, id in ipairs(list) do set[id] = true end
  return set
end

-- which teams have something that isn't the same for everyone in the room (runtime/scripts.rs asks): bit 0 is team A.
-- characters, parts: ids; moves: rows of ex_skill_equip_param, as saves have them; pairs: two ids after each other, who can
-- fuse in a battle for only some of the players: together they'd become different fighters
function shared.teams(characters_, moves_, parts_, pairs_)
  local TEAMS, PER_TEAM, COUNTS, MEMBERS = 8, 5, 0xA4, 0xAC
  local HEROES, HERO_SIZE, HERO_FLAGS, HERO_MOVES, SECOND_MOVES = 3, 0x228, 0x20, 0xA4, 0x104
  local PARTS = 6
  local not_shared, moves, parts = set_of(characters_), set_of(moves_), set_of(parts_)
  local heroes, base = hero.record(), data_of("teams")

  local function has_moves(address)
    for slot = 0, 2 do
      if moves[mem.read16(address + slot * 2)] then return true end
    end
    return false
  end
  local known = {}
  local function refused(id)
    -- 58FFF4 ignores these bits too, it turns ids into numbers
    id = id & 0xF0FFFFFF
    if known[id] ~= nil then return known[id] end
    local answer = not_shared[id] or false
    if not answer and id < HEROES then
      -- only what the game uses now: a main character in an EX fusion has another row of moves, and a look of its own
      local record = heroes + id * HERO_SIZE
      local flags = mem.read8(record + HERO_FLAGS)
      local look = flags & 4 ~= 0 and hero.PRESENT or flags & 2 ~= 0 and hero.SECOND or hero.ORIGINAL
      answer = has_moves(record + (flags & 2 ~= 0 and SECOND_MOVES or HERO_MOVES))
      for part = 0, PARTS - 1 do
        if parts[mem.read32(record + look + part * 4)] then answer = true end
      end
    elseif not answer then
      local index = characters.index(id)
      answer = index ~= nil and has_moves(characters.entry(index) + 4)
    end
    known[id] = answer
    return answer
  end

  local result = 0
  for team = 0, TEAMS - 1 do
    local there, bad = {}, false
    for slot = 0, math.min(mem.read8(base + COUNTS + team), PER_TEAM) - 1 do
      local id = mem.read32(base + MEMBERS + (team * PER_TEAM + slot) * 4)
      if id ~= NONE32 then
        there[id] = true
        bad = refused(id) or bad
      end
    end
    for at = 1, #pairs_, 2 do bad = bad or there[pairs_[at]] and there[pairs_[at + 1]] end
    if bad then result = result | 1 << team end
  end
  return result
end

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

---------------------------------------------------------------------------------------------------- joining
-- Characters a mod lets join "automatically" arrive the way an update's reward does: on the title screen, the reward
-- page and "... has become your ally!". The loader passes their ids to the port as FUSIONS_JOIN, the port calls
-- joins.step with them (scripts.rs). It does what the start page's sequencer 0x403568 does for its own rewards
-- once the title is shown and the update rewards were given.
local TITLE = {
  -- the title scene's menu: *(*(*0x6FD868 + 0x460) + 0xEC). Found in a memory dump of a v2.2.0 run (2026-12-20): 0x6FD868
  -- points to an object with vtable 0x6DE3B0, its +0x460 to the scene (vtable 0x6DE980), its +0xEC to the menu
  scenes         = 0x6FD868,
  scene          = 0x460,
  scene_menu     = 0xEC,
  menu_vtable    = 0x6D8834,
  depth          = 0x508,       -- pages open on the menu
  entry_size     = 0x18,        -- entry i of the menu at i * 0x18
  entry_page     = 0x448,       -- the page of an entry
  entry_hash     = 0x44C,       -- its hash
  start_hash     = 0xCCA336D1,  -- the start page, lowest, vtable 0x6DC6A8; the title screen itself
  page_state     = 0x2C,        -- a byte, 2 = shown
  SHOWN          = 2,
  start_step     = 0x8C,        -- 0 = on to the title, 2 and 3 = notifications
  reward_block   = 0x44F0,      -- argument of the reward page, 0x36B94C resets it
  reward_count   = 0x48AC,      -- the reward list (start + 0x4894, 0x50 bytes): how many
  reward_ids     = 0x48B0,      -- their ids, 4 bytes each
  reward_levels  = 0x48D8,      -- their levels, a byte each, 0 = the character's own
  MOST_REWARDS   = 10,          -- room in the list
  reward_hash    = 0x18CBF136,  -- the reward page, vtable 0x6D95EC; its step 4 (0x39AC40) adds them with 0x423DC8
  save_object    = 0x6FCDF4,    -- global: *it + 0x4988 = the save object
  save_of_object = 0x4988,
  given_first    = 0x3B48,      -- in the save object: the first and second block of update rewards were given
  given_second   = 0x3B49,
}
FUNCTION.reset_reward = 0x36B94C  -- (reward block)
FUNCTION.open_page    = 0x3F2A54  -- (page, hash of the new one, its argument, 1)

joins = { given = {}, needs = {} }  -- needs: what has to be done before an id joins, as loader/unlocks.rs writes it (scripts.rs);
                        -- given: ids handed out since the port started, never twice even if they don't count as met;
                        -- hidden: the start page whose logo hide_title hid
-- the start page, when the title screen is shown with nothing on it; nil otherwise
local function title_start_page()
  local scenes = mem.read32(TITLE.scenes)
  if scenes == 0 or not mem.mapped(scenes, TITLE.scene + 4) then return nil end
  local scene = mem.read32(scenes + TITLE.scene)
  if scene == 0 or not mem.mapped(scene, TITLE.scene_menu + 4) then return nil end
  local menu = mem.read32(scene + TITLE.scene_menu)
  if menu == 0 or not mem.mapped(menu, TITLE.depth + 4) or mem.read32(menu) ~= TITLE.menu_vtable then return nil end
  if mem.read32(menu + TITLE.depth) ~= 1 or mem.read32(menu + TITLE.entry_hash) ~= TITLE.start_hash then return nil end
  local start = mem.read32(menu + TITLE.entry_page)
  if start == 0 or mem.read8(start + TITLE.page_state) ~= TITLE.SHOWN or mem.read8(start + TITLE.start_step) ~= 0 then return nil end
  local object = mem.read32(TITLE.save_object)
  local save_object = object ~= 0 and mem.read32(object + TITLE.save_of_object) or 0
  if save_object == 0 or mem.read8(save_object + TITLE.given_first) == 0 or mem.read8(save_object + TITLE.given_second) == 0 then
    return nil
  end
  return start
end

-- Like the sequencer 0x403568 after each page it opens over the title (user's fourth loader test 2026-12-20: Tora showed
-- behind the logo without it). The game hides the whole logo layout (its root, vtable +0x38 with 0), but then our reward
-- page never shows and the flow stops (headless 2026-12-20; the same when hiding "Null_0", or its two effect models
-- Model_info01_efc01(_red01) and "Null_kirakira"). So only the pictures and texts that draw the logo are hidden here: the
-- picture children of "Null_0" (Picture_logo01 with its text, ring and _k01 layers), "Text_copyright", "Text_version",
-- and "Picture_text_pic01" (PRESS BUTTON TO START) as the game does. Pane tree read headless 2026-12-20: first child link
-- at +8, next sibling link at +0xC, both pointing 4 bytes into the child (0x541CF8 walks it the same way).
-- "Model_title_logo01" is only the intro's 3D effect: hiding it, clearing its flags or scaling it changed nothing.
-- start+0x8C = 2: when the start page is shown again (vtable 0x6DC6A8 +0x28 = 0x403CE8 runs the sequencer) it plays the
-- title's intro again, shows Picture_text_pic01 and clears +0x8C. joins.step (show_title) then shows the hidden parts
-- and restarts the intro on "Null_0" the way the sequencer does; without that restart the whole logo stood over the
-- intro's burst (headless 2026-12-20, step every 15 frames).
local LOGO = {
  layout_hash  = 0x1ED91FCA,  -- 0x3F2F10(start, this) = the layout with the logo, copyright, version (literal 0x4038A0)
  text_hash    = 0x895F72A4,  -- the layout with "Picture_text_pic01" (literal 0x4038A4)
  text_name    = 0x4038F4,    -- the string "Picture_text_pic01" in code.bin
  logo_name    = 0x4038A8,    -- the string "Null_0" in code.bin: the logo's pictures are its children
  part_names   = { 0x4038B0, 0x4038C0 },  -- "Text_copyright", "Text_version" in code.bin
  picture_vtable = 0x6DF4B4,  -- picture panes; the effect models are 0x6DF210, Null_kirakira 0x6DF0E0
  first_child  = 0x8,         -- a pane's link to its first child (child = link - 4)
  next_sibling = 0xC,         -- a child's link to the next one
  visible      = 0x170,       -- a pane's flags, bit 0 = shown
  set_visible  = 0x38,        -- vtable slot: (object, shown), 0x53BC50 for panes
  HIDDEN_STEP  = 2,           -- start+0x8C as after the game's own first update rewards
}
FUNCTION.layout_of   = 0x3F2F10  -- (page, hash)
FUNCTION.find_part   = 0x541CF8  -- (layout, name, -1)
FUNCTION.play_anim   = 0x1257F4  -- (part, animation, 0): the sequencer's re-show calls it with 2 then 0 on Null_0

local function set_visible(object, shown)
  if object ~= 0 then game.call(mem.read32(mem.read32(object) + LOGO.set_visible), object, shown) end
end

local function logo_node(start)
  return game.call(FUNCTION.find_part, game.call(FUNCTION.layout_of, start, LOGO.layout_hash), LOGO.logo_name, 0xFFFFFFFF)
end

-- the parts of the title that are shown now and draw the logo, copyright and version
local function logo_parts(start)
  local layout = game.call(FUNCTION.layout_of, start, LOGO.layout_hash)
  local parts = {}
  local function add(part) if part ~= 0 and mem.read8(part + LOGO.visible) & 1 ~= 0 then parts[#parts + 1] = part end end
  for _, name in ipairs(LOGO.part_names) do add(game.call(FUNCTION.find_part, layout, name, 0xFFFFFFFF)) end
  local logo = logo_node(start)
  local link = logo ~= 0 and mem.read32(logo + LOGO.first_child) or 0
  while link ~= 0 and #parts < 32 do
    local child = link - 4
    if mem.read32(child) == LOGO.picture_vtable then add(child) end
    link = mem.read32(child + LOGO.next_sibling)
  end
  return parts
end

local function hide_title(start)
  if mem.read8(start + TITLE.start_step) ~= 0 then return end
  joins.hidden_parts = logo_parts(start)
  for _, part in ipairs(joins.hidden_parts) do set_visible(part, 0) end
  set_visible(game.call(FUNCTION.find_part, game.call(FUNCTION.layout_of, start, LOGO.text_hash), LOGO.text_name, 0xFFFFFFFF), 0)
  mem.write8(start + TITLE.start_step, LOGO.HIDDEN_STEP)
  joins.hidden = start
end

local function show_title(start)
  if joins.hidden ~= start then return end
  for _, part in ipairs(joins.hidden_parts) do set_visible(part, 1) end
  local logo = logo_node(start)
  if logo ~= 0 then
    game.call(FUNCTION.play_anim, logo, 2, 0)
    game.call(FUNCTION.play_anim, logo, 0, 0)
  end
  joins.hidden, joins.hidden_parts = nil, nil
end

-- What the game's QR codes gave. Bandai Namco's codes are hard to come by now, so every game has it from the start (user
-- 2026-12-27; these were cheats before, with the same ids, moves and level)
qr = {
  LEVEL = 30,
  characters = {
    { id = 0x4450, moves = { 0x00C0, 0x0251 } },          -- Tanks
    { id = 0x4460, moves = { 0x028E, 0x0BA8, 0x01D1 } },  -- Great Satanman
    { id = 0x4470, moves = { 0x093C, 0x0A13 } },          -- Gorus
  },
  clothing = { 0x37, 0x52, 0x53, 0x5B },                  -- Hit, Beerus, Whis and Cabba outfits
  GOHANKS = 4,                                            -- the bit of EVENT.gohanks
}

local HERO_NAME = 0xC  -- in the main character's record: 0 until a game is started

local function game_started() return mem.read16(hero.record() + HERO_NAME) ~= 0 end

-- the clothes, and Gohanks' event in Baba's Palace. scripts.rs calls it now and then: a new game begins without them
function qr.step()
  if not game_started() then return false end
  local flags = save.events() + EVENT.gohanks
  local now = mem.read8(flags)
  if now & qr.GOHANKS == 0 then
    mem.write8(flags, now | qr.GOHANKS)
    save.own_clothing(table.unpack(qr.clothing))
    print("qr: Gohanks' event and the clothes are there")
  end
  return false
end

-- one that joined has its moves and at least its level. entry: its place in the save
local function qr_values(character, entry)
  for slot, move in ipairs(character.moves) do
    local now = mem.read16(entry + 2 + slot * 2)
    if now == 0 or now == NONE16 then characters.set_move(entry, slot, move) end
  end
  if mem.read32(entry) < LEVEL.THIRTY then characters.set_experience(entry, LEVEL.THIRTY) end
end

-- Characters a mission gives, for a save that has the mission done and never met them. A mission can't be done again, so they
-- would be out of reach: seen with Pinich No.003, the third reward of main mission 52 (user, 2026-12-29)
local MISSION_REWARDS = {
  { mission = 0xB944DD53, id = 0x4440 },  -- both from the game's adventure/comm/ev_mission.bin
}
-- in the events field, as 0x17FE00 looks for a mission that is done
local MISSIONS = { count = 0x100, size = 0xC, flags = 0x10, id = 0x18, DONE = 2 }

local function mission_done(mission)
  local events = save.events()
  for number = 0, MISSIONS.count - 1 do
    local at = events + number * MISSIONS.size
    if mem.read32(at + MISSIONS.id) == mission then return mem.read8(at + MISSIONS.flags) & MISSIONS.DONE ~= 0 end
  end
  return false
end

-- What a mod can ask for before a character joins, by its letter; the same as in mods/unlock_needs/unlock_needs.c, which has the
-- game's functions for each. Places in the events field: a bit for each line of the Training List, a number for each thing counted
local TRAININGS_DONE, COUNTERS = 0x3254, 0x327C
local MET, DEFEATED, FUSED = 1, 4, 0x20
local function has_flag(value, flag)
  local index = characters.index(tonumber(value, 16))
  return index ~= nil and mem.read8(characters.entry(index) + 0xC) & flag ~= 0
end
local NEEDS = {
  M = function(value) return mission_done(tonumber(value, 16)) end,
  O = function(value) return has_flag(value, MET) end,
  D = function(value) return has_flag(value, DEFEATED) end,
  F = function(value) return has_flag(value, FUSED) end,
  A = function(value)
    local found = 0
    for _, entry in characters.all() do if characters.met(entry) then found = found + 1 end end
    return found >= tonumber(value)
  end,
  T = function(value)
    local line = tonumber(value)
    return mem.read32(save.events() + TRAININGS_DONE + (line >> 5) * 4) >> (line & 31) & 1 ~= 0
  end,
  C = function(value)
    local counter, least = value:match("^(%d+)-(%d+)$")
    return counter ~= nil and mem.read32(save.events() + COUNTERS + tonumber(counter) * 4) >= tonumber(least)
  end,
}
-- what isn't known is never met
function joins.needs_met(id)
  for letter, value in (joins.needs[id] or ""):gmatch("(%a)([^,]*)") do
    if not NEEDS[letter] or not NEEDS[letter](value) then return false end
  end
  return true
end

-- ids, and behind them those of done missions
local function with_mission_rewards(ids)
  local all = table.move(ids, 1, #ids, 1, {})
  for _, reward in ipairs(MISSION_REWARDS) do
    if mission_done(reward.mission) then all[#all + 1] = reward.id end
  end
  return all
end

-- The game without its update has no reward page: there they join quietly, once a main character has its name.
-- Never done, as a new game may be started later and has none of them
function joins.without_page(ids)
  if not game_started() then game.wait("no game is started or loaded") end
  for _, character in ipairs(qr.characters) do
    local index = characters.index(character.id)
    if index and characters.recruit(index) then
      qr_values(character, characters.entry(index))
      print(("joins: character %X arrives"):format(character.id))
    end
  end
  for _, id in ipairs(with_mission_rewards(ids)) do
    local index = characters.index(id)
    if index and not characters.met(characters.entry(index)) and joins.needs_met(id) then
      characters.recruit(index)
      print(("joins: character %X arrives"):format(id))
    end
  end
  return false
end

-- ids: list of character ids. Gives the ones never met, 10 at a time, those of the QR codes and what done missions still owe.
-- true when none is left to give or may still be earned
function joins.step(ids)
  if LOGO.text_name == 0 then return joins.without_page(ids) end
  local start = title_start_page()
  if not start then game.wait("the title screen isn't shown") end
  show_title(start)
  local giving, levels = {}, {}
  for _, character in ipairs(qr.characters) do
    local index = characters.index(character.id)
    if index and joins.given[character.id] then
      qr_values(character, characters.entry(index))  -- the page has just added it
    elseif index and not characters.recruited(characters.entry(index)) then
      giving[#giving + 1] = character.id
      levels[character.id] = qr.LEVEL
    end
  end
  local waiting = false  -- somebody has to be earned first: looked at again each time the title screen is shown
  for _, id in ipairs(with_mission_rewards(ids)) do
    local index = characters.index(id)
    if index and not joins.given[id] and not characters.met(characters.entry(index)) and #giving < TITLE.MOST_REWARDS then
      if joins.needs_met(id) then giving[#giving + 1] = id else waiting = true end
    end
  end
  if #giving == 0 then return not waiting end
  game.call(FUNCTION.reset_reward, start + TITLE.reward_block)
  for slot, id in ipairs(giving) do
    joins.given[id] = true
    mem.write32(start + TITLE.reward_ids + (slot - 1) * 4, id)
    mem.write8(start + TITLE.reward_levels + slot - 1, levels[id] or 0)
  end
  mem.write32(start + TITLE.reward_count, #giving)
  game.call(FUNCTION.open_page, start, TITLE.reward_hash, start + TITLE.reward_block, 1)
  hide_title(start)
  print(("joins: %d characters arrive"):format(#giving))
  return false
end
