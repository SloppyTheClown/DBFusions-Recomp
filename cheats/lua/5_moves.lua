-- Special moves for the main character (CAC) and everybody else. Add a line to MOVES for another one

local MOVES = {
  { "Super Saiyan", 0xD98 }, { "Super Saiyan 2", 0xD99 }, { "Super Saiyan 3", 0xD9A }, { "Super Saiyan 4", 0xD9B },
  { "Super Saiyan God", 0xD9C }, { "Super Saiyan Blue", 0xD9D }, { "Special Power Up", 0xD43 },
  { "Fusion", 0x0 }, { "Ultra Fusion", 0x2 }, { "Knockback (Zenkai)", 0xD }, { "Knockback (Boss)", 0xE },
  { "Gigantic Flame", 0xDDD }, { "Light Sword", 0xE2A }, { "Black Kamehameha", 0xE09 },
  { "Final Kamehameha", 0xE49 }, { "Divine Wrath", 0xE3A },
}

for slot = 1, 3 do
  for _, move in ipairs(MOVES) do
    cheat { name = ("CAC's Moves / Slot %d / %s"):format(slot, move[1]), run = function() hero.set_move(slot, move[2]) end }
  end
end

for _, move in ipairs(MOVES) do
  cheat {
    name = "Other Characters' Moves / Slot 3 / " .. move[1],
    notes = "Every character but the main one gets it, and the highest level. Make a copy of your save first.",
    every = 10,
    run = function()
      for _, entry in characters.all() do
        characters.set_experience(entry, LEVEL.HIGHEST)
        characters.set_move(entry, 3, move[2])
      end
    end,
  }
end
