-- Colours of the main character (CAC): red, green and blue from 0 to 255. Add a line to COLOURS for another one

local COLOURS = {
  { "Broly Green", 0xF2, 0xFF, 0xA1 },
  { "SSGSS Blue", 0x40, 0xA0, 0xD8 },
}

for _, where in ipairs {
  { "Primary hair", looks.HERO, "primary_hair" },
  { "Secondary hair", looks.HERO, "secondary_hair" },
  { "Tail", looks.HERO, "tail" },
  { "Default primary hair", looks.DEFAULT, "primary_hair" },
  { "Default secondary hair", looks.DEFAULT, "secondary_hair" },
  { "Fused primary hair", looks.FUSED, "primary_hair" },
} do
  for _, colour in ipairs(COLOURS) do
    cheat {
      name = ("CAC's Colours / %s / %s"):format(where[1], colour[1]),
      run = function() looks.set_colour(where[2], where[3], colour[2], colour[3], colour[4]) end,
    }
  end
end
