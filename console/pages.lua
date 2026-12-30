-- The menus "Cheats" and "Save Editor" of the console build, as lists (console/README.md). menus.c draws them and passes the buttons on,
-- lua_host.c calls pages.open, pages.key, pages.typed and pages.show. The changes themselves are made by save_editor.lua, as in the port.
--
-- A page is { title, note, count = n, item = function(i) -> { label, value, change = f(amount), open = f() } }.
-- list{...} makes one of ready items. value may be a function.

local MOVE, CHANGE, OPEN, BACK, SEARCH, TAP = 1, 2, 3, 4, 5, 6  -- console.h
local NOBODY, NO_MOVE = 0xFFFFFFFF, 0xFFFF

pages = {}
_G.pages = pages
local stack = {}
local message  -- shown in the place of the note till the next button

local function push(page)
  page.line, page.first = 1, 1
  stack[#stack + 1] = page
end
local function pop() stack[#stack] = nil end

local function list(title, items, note)
  return { title = title, note = note, count = #items, item = function(i) return items[i] end }
end

local function edit(field, value, index, slot)
  save_editor.apply { { field = field, value = value, index = index, slot = slot } }
end

local function clamp(value, least, most) return math.max(least, math.min(most, value)) end

-- "Are you sure?": menus.c draws it as a question of the game, with these two as its answers
local function ask(title, note, run)
  local page = list(title, {
    { label = "Yes", open = function() pop() run() message = "Done." end },
    { label = "No", open = pop },
  }, note)
  page.asks = true
  push(page)
  page.line = 2
end

---------------------------------------------------------------------------------------------------- cheats
-- the names are paths: "Character Swaps / Team A / Slot 1 / CAC"
local function cheat_tree()
  local root = { folders = {}, items = {}, all = {} }
  for number, cheat in ipairs(console.cheats()) do
    local folder, name = root, cheat.name
    while true do
      folder.all[#folder.all + 1] = number
      local first, rest = name:match("^(.-) / (.+)$")
      if not first then break end
      local next_folder = folder.folders[first]
      if not next_folder then
        next_folder = { folders = {}, items = {}, all = {} }
        folder.folders[first] = next_folder
        folder.items[#folder.items + 1] = { folder = next_folder, name = first }
      end
      folder, name = next_folder, rest
    end
    folder.items[#folder.items + 1] = { number = number, name = name, notes = cheat.notes }
  end
  return root
end

local function how_many_on(folder)
  local on = 0
  for _, number in ipairs(folder.all) do if console.cheat_state(number) ~= "off" then on = on + 1 end end
  return on
end

local function toggle(number)
  if not console.cheat_switch(number, console.cheat_state(number) == "off") then message = "Too many are on already." end
end

local function cheat_folder(folder, title)
  local items = {}
  if folder.top then
    items[1] = {
      label = "Switch all off",
      open = function() for _, number in ipairs(folder.all) do console.cheat_switch(number, false) end end,
    }
  end
  for _, item in ipairs(folder.items) do
    if item.folder then
      items[#items + 1] = {
        label = item.name .. " >",
        value = function()
          local on = how_many_on(item.folder)
          return on > 0 and on .. " on" or ""
        end,
        open = function() push(cheat_folder(item.folder, item.name)) end,
      }
    else
      local function switch() toggle(item.number) end
      items[#items + 1] = {
        label = item.name,
        value = function() return console.cheat_state(item.number) end,
        note = item.notes,
        open = switch, change = switch,
      }
    end
  end
  return list(title, items)
end

---------------------------------------------------------------------------------------------------- levels
-- LEVEL_ROWS: build_code.py, from runtime/save_editor_levels.txt; row n = the experience level n needs
local HIGHEST_LEVEL = 100
local function level_of(experience)
  if experience >= LEVEL.HIGHEST then return HIGHEST_LEVEL end
  local level = 1
  for number, needed in ipairs(LEVEL_ROWS) do
    if needed > experience then break end
    level = number
  end
  return level
end
local function experience_of(level) return level >= HIGHEST_LEVEL and LEVEL.HIGHEST or LEVEL_ROWS[level] end

---------------------------------------------------------------------------------------------------- choosing from a long list
-- find(text) -> an array of values, name(value) -> text, choose(value); first: items on top
local function chooser(title, find, name, choose, first)
  first = first or {}
  local page = { title = title, text = "" }
  local found
  function page.look(text)
    page.text, found = text, find(text)
    page.count = #first + #found
    page.line, page.first = 1, 1
    page.note = text == "" and "X: search" or ("X: search   \"%s\": %d"):format(text, #found)
  end
  function page.item(i)
    if i <= #first then return first[i] end
    local value = found[i - #first]
    return { label = name(value), open = function() pop() choose(value) end }
  end
  page.look("")
  return page
end

local MOST_MOVES = 4000
local function move_name(id) return id == NO_MOVE and "-" or console.move_name(id) or ("#%d"):format(id) end
local function choose_move(title, choose)
  push(chooser(title, function(text) return console.find_moves(text, MOST_MOVES) end, move_name, choose,
    { { label = "(none)", open = function() pop() choose(NO_MOVE) end } }))
end

local function character_label(index)
  local name, number = console.character_name(index)
  return ("%d %s"):format(number or 0, name or "?")
end
local function name_of_id(id)
  if id == NOBODY then return "-" end
  if id == 0 then return "(your character)" end
  if id == 1 then return "(free fusion)" end
  local index = characters.index(id)
  return index and character_label(index) or ("#%X"):format(id)
end

---------------------------------------------------------------------------------------------------- the hero
local WORDS = {
  type = { "Power", "Technique", "Speed" },
  rank = { "C", "B", "A", "S", "G" },
  race = { "Saiyan", "Earthling", "Offworlder", "Alien", "Namekian" },
  gender = { "Male", "Female" },
  body_class = { "Normal", "Fat", "Huge", "Giant" },
}
local MOST_SIZE, POSES, VICTORY_POSES, NAME_LETTERS = 21, 49, 51, 7

local function hero_page()
  local hero_now
  local function read() hero_now = save_editor.views.hero() end
  read()
  local function set(field, value, index, slot)
    edit(field, value, index, slot)
    read()
  end
  local function words(label, field)
    return {
      label = label,
      value = function() return WORDS[field][hero_now[field] + 1] or tostring(hero_now[field]) end,
      change = function(amount) set("hero." .. field, clamp(hero_now[field] + (amount > 0 and 1 or -1), 0, #WORDS[field] - 1)) end,
    }
  end
  local function pose(label, field, victory, count)
    return {
      label = label,
      value = function() return console.pose_name(victory, hero_now[field]) or tostring(hero_now[field]) end,
      change = function(amount) set("hero." .. field, (hero_now[field] + amount) % count) end,
    }
  end
  local items = {
    {
      label = "Name", value = function() return hero_now.name end,
      open = function()
        pages.typing = { text = hero_now.name, most = NAME_LETTERS, done = function(text) if text ~= "" then set("hero.name", text) end end }
      end,
    },
    {
      label = "Level", value = function() return tostring(level_of(hero_now.experience)) end,
      change = function(amount) set("avatar.experience", experience_of(clamp(level_of(hero_now.experience) + amount, 1, HIGHEST_LEVEL)), 0) end,
    },
    words("Type", "type"), words("Rank", "rank"), words("Race", "race"), words("Gender", "gender"),
    pose("Standing pose", "pose", false, POSES), pose("Second pose", "second_pose", false, POSES),
    pose("Victory pose", "victory_pose", true, VICTORY_POSES),
    words("Body class", "body_class"),
    {
      label = "Body size", value = function() return tostring(hero_now.size) end,
      change = function(amount) set("hero.size", clamp(hero_now.size + amount, 0, MOST_SIZE)) end,
    },
  }
  for slot = 1, 3 do
    items[#items + 1] = {
      label = "Move " .. slot, value = function() return move_name(hero_now.moves[slot]) end,
      open = function() choose_move("Move " .. slot, function(id) set("hero.move", id, nil, slot) end) end,
    }
  end
  items[#items + 1] = {
    label = "EX fusion", value = function() return name_of_id(hero_now.fused_with) end,
    open = function()
      local partners = { { label = "(nobody)", open = function() pop() set("hero.fused_with", NOBODY) end } }
      for _, id in ipairs(save_editor.views.hero_partners()) do
        partners[#partners + 1] = { label = name_of_id(id), open = function() pop() set("hero.fused_with", id) end }
      end
      push(list("EX fusion with", partners, "Values, look and moves become the fusion's"))
    end,
  }
  return list("Main character", items, "Save in the game to keep the changes")
end

---------------------------------------------------------------------------------------------------- characters
local function character_page(index)
  local entry = characters.entry(index)
  local function move(slot) return mem.read16(entry + 2 + slot * 2) end
  local items = {
    {
      label = "In your team", value = function() return characters.recruited(entry) and "yes" or characters.met(entry) and "met" or "no" end,
      open = function() edit("character.recruit", nil, index) end,
    },
    {
      label = "Level", value = function() return tostring(level_of(mem.read32(entry))) end,
      change = function(amount) edit("character.experience", experience_of(clamp(level_of(mem.read32(entry)) + amount, 1, HIGHEST_LEVEL)), index) end,
    },
  }
  for slot = 1, 3 do
    items[#items + 1] = {
      label = "Move " .. slot, value = function() return move_name(move(slot)) end,
      open = function() choose_move("Move " .. slot, function(id) edit("character.move", id, index, slot) end) end,
    }
  end
  return list("No. " .. character_label(index), items, "A on the first line lets them join")
end

local function characters_page()
  local page = chooser("Characters", console.find_characters, character_label)
  local choose = page.item
  function page.item(i)
    local item = choose(i)
    local index = page.index(i)
    local entry = characters.entry(index)
    item.value = characters.recruited(entry) and "Lv. " .. level_of(mem.read32(entry)) or "-"
    item.open = function() push(character_page(index)) end
    return item
  end
  local look, found = page.look, nil
  function page.look(text)
    found = console.find_characters(text)
    look(text)
  end
  function page.index(i) return found[i] end
  page.look("")
  return page
end

---------------------------------------------------------------------------------------------------- teams
local function team_page(number)
  local team
  local function read() team = save_editor.views.teams()[number] end
  read()
  local function set(field, value, slot)
    edit(field, value, number, slot)
    read()
  end
  local items = { {
    label = "Name", value = function() return team.name end,
    open = function() pages.typing = { text = team.name, most = 7, done = function(text) if text ~= "" then set("team.name", text) end end } end,
  } }
  for slot = 1, 5 do
    items[#items + 1] = {
      label = "Member " .. slot, value = function() return name_of_id(team.members[slot]) end,
      open = function()
        local function joined(text)
          local found = {}
          for _, index in ipairs(console.find_characters(text)) do
            if characters.recruited(characters.entry(index)) then found[#found + 1] = index end
          end
          return found
        end
        local function choose(id)
          -- the game's teams have everybody once
          for other = 1, 5 do if other ~= slot and id ~= NOBODY and team.members[other] == id then message = "Already in this team." return end end
          set("team.member", id, slot)
        end
        push(chooser("Member " .. slot, joined, character_label, function(index)
          local _, _, id = console.character_name(index)
          choose(id)
        end, {
          { label = "(nobody)", open = function() pop() choose(NOBODY) end },
          { label = "(your character)", open = function() pop() choose(0) end },
        }))
      end,
    }
  end
  return list("Team " .. string.char(64 + number), items, "Keep the first places filled")
end

---------------------------------------------------------------------------------------------------- energies, dragon balls
local MOST_ENERGY = 999
local function energies_page()
  local items = {}
  for _, row in ipairs { { "Energy ", "energies", "energy.amount" }, { "Most of ", "energy_caps", "energy.cap" } } do
    for energy = 1, 5 do
      local function now() return mem.read32(save.events() + EVENT[row[2]] + (energy - 1) * 4) end
      items[#items + 1] = {
        label = row[1] .. energy, value = function() return tostring(now()) end,
        change = function(amount) edit(row[3], clamp(now() + amount, 0, MOST_ENERGY), energy) end,
      }
    end
  end
  return list("Energies", items, "Hold L or R: 10 at a time")
end

local function dragon_balls_page()
  local items = {}
  for ball = 1, 7 do
    local function there() return mem.read32(save.events() + EVENT.dragon_balls + (ball - 1) * 4) ~= 0 end
    local function switch() edit("dragon_ball", there() and 0 or 1, ball) end
    items[ball] = { label = ("Dragon Ball %d"):format(ball), value = function() return there() and "found" or "-" end, change = switch, open = switch }
  end
  return list("Dragon Balls", items)
end

local function save_page()
  hero.record()  -- waits when no save is loaded
  local function page(label, make) return { label = label .. " >", open = function() push(make()) end } end
  return list("Save Editor", {
    page("Main character", hero_page),
    page("Characters", characters_page),
    page("Teams", function()
      local items = {}
      for number, team in ipairs(save_editor.views.teams()) do
        items[number] = { label = "Team " .. string.char(64 + number), value = team.name, open = function() push(team_page(number)) end }
      end
      return list("Teams", items)
    end),
    page("Energies", energies_page),
    page("Dragon Balls", dragon_balls_page),
    { label = "Everybody joins", open = function()
      ask("Everybody joins?", "All characters of the game", function() edit("all.recruit") end)
    end },
    { label = "Everybody to Lv. 100", open = function()
      ask("Everybody to level 100?", "All who joined", function() edit("all.level100") end)
    end },
  }, "Changes stay when you save in the game")
end

---------------------------------------------------------------------------------------------------- for lua_host.c
function pages.open(which)
  stack, message, pages.typing = {}, nil, nil
  if which == "cheats" then
    local root = cheat_tree()
    root.top = true
    local page = cheat_folder(root, "Cheats")
    page.note = "They count at once"
    push(page)
  else
    push(save_page())
  end
end

local shown = 1  -- lines on the screen

-- false when the last page was closed
function pages.key(key, amount)
  local page = stack[#stack]
  message = nil
  if key == BACK then
    pop()
    return #stack > 0
  end
  if key == SEARCH then
    if page.look then pages.typing = { text = page.text, most = 20, done = page.look } end
    return true
  end
  if page.count == 0 then return true end
  if key == MOVE then
    local line = page.line + amount
    if amount == 1 or amount == -1 then page.line = (line - 1) % page.count + 1 else page.line = clamp(line, 1, page.count) end
    return true
  end
  local tapped = key == TAP
  if tapped then
    local line = page.first + amount - 1
    if line > page.count then return true end
    -- the first tap chooses a line, the second does what A does
    if line ~= page.line then page.line = line return true end
  end
  local item = page.item(page.line)
  if key == CHANGE then
    if item.change then item.change(amount) end
  elseif item.open then item.open()
  elseif item.change then item.change(1) end
  return true
end

function pages.typed(text)
  local typing = pages.typing
  pages.typing = nil
  if typing and text then typing.done(text) end
end

-- title, note, count, first line shown, line, whether it is a question, then label and value of each
function pages.show(lines)
  shown = lines
  local page = stack[#stack]
  page.line = clamp(page.line, 1, math.max(page.count, 1))
  if page.line < page.first then page.first = page.line end
  if page.line >= page.first + shown then page.first = page.line - shown + 1 end
  local texts, note = {}, message or page.note or ""
  for i = 1, lines do
    local label, value = "", ""
    if page.first + i - 1 <= page.count then
      local item = page.item(page.first + i - 1)
      label, value = item.label, item.value or ""
      if type(value) == "function" then value = value() end
      if page.first + i - 1 == page.line and item.note and not message then note = item.note end
    end
    texts[#texts + 1], texts[#texts + 2] = label, value
  end
  return page.title, note, page.count, page.first, page.line, page.asks or false, table.unpack(texts)
end
