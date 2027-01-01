-- test only: team 1 = five weak recruited characters (rank C), so the team cost stays below the multiplayer limit
local done = {}
cheat { name = "Test / weak team", notes = "", run = function()
  if done[1] then return end
  local base, n = save.data("character", 0xAA0BF71B), 0
  local data = mem.read32(0x6FC1D0)
  if data == 0 then return end
  local rows, count, found = mem.read32(data + 0x78), mem.read32(data + 0x7C), {}
  local limit = characters_wanted or 5
  for row = 1, count - 1 do
    local r = rows + row * 0x54
    local id = mem.read32(r)
    if #found < limit and mem.read8(r + 5) == 0 and mem.read16(r + 0x4C) ~= 0xFFFF and characters.recruited(characters.entry(row)) then found[#found + 1] = { id, mem.read16(r + 0x4C) } end
  end
  if #found < limit then return end
  local s = ""
  for t = 0, 7 do
    s = s .. " T" .. t .. "=" .. mem.read8(base + 0xA4 + t)
    for k = 0, 4 do mem.write32(base + 0xAC + (t * 5 + k) * 4, found[k + 1] and found[k + 1][1] or 0xFFFFFFFF) end
    mem.write8(base + 0xA4 + t, #found)
  end
  for _, f in ipairs(found) do s = s .. " No." .. f[2] end
  for _, f in ipairs(found) do characters.set_experience(characters.entry(characters.index(f[1])), 1) end
  print("cheap team, exp 1" .. s)
  done[1] = true
end }
