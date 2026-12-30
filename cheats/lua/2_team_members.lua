-- Every character the save knows. characters.all() goes as far as the game's character limit, raised or not

local FOLDER = "Team member stuff / "

cheat {
  name = FOLDER .. "All Recruited Characters Max LVL",
  notes = "Requires saving and quitting to activate",
  every = 10,
  run = function()
    for _, entry in characters.all() do
      if characters.recruited(entry) then characters.set_experience(entry, LEVEL.HIGHEST) end
    end
  end,
}

local BATTLE_FUSIONS = { 0x350, 0x360, 0x370, 0x400, 0x420, 0x3850, 0x3860, 0x4390, 0x4400, 0x4410 }
cheat {
  name = FOLDER .. "All Battle Fusions visible",
  notes = "As if they have been performed in battle previously. Removes the annoying blanks in the Character List. Not saved",
  every = 10,
  run = function()
    for _, id in ipairs(BATTLE_FUSIONS) do
      local index = characters.index(id)
      if index and not characters.met(characters.entry(index)) then characters.meet(id) end
    end
  end,
}

local rest = 0  -- frames until it looks again
cheat {
  name = FOLDER .. "Have All Characters and EX Fusions",
  notes = "Includes EX Fusions and QR characters. They are there while you play and aren't saved, unless you get them in the game as well.",
  run = function()
    if rest > 0 then
      rest = rest - 1
      return
    end
    local PER_FRAME = 20  -- the game's function goes through the whole list for each one, all at once would make it stutter
    local joined = 0
    for index in characters.all() do
      if characters.recruit(index) then joined = joined + 1 end
      if joined == PER_FRAME then return end
    end
    rest = 60  -- they're all there, looks again in a second or two in case another save gets loaded
  end,
}

for _, level in ipairs { { "1", LEVEL.LOWEST }, { "100", LEVEL.HIGHEST } } do
  cheat {
    name = FOLDER .. "All Secondary Characters LVL " .. level[1],
    notes = "Also changes characters you don't have. Make a copy of your save first.",
    every = 10,
    run = function()
      for _, entry in characters.all() do characters.set_experience(entry, level[2]) end
    end,
  }
end
