-- What the game's QR codes give

local FOLDER = "QR Scan Simulation Codes / "

local function gohanks_event()
  local flags = save.events() + EVENT.gohanks
  mem.write8(flags, mem.read8(flags) | 4)
end

-- their ids, and the moves they come with
local CHARACTERS = {
  { id = 0x4450, moves = { 0x00C0, 0x0251 } },          -- Tanks
  { id = 0x4460, moves = { 0x028E, 0x0BA8, 0x01D1 } },  -- Great Satanman
  { id = 0x4470, moves = { 0x093C, 0x0A13 } },          -- Gorus
}

local function qr_characters()
  for _, character in ipairs(CHARACTERS) do
    local index = characters.index(character.id)
    if index and characters.recruit(index) then
      local entry = characters.entry(index)
      characters.set_experience(entry, LEVEL.THIRTY)
      for slot, move in ipairs(character.moves) do characters.set_move(entry, slot, move) end
    end
  end
end

local function clothing() save.own_clothing(0x37, 0x52, 0x53, 0x5B) end  -- Hit, Beerus, Whis and Cabba outfits

cheat { name = FOLDER .. "Simulate Gohanks event QR", notes = "Activates the Gohanks event in Baba's Palace", run = gohanks_event }

cheat {
  name = FOLDER .. "Simulate character QRs",
  notes = "Adds Tanks, Great Satanman, and Gorus at level 30 with their default moves. Requires save and reload to update level/moves",
  run = qr_characters,
}

cheat { name = FOLDER .. "Simulate clothing QRs", notes = "Adds Hit, Beerus, Whis, and Cabba outfits", run = clothing }

cheat {
  name = FOLDER .. "Simulate all QR scans",
  notes = "The three others together. Level and moves of the characters require a save and reload",
  run = function()
    gohanks_event()
    qr_characters()
    clothing()
  end,
}
