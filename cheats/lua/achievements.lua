-- Recomp Achievements: finds out what the player has done, for RecompLauncher (runtime/achievements.rs). No cheat, and nothing here
-- writes to the game. The port calls achievements.step a few times a second, and only when the launcher started the game.
--
-- Everything is read from the save's own fields, so it doesn't matter how something was done. The names given to game.achievement
-- are the "event" names of docs/recomplauncher-achievements.json; the launcher knows the achievements by them, so never rename one.
-- What a save has when it is loaded is reported as earlier: it is kept, but doesn't count for rankings.
--
--   game.achievement(name, earlier)   game.save_loaded()   game.presence(text)

_G.achievements = {}  -- the port finds the step by this name, a global of this file alone would not be seen
local achievements = _G.achievements

-- the missions, by the hash of adventure/comm/ev_mission.bin. The game counts them itself: main mission 52 is the numbers' 52
local MISSIONS = {
  [0x573AD5FB] = "goku_joins",          -- main 5, Add Goku to Your Team!
  [0x557C6BA2] = "first_barrier",       -- main 8, Break through the Sky Barrier!
  [0xC7C24A9E] = "ginyu_force",         -- main 17
  [0x0CD2B854] = "cell",                -- main 28, Beat Cell at Cell Games Arena!
  [0x27AF138E] = "great_ape_broly",     -- main 35
  [0xE621CC4E] = "tournament_final",    -- main 43, the semifinal is won
  [0x7D851416] = "shenron",             -- main 50, Summon Shenron!
  [0xB944DD53] = "story_end",           -- main 52, Defeat Ultra Pinich! 53 and 54 are the same fight's next parts: a finished save never has them done
  [0xDC26549F] = "legendary_champion",  -- main 55
  [0x503268D0] = "universe_6",          -- sub 122
  [0x5B6E2FED] = "future_gohanks",      -- sub 123
}
local RETURN_OF_C, RETURN_OF_F = 0x54BF1462, 0x573BC00C  -- sub 118 and 119
-- main missions; all others are sub missions. The spare ones 124 to 129 are left out
local MAIN = {}
for _, id in ipairs {
  0x51F11710, 0x53B7A949, 0x5275C37E, 0x2572F3E8, 0xBC7BA252, 0x573AD5FB, 0x56F8BFCC, 0x54BE0195, 0x557C6BA2, 0xC8137111, 0xCA55CF48, 0xCB97A57F,
  0xBC9095E9, 0xCED8B3FA, 0xCF1AD9CD, 0xCD5C6794, 0xCC9E0DA3, 0xC7C24A9E, 0xC60020A9, 0x099DAED1, 0x0BDB1088, 0x7CDC201E, 0x7EC2CAED, 0xE5D571A4,
  0x0A197ABF, 0x7D1E4A29, 0x0F566C3A, 0x0E94060D, 0x0CD2B854, 0x0D10D263, 0x20A6BB52, 0x22E0050B, 0x55E7359D, 0x23226F3C, 0x266D79B9, 0x27AF138E,
  0x50A82318, 0x25E9ADD7, 0xE1286492, 0xE36EDACB, 0xE2ACB0FC, 0xE7E3A679, 0xE621CC4E, 0xE4677217, 0xE5A51820, 0xDC26549F, 0x78CA0293, 0x7A8CBCCA,
  0x7B4ED6FD, 0x7E01C078, 0x7FC3AA4F, 0x7D851416, 0xB944DD53,
} do MAIN[id] = true end
local MAIN_MISSIONS = 53  -- how many of them a finished save has
-- 124 to 129, never given; 51, 53 and 54 are parts of others and never done by themselves
local NOT_COUNTED = {}
for _, id in ipairs { 0xEB32F655, 0x9C35C6C3, 0xE974480C, 0x9E73789A, 0xE8B6223B, 0x9FB112AD, 0x7C477E21, 0xBB02630A, 0xBAC0093D } do NOT_COUNTED[id] = true end

-- { how many, event }
local SUB_MISSIONS = { { 10, "sub_missions_10" }, { 30, "sub_missions_30" }, { 66, "sub_missions_all" } }  -- of 68: 67 and 76 are copies of 68 and 66, a finished save has never seen them
local ALLIES       = { { 25, "allies_25" }, { 75, "allies_75" }, { 150, "allies_150" }, { 250, "allies_250" } }  -- of 295 who are no EX fusion
local EX_FUSIONS   = { { 1, "ex_fusion_1" }, { 10, "ex_fusion_10" }, { 50, "ex_fusion_50" }, { 100, "ex_fusion_100" } }
local TRAININGS    = { { 25, "trainings_25" }, { 100, "trainings_100" } }  -- 110 in a save that has nearly everything
-- and each training by itself, "training_" with its line in reward/reward.bin, 000 to 117, which is also its bit in the save (0x4F347C).
-- The list has the game's own name for it. The last three came with the update
local EACH_TRAINING, TRAINING_LINES = "training_%03d", 118
local CLOTHING     = { { 50, "clothing_50" }, { 90, "clothing_90" } }
local LEVEL_50     = { { 1, "level_50" } }
local LEVEL_100    = { { 1, "level_100" }, { 5, "level_100_team" } }

local FIELD = {
  events   = { "game", 0x768A76B7 },
  heroes   = { "character", 0x04B8EA06 },
  owned    = { "character", 0x622B6251 },
  clothing = { "character", 0x5A8012E7 },
  unused   = { "character", 0x9730FEAD },  -- what cheats unlocked is marked here (library.lua)
}
local MISSION = { count = 0x100, size = 0xC, flags = 0x10, id = 0x18, DONE = 2 }  -- in events, as 0x17FE00 looks for them
local OWNED = { size = 0x10, mark = 0xE, flags = 0xC, RECRUITED = 0x0B, EX_DONE = 0x20 }
local CREATED = { size = 0x228, name = 0xC, flags = 0x20, EX_FUSED = 2, FREE_FUSION = 0x10 }
local CLOTHING_SETS = { owned = 0x14, words = 5 }
local MARKED = { clothing = 0x4, trainings = 0x18 }  -- in unused, a bit for each that only a cheat gave (MARKS in library.lua)
local CHARACTERS = {
  global = 0x6FC1D0, table = game.version == "jp-1.0.0" and 0x74 or 0x78,
  size = 0x54, kind = 0x7, EX_FUSION = 1,  -- of its line in the table
  FIRST = 2, LAST = 1033,                  -- the game's own; behind them are fillers and the characters of mods
}
local EXPERIENCE = { LEVEL_50 = 1041250, LEVEL_100 = 8332500 }  -- runtime/save_editor_levels.txt, the lines 50 and 100
local AT_ONCE = 130          -- characters looked at in one step
local MISSIONS_LOADED = 3    -- so many more missions done at once: another save was loaded
local TITLE = { scenes = 0x6FD868, scene = 0x460, menu = 0xEC, vtable = 0x6D8834 }  -- as in library.lua

local held = {}      -- the events that were reported since the save was loaded
local loaded = true  -- a save was just loaded: what it has is from before
local last_missions
local scan           -- the count of characters that is going on
local counts         -- of the last whole one
local presence

local function bits(value)
  local count = 0
  while value ~= 0 do value, count = value & (value - 1), count + 1 end
  return count
end

local function data(name) return save.data(table.unpack(FIELD[name])) end

local function report(event)
  if held[event] then return end
  held[event] = true
  game.achievement(event, loaded)
end

local function report_counts(count, goals)
  for _, goal in ipairs(goals) do
    if count >= goal[1] then report(goal[2]) end
  end
end

-- the title screen's menu is there: the save in memory isn't played yet
local function in_title()
  if not mem.mapped(TITLE.scenes, 4) then return false end
  local scenes = mem.read32(TITLE.scenes)
  if scenes == 0 or not mem.mapped(scenes + TITLE.scene, 4) then return false end
  local scene = mem.read32(scenes + TITLE.scene)
  if scene == 0 or not mem.mapped(scene + TITLE.menu, 4) then return false end
  local menu = mem.read32(scene + TITLE.menu)
  return menu ~= 0 and mem.mapped(menu, 4) and mem.read32(menu) == TITLE.vtable
end

local function start_over()
  held, loaded, scan, counts, last_missions, presence = {}, true, nil, nil, nil, nil
end

local function look_at_missions(events)
  local done, main, sub = {}, 0, 0
  for number = 0, MISSION.count - 1 do
    local at = events + number * MISSION.size
    if mem.read8(at + MISSION.flags) & MISSION.DONE ~= 0 then
      local id = mem.read32(at + MISSION.id)
      if MAIN[id] then
        done[id], main = true, main + 1
      elseif id ~= 0 and not NOT_COUNTED[id] then
        done[id], sub = true, sub + 1
      end
    end
  end
  return done, main, sub
end

-- goes on with the count of characters, true when all of them were looked at
local function look_at_characters()
  local owned, size = data("owned")
  local records = mem.read32(mem.read32(CHARACTERS.global) + CHARACTERS.table)
  scan = scan or { next = CHARACTERS.FIRST, allies = 0, ex_fusions = 0, level_50 = 0, level_100 = 0 }
  local last = math.min(CHARACTERS.LAST, size // OWNED.size - 1)
  for index = scan.next, math.min(scan.next + AT_ONCE - 1, last) do
    local entry = owned + index * OWNED.size
    local flags = mem.read8(entry + OWNED.flags)
    if flags & (OWNED.RECRUITED | OWNED.EX_DONE) ~= 0 and mem.read8(entry + OWNED.mark) == 0 then
      local is_ex_fusion = mem.read8(records + index * CHARACTERS.size + CHARACTERS.kind) == CHARACTERS.EX_FUSION
      if is_ex_fusion and flags & OWNED.EX_DONE ~= 0 then scan.ex_fusions = scan.ex_fusions + 1 end
      if flags & OWNED.RECRUITED == OWNED.RECRUITED then
        if not is_ex_fusion then scan.allies = scan.allies + 1 end
        local experience = mem.read32(entry)
        if experience >= EXPERIENCE.LEVEL_50 then scan.level_50 = scan.level_50 + 1 end
        if experience >= EXPERIENCE.LEVEL_100 then scan.level_100 = scan.level_100 + 1 end
      end
    end
  end
  scan.next = scan.next + AT_ONCE
  if scan.next <= last then return false end
  counts, scan = scan, nil
  return true
end

-- never done: scripts.rs calls it as long as the launcher listens
function achievements.step()
  if in_title() then start_over() return false end
  local heroes = data("heroes")
  if mem.read16(heroes + CREATED.name) == 0 then start_over() return false end  -- no game is started yet
  local events = data("events")

  local done, main, sub = look_at_missions(events)
  local missions = main + sub
  if last_missions and (missions < last_missions or missions >= last_missions + MISSIONS_LOADED) then start_over() end
  last_missions = missions

  -- a save that was just loaded is judged as a whole, once the characters are counted
  local counted = look_at_characters()
  if loaded and not counted then return false end
  if loaded then game.save_loaded() end

  for id, event in pairs(MISSIONS) do
    if done[id] then report(event) end
  end
  if done[RETURN_OF_C] and done[RETURN_OF_F] then report("old_enemies") end
  report_counts(sub, SUB_MISSIONS)

  local main_character = mem.read8(heroes + CREATED.flags)
  if main_character & CREATED.EX_FUSED ~= 0 then report("hero_ex_fusion") end
  if mem.read8(heroes + CREATED.size + CREATED.flags) & CREATED.FREE_FUSION ~= 0 then report("free_fusion") end

  local trainings, marked = 0, data("unused")
  for word = 0, 12, 4 do
    local done_here = mem.read32(events + EVENT.trainings + word) & ~mem.read32(marked + MARKED.trainings + word)
    trainings = trainings + bits(done_here)
    for bit = 0, 31 do
      local line = word * 8 + bit
      if done_here >> bit & 1 ~= 0 and line < TRAINING_LINES then report(EACH_TRAINING:format(line)) end
    end
  end
  report_counts(trainings, TRAININGS)
  local clothing, pieces = data("clothing") + CLOTHING_SETS.owned, 0
  for word = 0, CLOTHING_SETS.words - 1 do
    pieces = pieces + bits(mem.read32(clothing + word * 4) & ~mem.read32(marked + MARKED.clothing + word * 4))
  end
  report_counts(pieces, CLOTHING)

  report_counts(counts.allies, ALLIES)
  report_counts(counts.ex_fusions, EX_FUSIONS)
  report_counts(counts.level_50, LEVEL_50)
  report_counts(counts.level_100, LEVEL_100)
  loaded = false

  local text = main >= MAIN_MISSIONS and ("Story finished, %d allies"):format(counts.allies)
    or ("Main mission %d of %d, %d allies"):format(main + 1, MAIN_MISSIONS, counts.allies)
  if text ~= presence then
    presence = text
    game.presence(text)
  end
  return false
end
