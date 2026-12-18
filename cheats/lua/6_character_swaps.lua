-- Puts characters the game doesn't let you choose on a team, or on your StreetPass card

local TEAM_MEMBERS = {
  { "CAC", 0 }, { "Unused Vasabi", 0x5000 }, { "Great Ape", 0x100000 }, { "Great Ape Pinich", 0x100007 },
  { "Great Ape Broly", 0x100001 }, { "Ultra Pinich", 0x100006 }, { "Pilaf Machine", 0x100005 },
  { "Giant Demon King Piccolo", 0x100002 }, { "Janemba", 0x100003 }, { "Hirudegarn", 0x100004 },
  { "Mecha Goku", 0x4330 }, { "Super Mecha Goku", 0x4340 },
}
for _, team in ipairs { { "A", 1 }, { "H", 8 } } do
  for _, member in ipairs(TEAM_MEMBERS) do
    cheat {
      name = ("Character Swaps / Team %s / Slot 1 / %s"):format(team[1], member[1]),
      run = function() save.set_team(team[2], 1, member[2]) end,
    }
  end
end

local STREETPASS = {
  { "Ultra Pinich", 0x100006 }, { "Main Char", 0x0 }, { "Streetpass Slot", 0x1 }, { "Unused Vasabi", 0x5000 },
  { "Great Ape Pinich", 0x100007 }, { "Great Ape", 0x100000 }, { "Great Ape Broly", 0x100001 },
  { "Pilaf Machine", 0x100005 }, { "Giant Demon King Piccolo", 0x100002 }, { "Janemba", 0x100003 },
  { "Hirudegarn", 0x100004 }, { "Pinita", 0x3870 }, { "Rappa", 0x4040 }, { "Janembu", 0x4150 }, { "Perfect 16", 0x3880 },
  { "Android 1920", 0x4110 }, { "Android 1617", 0x4120 }, { "Cell 17", 0x4130 }, { "Coolieza", 0x3930 },
  { "Celluza", 0x3890 }, { "Gomas", 0x4570 }, { "Karoly Black", 0x4520 }, { "EX Trunks", 0x4510 }, { "EX Gogeta", 0x3950 },
  { "EX Gohanks", 0x4420 }, { "EX Gotenks", 0x3790 }, { "EX Pirillin", 0x4320 }, { "EX Yamhan", 0x4010 },
  { "Gorus", 0x4470 }, { "Great HerculeMan", 0x4460 }, { "Tanks", 0x4450 }, { "Future Gohanks", 0x4430 },
  { "Majin Hercule", 0x4140 }, { "Krigohan", 0x4000 }, { "Chiaoldo", 0x4020 }, { "Vegenks", 0x4030 }, { "Yamhan", 0x3850 },
  { "Pirillin", 0x3860 }, { "Damira", 0x3900 }, { "Android 1718", 0x3910 }, { "Yamta", 0x3920 }, { "Coohan", 0x3940 },
  { "Great Saiyaman 12", 0x3960 }, { "Kallohan", 0x3970 }, { "Picohan", 0x3980 }, { "Gorillin", 0x3990 },
  { "Dodobon", 0x4050 }, { "Ginyuman", 0x4060 }, { "Burce", 0x4070 }, { "Reguldo", 0x4080 }, { "Chiaohan", 0x4090 },
  { "Barlot", 0x4100 }, { "Karoly", 0x4160 }, { "Arale 18", 0x4170 }, { "Chiaoman", 0x4180 }, { "Bulpan", 0x4190 },
  { "Nouva Goku", 0x4200 }, { "Jacunks", 0x4210 }, { "Towane", 0x4220 }, { "Ginyuza", 0x4230 }, { "Towale", 0x4240 },
  { "Whirus", 0x4250 }, { "Great Jaco", 0x4260 }, { "Turtz", 0x4270 }, { "Pandel", 0x4280 }, { "Kibicollo Kai", 0x4290 },
  { "Kibeer Kai", 0x4300 }, { "Demon King Daccolo", 0x4310 }, { "Mecha Goku", 0x4330 }, { "Super Mecha Goku", 0x4340 },
  { "Natz", 0x4390 }, { "Recurter", 0x4400 }, { "Gulce", 0x4410 },
}
for _, character in ipairs(STREETPASS) do
  cheat { name = "Character Swaps / StreetPass Character / " .. character[1], run = function() save.set_streetpass(character[2]) end }
end
