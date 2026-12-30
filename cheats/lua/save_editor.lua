-- The Save Editor window's side in the game (runtime/save_editor_window.rs, served by scripts.rs): reads the save into one table
-- and writes the edits the window collects. It registers no cheat; the port asks for save_editor.snapshot() and
-- save_editor.apply(edits) by name, so the table is put into the real globals (_G), not into this file's own ones.
-- Addresses are v2.2.0's (USA). It uses the helpers of library.lua.

local M = {}
_G.save_editor = M

-- the same addresses library.lua keeps in its local GLOBAL / FUNCTION tables
local CHARACTERS_GLOBAL = 0x6FC1D0  -- the character data (base_param rows and the main characters)
local LOOKS_GLOBAL      = 0x6FC140  -- the models
local RECORD_OF_INDEX   = 0x5904F0  -- (characters, index) -> its parameters, they start with its id
local LOOK_OF_ID        = 0x58D1F0  -- (looks, crc) -> its look

-- the created main character's record (library hero.record()): its name, and two rows like a base_param row that are the
-- same in both until an EX fusion: the second is then the fused one, and the first keeps the unfused character for later
local NAME_AT, NAME_UNITS = 0xC, 7  -- UTF-16, 7 characters and a 0. At +0x1C comes the EX fusion's id, at +0x20 FLAGS: a longer write undoes the fusion
local HERO_ROWS = { 0x50, 0xB0 }
-- what a fusion has of its own is written only where the game reads it, as the DBF Save Editor 1.5 does; the rest in both rows
local OF_THE_FUSION = { rank = true, type = true }
local ROW = { rank = 5, race = 6, gender = 8, body_class = 9, pose = 0xA, second_pose = 0xB, type = 0xC, victory_pose = 0x4E }  -- the last is ours (mods/pose_options)
-- the same rows inside the character data, what the game uses at once: the hero's and the free fusion's (record 1)
local EARLIER = game.version == "jp-1.0.0" and 4 or 0  -- as in library.lua
local LIVE_ROWS = { [0] = 0x350 - EARLIER, [1] = 0x3A4 - EARLIER }
local LOOK_SIZE = 0x114 -- a model's size byte (library PART.size)
local MOVE_SLOTS, ENERGIES, DRAGON_BALLS = 3, 5, 7
local NO_MOVE = 0xFFFF

-- created-character records (field 04B8EA06, 0x228 bytes each): record 0 = the hero, record 1 = the free fusion
-- (DBF Save Editor Character.cs: ReadAvatar file offset 172, ReadFreeFusion 724 = 172 + 0x228).
local RECORD_SIZE = 0x228
local RECORD = { experience = 0, first = 4, second = 8, move_copy_gap = 0x60 }
-- a look is 0x54 bytes: 6 u32 part ids (top, bottom, head, hair, EX bracelet, face), 14 colours of 4 bytes (R G B, 1 unused)
-- from +0x18, and a packed word at +0x50 (0x42C860 reads it): bits 0-5 size, 6-9 tail, 10-12 gender, 13-16 race, 17 EX bracelet shown
local LOOK_PARTS, LOOK_COLOURS_AT, COLOURS = 6, 0x18, 14
local LOOK_WORD = 0x50
local SIZE_MASK, TAIL_SHIFT, TAIL_MASK, BRACELET_BIT = 0x3F, 6, 0xF << 6, 1 << 17
local SAIYAN_TAIL = 4  -- what the DBF Save Editor 1.5 sets (byte +0x51 = 1), also seen in a free fusion the game made
local BRACELET_PART, NO_PART = 5, 0xFFFFFFFF
-- flags byte of a record (+0x20): which of its looks and rows the game reads (0x42C860, 0x42C7E8), and that it's a free fusion
local FLAGS = 0x20
local FLAG = { USED = 1, SECOND = 2, PRESENT = 4, FREE_FUSION = 0x10 }
-- the game's own functions that read a record of the save again: (records, to, -1 = the row or look in use)
local RECORDS_OBJECT, RECORD_CHOSEN = 0xC2C - EARLIER, 0xF20  -- in the character data; in that object: the record its functions work on
local READ_ROW, READ_LOOK, IS_FREE_FUSION, SET_PARENTS = 0x42C7E8, 0x42C860, 0x590ED4, 0x426A20
-- the EX fusion of the hero, as the game's own menus do it (0x3C353C fuses, 0x3E3CC4 releases)
local EX_TABLE = 0x2FC - EARLIER  -- in the character data: the EX fusions, +4 the rows, +8 how many (ex_fusion_chara_no_param)
local EX_ROW = { size = 0x4C, first = 4, second = 8 }
local UNUSED_FILLER = 0x5110  -- the partner in rows that only fill the table up (loader/characters.rs)
local HERO_FUSED = { list = 0x328 - EARLIER, count = 0x330 - EARLIER, id = 0x40000 }  -- the fused hero, made when a save is loaded
local EX_MAKE     = 0x592164  -- (EX table, 0 = the hero, partner) -> the fused character, 0 when there is no such fusion
local SET_EXPERIENCE, FIND_LEVEL, FIND_VALUES = 0x408980, 0x4089A8, 0x40D460  -- (character[, experience]), called in this order by EX_MAKE
local EX_DONE_BIT = 0x42B060  -- (records, partner): marks the fusion as done
local EX_KEEP     = 0x4249B4  -- (characters, fused character): puts it into the save, takes the energies the first time
local EX_RELEASE  = 0x425598  -- (characters, the hero)
local CHARACTER_OF_ID = 0x590A70  -- (characters, id, -1) -> the character the game works with
local READ_CHARACTER  = 0x422F0C  -- (characters, character, 0): reads its values and moves from the save again
local FUSION_LOOK = 0x02D8484A  -- the free fusion's model
local IN_USE = 0xFFFFFFFF
local OWNED_FREE_FUSION = 1        -- the owned-character entry of the free fusion (the hero's is 0)
local FUSION_ACTIVE, EX_DONE = 0x0B, 0x20  -- flags byte (+0xC) of an entry: 0x0B/0x0F = active; bit 5 = EX fusion done (save-layout.md)
-- the teams (field AA0BF71B): name of team t (0..7) at +0x24 + t*0x10 (7 units), member count at +0xA4 + t, members from +0xAC (5 per team)
local TEAMS_FIELD = { "character", 0xAA0BF71B }
local TEAMS, TEAM_SIZE, TEAM_NAME_AT, TEAM_NAME_UNITS, TEAM_COUNT_AT, TEAM_MEMBERS_AT = 8, 5, 0x24, 7, 0xA4, 0xAC
local NO_MEMBER = 0xFFFFFFFF
local JOINED = 3  -- flags of an owned character (+0xC): met and joined; bit 3 is off while they are in a fusion

local function parameters()
  local value = mem.read32(CHARACTERS_GLOBAL)
  if value == 0 then game.wait("the character data isn't there yet") end
  return value
end

---------------------------------------------------------------------------------------------------- names
local function read_name(address, units)
  units = units or NAME_UNITS
  local text, unit = {}, 0
  while unit < units do
    local code = mem.read16(address + unit * 2)
    if code == 0 then break end
    unit = unit + 1
    if code >= 0xD800 and code < 0xDC00 and unit < units then
      local low = mem.read16(address + unit * 2)
      if low >= 0xDC00 and low < 0xE000 then
        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00)
        unit = unit + 1
      end
    end
    -- a lone surrogate isn't text
    text[#text + 1] = (code >= 0xD800 and code < 0xE000) and "?" or utf8.char(code)
  end
  return table.concat(text)
end

-- most: how many characters fit before the 0 (the default is a character's; a team's is as long)
local function write_name(address, name, most)
  most = most or NAME_UNITS
  local units = {}
  for _, code in utf8.codes(name) do
    if code >= 0x10000 then
      code = code - 0x10000
      if #units + 2 > most then break end
      units[#units + 1] = 0xD800 + (code >> 10)
      units[#units + 1] = 0xDC00 + (code & 0x3FF)
    else
      if #units + 1 > most then break end
      units[#units + 1] = code
    end
  end
  for unit = 1, most + 1 do mem.write16(address + (unit - 1) * 2, units[unit] or 0) end
end

---------------------------------------------------------------------------------------------------- reading
-- record 0 (the hero) or 1 (the free fusion), an address
local function avatar_record(index)
  if index ~= 0 and index ~= 1 then error("there's no created character " .. tostring(index), 0) end
  return hero.record() + index * RECORD_SIZE
end

-- the look the game shows, an address: a free fusion and a new game's hero have only the first
local function look_in_use(record)
  local flags = mem.read8(record + FLAGS)
  if flags & FLAG.PRESENT ~= 0 then return record + hero.PRESENT end
  return record + (flags & FLAG.SECOND ~= 0 and hero.SECOND or hero.ORIGINAL)
end

local function row_in_use(record)
  return record + HERO_ROWS[mem.read8(record + FLAGS) & FLAG.SECOND ~= 0 and 2 or 1]
end

-- the address of move 1 of the three the game reads (0x42CECC) and writes (0x42CA88): an EX fusion has its own
local MOVES_AT = 0xA4
local function moves_in_use(record)
  return record + MOVES_AT + (mem.read8(record + FLAGS) & FLAG.SECOND ~= 0 and RECORD.move_copy_gap or 0)
end

local function moves_view(record)
  local moves, first = {}, moves_in_use(record)
  for slot = 1, MOVE_SLOTS do moves[slot] = mem.read16(first + (slot - 1) * 2) end
  return moves
end

-- the whole record as hex text, what a .avt file is
local function record_text(record)
  local text = {}
  for at = 0, RECORD_SIZE - 1 do text[at + 1] = ("%02x"):format(mem.read8(record + at)) end
  return table.concat(text)
end

-- the look in use of a record: part ids, colours as {r, g, b}, tail and bracelet
local function look_view(record)
  local look = look_in_use(record)
  local word = mem.read32(look + LOOK_WORD)
  local view = { parts = {}, colours = {}, tail = word & TAIL_MASK ~= 0, bracelet = word & BRACELET_BIT ~= 0 }
  for part = 1, LOOK_PARTS do view.parts[part] = mem.read32(look + (part - 1) * 4) end
  for colour = 1, COLOURS do
    local at = look + LOOK_COLOURS_AT + (colour - 1) * 4
    view.colours[colour] = { mem.read8(at), mem.read8(at + 1), mem.read8(at + 2) }
  end
  return view
end

local function fusion_view()
  local record = avatar_record(1)
  local flags = mem.read8(characters.entry(OWNED_FREE_FUSION) + 0xC)
  local view = {
    active = flags & FUSION_ACTIVE == FUSION_ACTIVE,
    first = mem.read32(record + RECORD.first),
    second = mem.read32(record + RECORD.second),
    experience = mem.read32(record + RECORD.experience),
    name = read_name(record + NAME_AT),
    moves = moves_view(record),
    look = look_view(record),
    record = record_text(record),
  }
  for field, offset in pairs(ROW) do view[field] = mem.read8(row_in_use(record) + offset) end
  view.size = mem.read32(look_in_use(record) + LOOK_WORD) & SIZE_MASK
  return view
end

local function teams_view()
  local teams, base = {}, save.data(table.unpack(TEAMS_FIELD))
  for team = 0, TEAMS - 1 do
    local view = { name = read_name(base + TEAM_NAME_AT + team * 0x10, TEAM_NAME_UNITS), members = {} }
    for slot = 0, TEAM_SIZE - 1 do view.members[slot + 1] = mem.read32(base + TEAM_MEMBERS_AT + (team * TEAM_SIZE + slot) * 4) end
    teams[team + 1] = view
  end
  return teams
end

local function hero_view()
  local record = hero.record()
  local row = row_in_use(record)
  local view = { name = read_name(record + NAME_AT), moves = moves_view(record) }
  for field, offset in pairs(ROW) do view[field] = mem.read8(row + offset) end
  -- an EX fusion the game makes has none, the mod takes the hero's own
  view.victory_pose = mem.read8(record + HERO_ROWS[1] + ROW.victory_pose)
  view.size = mem.read32(look_in_use(record) + LOOK_WORD) & SIZE_MASK
  view.record = record_text(record)
  view.experience = mem.read32(record + RECORD.experience)
  view.look = look_view(record)
  -- who the hero is in an EX fusion with; the record keeps nobody as FFFFFFFF
  local fused = mem.read8(record + FLAGS) & FLAG.SECOND ~= 0
  view.fused_with = fused and mem.read32(record + RECORD.second) or NO_MEMBER
  return view
end

-- who the hero can be in an EX fusion with: the partners of the hero's rows, those of the mods too
local function hero_partners()
  local live = mem.read32(CHARACTERS_GLOBAL)
  local ex = live ~= 0 and mem.read32(live + EX_TABLE) or 0
  if ex == 0 then return {} end
  local rows, partners = mem.read32(ex + 4), {}
  for number = 0, mem.read32(ex + 8) - 1 do
    local row = rows + number * EX_ROW.size
    if mem.read32(row) & 0xFFFFFF == 0 and mem.read32(row + EX_ROW.first) == 0 then
      local partner = mem.read32(row + EX_ROW.second)
      if partner ~= 0 and partner ~= UNUSED_FILLER then partners[#partners + 1] = partner end
    end
  end
  return partners
end

local function characters_view()
  local list, params = {}, parameters()
  for index, entry in characters.all() do
    list[#list + 1] = {
      index = index,
      id = mem.read32(game.call(RECORD_OF_INDEX, params, index)),
      experience = mem.read32(entry),
      moves = { mem.read16(entry + 4), mem.read16(entry + 6), mem.read16(entry + 8) },
      met = characters.met(entry),
      recruited = characters.recruited(entry),
      ex_done = mem.read8(entry + 0xC) & EX_DONE ~= 0,
    }
  end
  return list
end

-- what fusion.lua needs
M.read_name, M.look_in_use = read_name, look_in_use
function M.hero_name() return read_name(hero.record() + NAME_AT) end

-- for the console's Save Editor (console/pages.lua), which shows a page at a time
M.views = { hero = hero_view, hero_partners = hero_partners, teams = teams_view }

-- everything the window shows; waits (game.wait) while the save isn't loaded
function M.snapshot()
  local view = {
    hero = hero_view(), hero_partners = hero_partners(), fusion = fusion_view(), teams = teams_view(), characters = characters_view(), energies = {}, dragon_balls = {},
  }
  local events = save.events()
  for energy = 0, ENERGIES - 1 do
    view.energies[energy + 1] = { amount = mem.read32(events + EVENT.energies + energy * 4), cap = mem.read32(events + EVENT.energy_caps + energy * 4) }
  end
  for ball = 0, DRAGON_BALLS - 1 do view.dragon_balls[ball + 1] = mem.read32(events + EVENT.dragon_balls + ball * 4) ~= 0 end
  return view
end

---------------------------------------------------------------------------------------------------- writing
-- a field of a created character's row: in the record, and in the live one (the row in use)
local function set_row(index, field, value)
  local record = avatar_record(index)
  if OF_THE_FUSION[field] then
    mem.write8(row_in_use(record) + ROW[field], value)
  else
    for _, row in ipairs(HERO_ROWS) do mem.write8(record + row + ROW[field], value) end
  end
  local live = mem.read32(CHARACTERS_GLOBAL)
  if live ~= 0 then mem.write8(live + LIVE_ROWS[index] + ROW[field], value) end
end

-- some bits of the packed word of the look in use
local function set_look_bits(index, mask, value)
  local at = look_in_use(avatar_record(index)) + LOOK_WORD
  mem.write32(at, mem.read32(at) & ~mask | value & mask)
end

-- The game copies a record's look (and a free fusion's row and parents) into the character data when a save is loaded.
-- Lets it do that again, so an edit is there without loading the save. The model on the screen follows when it's next made
local function read_again(index)
  local live, all = mem.read32(CHARACTERS_GLOBAL), mem.read32(LOOKS_GLOBAL)
  if live == 0 or all == 0 then return end
  local object = mem.read32(live + RECORDS_OBJECT)
  if object == 0 then return end
  local look = game.call(LOOK_OF_ID, all, index == 0 and looks.HERO or FUSION_LOOK)
  local chosen = mem.read32(object + RECORD_CHOSEN)
  mem.write32(object + RECORD_CHOSEN, index)
  local ok, problem = pcall(function()
    if index == 1 then
      if game.call(IS_FREE_FUSION, object) == 0 then return end
      local row = live + LIVE_ROWS[1]
      game.call(READ_ROW, object, row, IN_USE)
      -- as the loading code 0x429598 does: the name is number 1, and the two poses 0x2F and 0x30 aren't for this row
      mem.write16(row + 0x4C, 1)
      for _, pose in ipairs { ROW.pose, ROW.second_pose } do
        local value = mem.read8(row + pose)
        if value == 0x2F or value == 0x30 then mem.write8(row + pose, 0) end
      end
      local record = avatar_record(1)
      -- a released one keeps its record, but nobody in the list of characters
      local active = mem.read8(characters.entry(OWNED_FREE_FUSION) + 0xC) & FUSION_ACTIVE ~= 0
      game.call(SET_PARENTS, live, 1, active and mem.read32(record + RECORD.first) or NO_MEMBER, active and mem.read32(record + RECORD.second) or NO_MEMBER)
    end
    if look ~= 0 then game.call(READ_LOOK, object, look, IN_USE) end
  end)
  mem.write32(object + RECORD_CHOSEN, chosen)
  if not ok then error(problem, 0) end
end
M.read_again = read_again

-- the size is in the three looks of the record and in the model that is shown (skipped while that isn't there)
local function set_hero_size(value)
  value = value & SIZE_MASK
  for _, look in ipairs { hero.ORIGINAL, hero.SECOND, hero.PRESENT } do hero.set_look(look, "size", value) end
  local all = mem.read32(LOOKS_GLOBAL)
  if all ~= 0 then
    local live = game.call(LOOK_OF_ID, all, looks.HERO)
    if live ~= 0 then mem.write8(live + LOOK_SIZE, value) end
  end
end

local function in_range(edit, first, last)
  local index = edit.index or 0
  if index < first or index > last then error(("%s: number %d isn't %d to %d"):format(edit.field, index, first, last), 0) end
  return index
end

local function slot_of(edit)
  local slot = edit.slot or 0
  if slot < 1 or slot > MOVE_SLOTS then error(edit.field .. ": the move slot is 1 to 3", 0) end
  return slot
end

-- a number of edit.field's own range, e.g. the look's part 1 to 6
local function in_slots(edit, last)
  local slot = edit.slot or 0
  if slot < 1 or slot > last then error(("%s: the slot is 1 to %d"):format(edit.field, last), 0) end
  return slot
end

-- a team's address in the field and the team's number from 0
local function team_of(edit)
  return save.data(table.unpack(TEAMS_FIELD)), in_range(edit, 1, TEAMS) - 1
end

-- the member count is the number of filled slots (the game's own teams keep the filled ones first)
local function recount_team(base, team)
  local count = 0
  for slot = 0, TEAM_SIZE - 1 do
    if mem.read32(base + TEAM_MEMBERS_AT + (team * TEAM_SIZE + slot) * 4) ~= NO_MEMBER then count = count + 1 end
  end
  mem.write8(base + TEAM_COUNT_AT + team, count)
end

-- a free fusion that isn't used any more leaves its place in the teams to its first character, as in the game's 0x425F08
local function leave_teams(first)
  local base = save.data(table.unpack(TEAMS_FIELD))
  for team = 0, TEAMS - 1 do
    local members, there, was_in = {}, {}, false
    local function at(slot) return base + TEAM_MEMBERS_AT + (team * TEAM_SIZE + slot) * 4 end
    for slot = 0, TEAM_SIZE - 1 do there[mem.read32(at(slot))] = true end
    for slot = 0, TEAM_SIZE - 1 do
      local member = mem.read32(at(slot))
      if member == OWNED_FREE_FUSION then
        was_in = true
        member = there[first] and NO_MEMBER or first
      end
      if member ~= NO_MEMBER then members[#members + 1] = member end
    end
    if was_in then
      for slot = 0, TEAM_SIZE - 1 do mem.write32(at(slot), members[slot + 1] or NO_MEMBER) end
      recount_team(base, team)
    end
  end
end

local function set_fusion_active(on)
  local entry, record = characters.entry(OWNED_FREE_FUSION), avatar_record(1)
  if not on then
    mem.write8(entry + 0xC, 0)
    return leave_teams(mem.read32(record + RECORD.first))
  end
  if mem.read32(record + RECORD.first) == NO_MEMBER or mem.read32(record + RECORD.second) == NO_MEMBER then
    error("Choose both characters of the free fusion first", 0)
  end
  local flags = mem.read8(record + FLAGS)
  if flags & FLAG.USED == 0 then
    -- there was never one: it starts as a copy of the hero's look, values and moves
    local from = hero.record()
    local row, look = row_in_use(from), look_in_use(from)
    for at = 0, 0x50, 4 do mem.write32(record + HERO_ROWS[1] + at, mem.read32(row + at)) end
    for at = 0, LOOK_WORD, 4 do mem.write32(record + hero.ORIGINAL + at, mem.read32(look + at)) end
    for at = 0, (MOVE_SLOTS - 1) * 2, 2 do mem.write16(record + MOVES_AT + at, mem.read16(moves_in_use(from) + at)) end
    if read_name(record + NAME_AT) == "" then write_name(record + NAME_AT, read_name(from + NAME_AT)) end
    flags = 0
  end
  mem.write8(record + FLAGS, flags | FLAG.USED | FLAG.FREE_FUSION)
  characters.meet(OWNED_FREE_FUSION)
  mem.write8(entry + 0xC, mem.read8(entry + 0xC) | FUSION_ACTIVE)
end

-- a whole record from hex text. A fusion's makes the fusion active, as in the DBF Save Editor 1.5
local function set_record(index, text)
  if #text ~= RECORD_SIZE * 2 or text:find("%X") then error("that isn't a created character (.avt)", 0) end
  local record = avatar_record(index)
  local first, second = mem.read32(record + RECORD.first), mem.read32(record + RECORD.second)
  for at = 0, RECORD_SIZE - 1 do mem.write8(record + at, tonumber(text:sub(at * 2 + 1, at * 2 + 2), 16)) end
  if index == 1 then
    -- a main character's file names nobody it was fused from: the two chosen before stay
    if mem.read32(record + RECORD.first) == NO_MEMBER or mem.read32(record + RECORD.second) == NO_MEMBER then
      mem.write32(record + RECORD.first, first)
      mem.write32(record + RECORD.second, second)
    end
    return set_fusion_active(true)
  end
  -- a fusion's file as the main character: they aren't one
  local flags = mem.read8(record + FLAGS)
  if flags & FLAG.FREE_FUSION ~= 0 then
    mem.write32(record + RECORD.first, NO_MEMBER)
    mem.write32(record + RECORD.second, NO_MEMBER)
  end
  mem.write8(record + FLAGS, flags & ~FLAG.FREE_FUSION | FLAG.USED)
  local live = mem.read32(CHARACTERS_GLOBAL)
  if live == 0 then return end
  for _, offset in pairs(ROW) do mem.write8(live + LIVE_ROWS[0] + offset, mem.read8(row_in_use(record) + offset)) end
end

-- slot 1 to 3, only the moves in use: an unfused character's own ones stay as they are
local function set_created_move(index, slot, value)
  mem.write16(moves_in_use(avatar_record(index)) + (slot - 1) * 2, value)
end

-- What the game does with a partner's flags, but only for one who has joined: anybody else stays as they were
local function keep_unless_joined(partner, change)
  local index = characters.index(partner)
  local entry = index and characters.entry(index)
  local flags = entry and mem.read8(entry + 0xC)
  change()
  if entry and flags & JOINED ~= JOINED then mem.write8(entry + 0xC, flags) end
end

-- The game gives a fusion the higher experience of the two, and the hero keeps it when released. Here the hero stays on
-- the level the save has, otherwise trying a strong partner would raise it for good
local function with_own_experience(character, experience)
  game.call(SET_EXPERIENCE, character, experience)
  game.call(FIND_LEVEL, character)
  game.call(FIND_VALUES, character)
end

-- the hero's EX fusion partner, an id or 0xFFFFFFFF to release it. The game makes the values, look and moves
local function set_hero_partner(partner)
  local record = hero.record()
  local now = mem.read8(record + FLAGS) & FLAG.SECOND ~= 0 and mem.read32(record + RECORD.second) or NO_MEMBER
  if partner == now then return end
  local live = mem.read32(CHARACTERS_GLOBAL)
  local object = live ~= 0 and mem.read32(live + RECORDS_OBJECT) or 0
  if object == 0 then game.wait("the character data isn't there yet") end
  local there = partner == NO_MEMBER
  for _, id in ipairs(hero_partners()) do there = there or id == partner end
  if not there then error(("the hero has no EX fusion with 0x%X"):format(partner), 0) end
  -- the game doesn't look whether its list has the fused hero, and works with address 0 then
  local list, fused_there = mem.read32(live + HERO_FUSED.list), false
  for number = 0, mem.read32(live + HERO_FUSED.count) - 1 do
    fused_there = fused_there or mem.read32(mem.read32(list + number * 4) + 4) == HERO_FUSED.id
  end
  if not fused_there then game.wait("the fused hero isn't there yet") end

  local chosen, experience = mem.read32(object + RECORD_CHOSEN), mem.read32(record + RECORD.experience)
  mem.write32(object + RECORD_CHOSEN, 0)
  local ok, problem = pcall(function()
    if now ~= NO_MEMBER then
      local who = game.call(CHARACTER_OF_ID, live, 0, NO_MEMBER)
      with_own_experience(who, experience)
      keep_unless_joined(now, function() game.call(EX_RELEASE, live, who) end)
      -- it takes the moves off the hero, the ones in the save come back with this
      game.call(READ_CHARACTER, live, who, 0)
    end
    if partner ~= NO_MEMBER then
      local fused = game.call(EX_MAKE, mem.read32(live + EX_TABLE), 0, partner)
      if fused == 0 then error(("the game made no EX fusion with 0x%X"):format(partner), 0) end
      with_own_experience(fused, experience)
      -- done already, so it costs no energies
      game.call(EX_DONE_BIT, object, partner)
      keep_unless_joined(partner, function() game.call(EX_KEEP, live, fused) end)
    end
  end)
  mem.write32(object + RECORD_CHOSEN, chosen)
  if not ok then error(problem, 0) end
end

-- the same change for every field is one function: [field] = function(edit)
local WRITERS = {
  -- record = edit.index, 0 the hero or 1 the free fusion
  ["avatar.experience"] = function(edit) mem.write32(avatar_record(edit.index or 0) + RECORD.experience, edit.value) end,
  ["avatar.name"] = function(edit) write_name(avatar_record(edit.index or 0) + NAME_AT, tostring(edit.value)) end,
  ["avatar.move"] = function(edit) set_created_move(edit.index or 0, slot_of(edit), edit.value) end,
  -- the look in use only; slot 1 to 6 (top, bottom, head, hair, EX bracelet, face), value the part id
  ["avatar.part"] = function(edit)
    mem.write32(look_in_use(avatar_record(edit.index or 0)) + (in_slots(edit, LOOK_PARTS) - 1) * 4, edit.value)
  end,
  -- value: 0 = hidden, else the bracelet's part id, used when the look has none
  ["avatar.bracelet"] = function(edit)
    local index = edit.index or 0
    set_look_bits(index, BRACELET_BIT, edit.value ~= 0 and BRACELET_BIT or 0)
    local part = look_in_use(avatar_record(index)) + (BRACELET_PART - 1) * 4
    if edit.value ~= 0 and mem.read32(part) == NO_PART then mem.write32(part, edit.value) end
  end,
  ["avatar.tail"] = function(edit)
    set_look_bits(edit.index or 0, TAIL_MASK, edit.value ~= 0 and SAIYAN_TAIL << TAIL_SHIFT or 0)
  end,
  ["avatar.record"] = function(edit) set_record(edit.index or 0, tostring(edit.value)) end,
  -- the characters fused, value an id or 0xFFFFFFFF for nobody
  ["fusion.first"] = function(edit) mem.write32(avatar_record(1) + RECORD.first, edit.value) end,
  ["fusion.second"] = function(edit) mem.write32(avatar_record(1) + RECORD.second, edit.value) end,
  ["fusion.active"] = function(edit) set_fusion_active(edit.value ~= 0) end,
  ["fusion.size"] = function(edit) set_look_bits(1, SIZE_MASK, edit.value) end,
  -- slot 1 to 14 in the order of the Changing Room's colours, value 0xRRGGBB; the 4th byte stays as it is
  ["avatar.colour"] = function(edit)
    local at = look_in_use(avatar_record(edit.index or 0)) + LOOK_COLOURS_AT + (in_slots(edit, COLOURS) - 1) * 4
    mem.write8(at, edit.value >> 16 & 0xFF)
    mem.write8(at + 1, edit.value >> 8 & 0xFF)
    mem.write8(at + 2, edit.value & 0xFF)
  end,
  -- index 1 to 8
  ["team.name"] = function(edit)
    local base, team = team_of(edit)
    write_name(base + TEAM_NAME_AT + team * 0x10, tostring(edit.value), TEAM_NAME_UNITS)
  end,
  -- index 1 to 8, slot 1 to 5, value a character's id (0 the hero, 1 the free fusion) or 0xFFFFFFFF for nobody
  ["team.member"] = function(edit)
    local base, team = team_of(edit)
    mem.write32(base + TEAM_MEMBERS_AT + (team * TEAM_SIZE + in_slots(edit, TEAM_SIZE) - 1) * 4, edit.value)
    recount_team(base, team)
  end,
  ["hero.name"] = function(edit) write_name(hero.record() + NAME_AT, tostring(edit.value)) end,
  ["hero.fused_with"] = function(edit) set_hero_partner(edit.value) end,
  ["hero.size"] = function(edit) set_hero_size(edit.value) end,
  ["hero.move"] = function(edit) set_created_move(0, slot_of(edit), edit.value) end,
  ["character.experience"] = function(edit) characters.set_experience(characters.entry(edit.index), edit.value) end,
  -- slot 1 to 3, value the move's id (0xFFFF = none)
  ["character.move"] = function(edit) characters.set_move(characters.entry(edit.index), slot_of(edit), edit.value) end,
  ["character.recruit"] = function(edit) characters.recruit(edit.index) end,
  ["energy.amount"] = function(edit)
    mem.write32(save.events() + EVENT.energies + (in_range(edit, 1, ENERGIES) - 1) * 4, edit.value)
  end,
  ["energy.cap"] = function(edit)
    mem.write32(save.events() + EVENT.energy_caps + (in_range(edit, 1, ENERGIES) - 1) * 4, edit.value)
  end,
  ["dragon_ball"] = function(edit)
    mem.write32(save.events() + EVENT.dragon_balls + (in_range(edit, 1, DRAGON_BALLS) - 1) * 4, edit.value ~= 0 and 1 or 0)
  end,
  ["all.recruit"] = function() for index in characters.all() do characters.recruit(index) end end,
  -- the recruited ones, as the cheat "All Secondary Characters LVL 100" does (2_team_members.lua)
  ["all.level100"] = function()
    for _, entry in characters.all() do
      if characters.recruited(entry) then characters.set_experience(entry, LEVEL.HIGHEST) end
    end
  end,
}
for field in pairs(ROW) do
  WRITERS["hero." .. field] = function(edit) set_row(0, field, edit.value) end
  WRITERS["fusion." .. field] = function(edit) set_row(1, field, edit.value) end
end

-- edits: array of { field = "hero.pose", index = 0, slot = 0, value = 0x2B } (value a number, a string for hero.name).
-- Fields: hero.name|rank|race|gender|body_class|size|pose|second_pose|victory_pose|type|fused_with (an id of hero_partners or 0xFFFFFFFF, before
-- the other changes of the hero), hero.move (slot 1 to 3),
-- character.experience|move|recruit (index = the character's number in the save), energy.amount|cap (index 1 to 5),
-- dragon_ball (index 1 to 7, value 0 or 1), all.recruit, all.level100,
-- avatar.experience|name|move (slot 1 to 3)|part (slot 1 to 6)|colour (slot 1 to 14, 0xRRGGBB) with index 0 = the hero, 1 = the free
-- fusion, avatar.bracelet (0 or a part id)|tail (0 or 1)|record (hex text of a .avt), fusion.first|second|active|size and the
-- fields of hero's row, team.name (index 1 to 8, text), team.member (index 1 to 8, slot 1 to 5, value an id or 0xFFFFFFFF).
-- Snapshot, besides these: hero.experience|look|record|fused_with (the EX fusion's other character, FFFFFFFF = not fused), hero_partners = {ids}, fusion = {active, first, second, and the hero's},
-- teams = {{name, members}} x 8, per character ex_done; look = {parts = 6 ids, colours = 14 {r, g, b}, tail, bracelet}. An unknown field is an error; writing is
-- repeatable, so a wait for the save in the middle just means it's done again in the next frame
function M.apply(edits)
  for _, edit in ipairs(edits) do
    local write = WRITERS[edit.field] or error("there's no field " .. tostring(edit.field), 0)
    write(edit)
  end
  local changed = {}
  for _, edit in ipairs(edits) do
    if edit.field:find("^avatar%.") then changed[edit.index or 0] = true end
    if edit.field:find("^fusion%.") then changed[1] = true end
  end
  for index = 0, 1 do
    if changed[index] then read_again(index) end
  end
end
