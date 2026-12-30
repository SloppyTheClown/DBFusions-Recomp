-- Energies, dragon balls, clothing, moves, training, and what fills up in a battle
-- What the codes did is from ThisisCanada98, iSharingan, jmapjp and kimto

local FOLDER = "Miscellaneous Codes / "
local MOVE_FOR_EMPTY_SLOTS = 0x0967  -- Crusher Ball, change it to the id of the move you want

local ENERGIES, DRAGON_BALLS = 5, 7

cheat {
  name = FOLDER .. "Keep what cheats unlock",
  notes = "Characters, clothing, training and Dragon Balls from cheats are normally left out when you save. With this on they are saved for good.",
  run = function() unlocks.keep() end,
}

cheat {
  name = FOLDER .. "999 Energies",
  run = function()
    local totals = save.events() + EVENT.energy_totals
    for energy = 1, ENERGIES do
      save.set_energy(energy, 999)
      mem.write32(totals + (energy - 1) * 4, 999)
    end
  end,
}

cheat {
  name = FOLDER .. "Current energies = current cap",
  notes = "Less game-breaking this way, but still no grinding",
  run = function()
    local caps = save.events() + EVENT.energy_caps
    for energy = 1, ENERGIES do save.set_energy(energy, mem.read32(caps + (energy - 1) * 4)) end
  end,
}

cheat {
  name = FOLDER .. "All DragonBalls",
  notes = "Not saved",
  run = function()
    for ball = 1, DRAGON_BALLS do unlocks.dragon_ball(ball) end
  end,
}

local all_clothes = {}
for item = 0, CLOTHES - 1 do all_clothes[#all_clothes + 1] = item end
cheat {
  name = FOLDER .. "Own all clothing",
  notes = "Not saved",
  every = 10,
  run = function() save.own_clothing(table.unpack(all_clothes)) end,
}

cheat {
  name = FOLDER .. "Fill empty SM Storage slots with specific move",
  notes = "Puts the move at the top of this script in every empty slot (0x0967 is Crusher Ball). Edit the script for another one.",
  run = function() save.fill_moves(MOVE_FOR_EMPTY_SLOTS) end,
}

cheat {
  name = FOLDER .. "All Training Complete",
  notes = "Not saved",
  run = function() unlocks.trainings() end,
}

cheat {
  name = FOLDER .. "Huge zenkai bonus each hit",
  notes = "Not tested in a battle with this port yet.",
  run = function()
    for fighter in battle.fighters(true) do battle.set_zenkai(fighter, 99999) end
  end,
}

cheat {
  name = FOLDER .. "Max ki orbs (player)",
  notes = "Not tested in a battle with this port yet.",
  run = function()
    for fighter in battle.fighters(true) do battle.fill_ki(fighter) end
  end,
}

cheat {
  name = FOLDER .. "Max player ultra gauge",
  notes = "Not tested in a battle with this port yet.",
  run = function() battle.set_ultra_gauge(true) end,
}

cheat {
  name = FOLDER .. "No enemy ultra gauge",
  notes = "Not tested in a battle with this port yet.",
  run = function() battle.set_ultra_gauge(false, 0) end,
}
