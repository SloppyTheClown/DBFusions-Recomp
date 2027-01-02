-- After an EX fusion of the main character, or after undoing one, two things have to be put right by hand each time: the
-- moves of those who took part, one after the other, and the clothes. This offers to do both (user 2026-12-28)
-- with the game's own page for a question, so nothing here needs the port. fusion.step runs once a picture. It has no
-- cheats and does nothing without the player's Yes.

local M = {}
_G.fusion = M

-- the Japanese game without its update: the character data is 4 shorter, and there is room for 60 moves instead of 40
local OLDEST = game.version == "jp-1.0.0"

local GLOBAL = {
  ship_scene = 0x6FDCAC,  -- what runs in the ship; 0 or no menu elsewhere
  messages   = 0x6FE9B8,
  looks      = 0x6FC140,  -- colours and parts of every character's model
}
local SCENE_MENU = 0x12C
local MENU = { vtable = 0x6D8834, depth = 0x508, page = 0x448, hash = 0x44C, entry_size = 0x18, MOST_PAGES = 8 }

-- "Choose a Special Move to learn.", update function 0x3BA05C. A page that shows nothing (class 0x6DA448) always comes before it
local MOVES_PAGE, BEFORE_MOVES = 0xAFB7F36D, 0x7F9FAFC8
local PAGE = {
  heap      = 0x20,    -- what a character is made with, for one who isn't in the team
  arguments = 0x24,
  next_arguments = 0x28,
  state     = 0x2C,    -- a byte: 2 = shown, 3 to 5 it ends, 7 to 9 another page comes on top; that one is made after 5 or 9
  next      = 0x30,    -- the hash of the page that follows
  leaving   = 0x38,    -- a byte, what happens at the end: 2 = the next page takes the place of this one, 3 = back to the one below
  result    = 0x39,    -- a byte, what the one below is told; the page of the moves says 2 when none is left (0x3BA05C)
}
local REPLACED, BACK, NONE_LEFT = 2, 3, 2
local function ends(state) return state >= 3 and state <= 5 end
local function gets_covered(state) return state >= 7 and state <= 9 end
local ARGUMENTS = {
  count = 0x20, moves = 0x24,     -- hashes of the moves, room for 40
  first = OLDEST and 0x158 or 0x108, second = OLDEST and 0x15C or 0x10C,  -- who took part and may learn them, NOBODY for none
}
local NOBODY = 0xFFFFFFFF
-- After an undone fusion the game names the main character by the id of a stand-in that only the menus show. Moves taught to that one
-- are in the save, but the main character has them only after the next start. The game's own page teaches number 0 (0x3CB9D4).
-- What can be learnt is the other way round: number 0 is still the fusion until the machine is left, and was given a move only the partner
-- learns (Illusion Beam Cannon; user 2026-12-29). The stand-in is the main character alone
local HERO, HERO_ALONE = 0, 0x30000

local FUNCTION = {
  new           = 0x12ADF0,  -- (size, heap)
  delete        = 0x30089C,
  new_question  = 0x373194,  -- (question): fills in an empty one
  read_looks    = 0x41F1DC,  -- (looks): those of the main character, all of them from the save
  show_hero     = 0x3F2ACC,  -- (page): makes the model in the field and the two pictures in the menu again
  characters    = 0x422EF0,  -- () -> the character data
  move_of_hash  = 0x590348,  -- (characters, hash) -> the move's row
  get_character = 0x3A0BDC,  -- (two words, id, heap): the first gets the character, made for this if nobody has it
  put_character = 0x3A0C70,  -- (two words): the end of that
  can_learn     = 0x58A3E8,  -- (character, what the move's row has at +8) -> 1
  own_moves     = 0x588CC4,  -- (character, 1) -> how many moves it has that can be changed
  own_move      = 0x588A28,  -- (character, number, 1) -> the hash of one
  learn         = 0x40C8B4,  -- (character, hash, 0) -> 1, or 0 when it knows it
  save          = 0x4236F0,  -- (characters, character): into the save
  store         = 0x41D8E4,  -- (stored moves, hash)
  name          = 0x588C34,  -- (character) -> its name
  message       = 0x158EE0,  -- (messages, id) -> a text
}
local MOVE = { hash = 4, learnt_as = 8, name = 0xC, grade = 0x10 }  -- grade: 1 to 5 for C, B, A, S, G; 0 = none
-- the game's pictures of the grades, as a text shows them (message/icon.jarc, the same numbers as in move_storage.c)
local GRADES = { "<7=9>", "<7=8>", "<7=7>", "<7=11>", "<7=10>" }
local STORED_MOVES = OLDEST and 0xC30 or 0xC34  -- in the character data
local MOVES_FIELD, STORAGE_AT = { "character", 0x792C770E }, 0x40
local MOVE_SLOTS, LONGEST_NAME = 3, 40
-- the last two of the 40 places for moves are the two words of get_character: three characters have 9 moves at most
local MOST_MOVES = 38
local SCRATCH = ARGUMENTS.moves + MOST_MOVES * 4

---------------------------------------------------------------------------------------------------- the open menu
-- hash and address of the page on top, and the menu's address; nil without a menu
local function top_page()
  local scene = mem.read32(GLOBAL.ship_scene)
  if scene == 0 or not mem.mapped(scene, SCENE_MENU + 4) then return nil end
  local menu = mem.read32(scene + SCENE_MENU)
  if menu == 0 or menu & 3 ~= 0 or not mem.mapped(menu, MENU.depth + 4) or mem.read32(menu) ~= MENU.vtable then return nil end
  local depth = mem.read32(menu + MENU.depth)
  if depth == 0 or depth > MENU.MOST_PAGES then return nil end
  local entry = menu + (depth - 1) * MENU.entry_size
  local page = mem.read32(entry + MENU.page)
  if page == 0 or not mem.mapped(page, PAGE.state + 4) then return nil end
  return mem.read32(entry + MENU.hash), page, menu
end

---------------------------------------------------------------------------------------------------- the moves
-- calls work(character) for the character with this id
local function with_character(arguments, heap, id, work)
  local place = arguments + SCRATCH
  mem.write32(place, 0)
  mem.write32(place + 4, 0)
  game.call(FUNCTION.get_character, place, id, heap)
  local character = mem.read32(place)
  local ok, result = pcall(function() return character ~= 0 and work(character) or nil end)
  game.call(FUNCTION.put_character, place)
  mem.write32(place, 0)
  mem.write32(place + 4, 0)
  if not ok then error(result, 0) end
  return result
end

local function storage_room()
  local field, size = save.data(table.unpack(MOVES_FIELD))
  return (size - STORAGE_AT - 4) // 2 - mem.read32(field + STORAGE_AT)
end

-- Who gets which move. A move only one of them can learn goes there first, then the others to whoever has more room;
-- what nobody can take goes to the storage. Two of the same: the second one to the other character, or stored
local function plan(arguments, heap)
  local count = mem.read32(arguments + ARGUMENTS.count)
  if count == 0 or count > MOST_MOVES then return nil end
  local all, messages = game.call(FUNCTION.characters), mem.read32(GLOBAL.messages)
  local moves, people = {}, {}
  for number = 1, count do
    local hash = mem.read32(arguments + ARGUMENTS.moves + (number - 1) * 4)
    local row = game.call(FUNCTION.move_of_hash, all, hash)
    if row == 0 then return nil end
    local grade = GRADES[mem.read32(row + MOVE.grade)]
    moves[number] = {
      grade = grade and grade .. " " or "", hash = hash, learnt_as = mem.read32(row + MOVE.learnt_as), takers = {},
      name = save_editor.read_name(game.call(FUNCTION.message, messages, mem.read32(row + MOVE.name)), LONGEST_NAME),
    }
  end
  for _, field in ipairs { ARGUMENTS.first, ARGUMENTS.second } do
    local id = mem.read32(arguments + field)
    if id ~= NOBODY then
      local learns = {}
      with_character(arguments, heap, id, function(character)
        for _, move in ipairs(moves) do learns[move.hash] = game.call_changed(FUNCTION.can_learn, character, move.learnt_as) & 0xFF ~= 0 end
      end)
      if id == HERO_ALONE then id = HERO end
      with_character(arguments, heap, id, function(character)
        local person = { id = id, name = save_editor.read_name(game.call(FUNCTION.name, character), LONGEST_NAME), known = {} }
        local own = game.call(FUNCTION.own_moves, character, 1)
        for number = 0, own - 1 do person.known[game.call(FUNCTION.own_move, character, number, 1)] = true end
        person.room = MOVE_SLOTS - own
        for _, move in ipairs(moves) do
          if not person.known[move.hash] and learns[move.hash] then
            move.takers[#move.takers + 1] = person
          end
        end
        people[#people + 1] = person
      end)
    end
  end
  -- the machine that gives new moves has this page too, without anybody: there the player only picks who learns it
  if #people == 0 then return nil end
  for wanted = 1, #people do
    for _, move in ipairs(moves) do
      if #move.takers == wanted then
        local best
        for _, person in ipairs(move.takers) do
          if person.room > 0 and not person.known[move.hash] and (not best or person.room > best.room) then best = person end
        end
        if best then
          move.to, best.room, best.known[move.hash] = best, best.room - 1, true
        end
      end
    end
  end
  return { arguments = arguments, heap = heap, all = all, moves = moves, people = people }
end

---------------------------------------------------------------------------------------------------- the question
-- the game's page with a text and up to three buttons, class 0x6DB4A0, and what it is opened with
local QUESTION_PAGE = 0x3FF5896C
-- the open question: { question, before(menu), after(page, yes) }: before is called once a picture, after once with the answer
local asked
local QUESTION = {
  size = 0x4480, kind = 0x0, YES_NO = 0x11, text = 0x30, LONGEST = 0x1FF,
  answer = 0x43E0, YES = 0,  -- a byte, 1 = No
  cancel = 0x43E4,           -- what B answers
}
-- the text's and the buttons' layout, and their parts. In a part: x, y (down) and scale
local LAYOUTS = { first = 0x1008, count = 16, pane = 0x8, hash = 0x10C, flags = 0x118, IN_USE = 2 }
local TEXT_LAYOUT, BUTTONS_LAYOUT = 0x9E68602E, 0x77F46530
local PANE = { child = 0x8, brother = 0xC, link = 0x4, name = 0x18, NAME = 28, x = 0x68, y = 0x6C, scale_x = 0x78, scale_y = 0x7C }
-- one_screen.c draws a card with a yellow border in place of a box made higher like this (draws_list_card, it has the same numbers).
-- The box: 338 wide around its middle, a red disc in its first 80; its dark part is from 30 above the middle to 44 below it. The list of the moves has the whole left side of the screen, from edge to edge,
-- the disc is outside; the buttons are beside it (user 2026-12-29). `right` is where it ends, in the screen's columns. One Screen has 400 of
-- them, there the letters are `letters` times as wide
local BOX = {
  width = 338, disc = 80, above = 30, below = 44, top = 4, bottom = 236,
  ONE_SCREEN = { right = 232, letters = 1.15 }, TWO_SCREENS = { right = 200, letters = 1, buttons = { scale = 0.58, x = 101, y = 72 } },
}
-- the text: between `left` and `right`. Its pane is `width` wide around its middle and centres the lines. A line is 27 high, a letter about 9 wide
local TEXT = { left = 14, right = 192, width = 271, line = 27, letter = 9.2, edges = 24, middle = 117 }
-- the letters of a list: as large as the lines fit, by these steps. Smaller than READABLE only when nothing more can be left out
local LIST_SCALES, READABLE = { 0.75, 0.7, 0.65, 0.6, 0.55, 0.5, 0.45, 0.4, 0.35 }, 0.5
-- the game's text tag for a colour: red, green, blue, opacity
local HEADING = "<0=0xFFD83Cff>%s</0>"

local function fill_question(question, text)
  game.call(FUNCTION.new_question, question)
  mem.write8(question + QUESTION.kind, QUESTION.YES_NO)
  local count = 0
  for _, code in utf8.codes(text) do
    if count == QUESTION.LONGEST then break end
    mem.write16(question + QUESTION.text + count * 2, code)
    count = count + 1
  end
  mem.write16(question + QUESTION.text + count * 2, 0)
  mem.write32(question + QUESTION.cancel, 1)
end

-- lets the question come instead of the page that would follow this one
local function ask_next(page, text)
  local question = game.call(FUNCTION.new, QUESTION.size, mem.read32(page + PAGE.heap))
  if question == 0 then return nil end
  fill_question(question, text)
  mem.write32(page + PAGE.next, QUESTION_PAGE)
  mem.write32(page + PAGE.next_arguments, question)
  asked = { question = question }
  return asked
end

local function follow_with(page, hash, arguments)
  mem.write32(page + PAGE.next, hash)
  mem.write32(page + PAGE.next_arguments, arguments)
  mem.write8(page + PAGE.leaving, REPLACED)
end

local function write_float(address, value) mem.write32(address, (string.unpack("<I4", string.pack("<f", value)))) end

local function pane_name(pane)
  local letters = {}
  for number = 0, PANE.NAME - 1 do
    local letter = mem.read8(pane + PANE.name + number)
    if letter == 0 then break end
    letters[#letters + 1] = string.char(letter)
  end
  return table.concat(letters)
end

local function find_pane(pane, wanted, depth)
  if pane_name(pane) == wanted then return pane end
  if depth == 8 then return nil end
  local link = mem.read32(pane + PANE.child)
  for _ = 1, 32 do
    if link == 0 or not mem.mapped(link - PANE.link, PANE.scale_y + 4) then return nil end
    local found = find_pane(link - PANE.link, wanted, depth + 1)
    if found then return found end
    link = mem.read32(link - PANE.link + PANE.brother)
  end
end

-- without a name: the layout's outermost pane
local function layout_pane(menu, hash, wanted)
  for number = 0, LAYOUTS.count - 1 do
    local layout = mem.read32(menu + LAYOUTS.first + number * 4)
    if layout ~= 0 and mem.read32(layout + LAYOUTS.hash) == hash and mem.read8(layout + LAYOUTS.flags) & LAYOUTS.IN_USE ~= 0 then
      local root = mem.read32(layout + LAYOUTS.pane)
      return root ~= 0 and (wanted and find_pane(root, wanted, 0) or not wanted and root) or nil
    end
  end
end

local function read_float(address) return (string.unpack("<f", string.pack("<I4", mem.read32(address)))) end

-- makes the game's box, which has room for two lines, the left side of the screen
local function fit_box(menu, list)
  local root, box = layout_pane(menu, TEXT_LAYOUT), layout_pane(menu, TEXT_LAYOUT, "HorizontalBar_0")
  if not root or not box then return end
  local inside, text = find_pane(box, "Null_message", 0), find_pane(box, "Text_0", 0)
  if not inside or not text then return end
  local small, root_x, root_y = read_float(root + PANE.scale_x), read_float(root + PANE.x), read_float(root + PANE.y)
  local side = small < 0.99 and BOX.ONE_SCREEN or BOX.TWO_SCREENS  -- One Screen has made the layout smaller
  -- all in the screen's columns and lines first, then in the layout's
  local wide, high = side.right / (BOX.width - BOX.disc), (BOX.bottom - BOX.top) / (BOX.above + BOX.below)
  local x, y = side.right - BOX.width / 2 * wide, BOX.top + BOX.above * high
  write_float(box + PANE.scale_x, wide / small)
  write_float(box + PANE.scale_y, high / small)
  write_float(box + PANE.x, (x - root_x) / small)
  write_float(box + PANE.y, (y - root_y) / small)
  write_float(inside + PANE.scale_x, small / wide)
  write_float(inside + PANE.scale_y, small / high)
  -- the game squeezes the letters of all lines when the longest is wider than the pane: this much wider they have their shape again
  local across = list.scale * side.letters * math.max(1, list.longest * TEXT.letter / TEXT.width)
  write_float(text + PANE.scale_x, across / small)
  write_float(text + PANE.scale_y, list.scale / small)
  write_float(text + PANE.x, (TEXT.left + TEXT.width / 2 * across - x) / small)
  write_float(text + PANE.y, (TEXT.middle - y) / small)
  local buttons = side.buttons and layout_pane(menu, BUTTONS_LAYOUT, "List_0")
  if buttons then
    write_float(buttons + PANE.scale_x, side.buttons.scale)
    write_float(buttons + PANE.scale_y, side.buttons.scale)
    write_float(buttons + PANE.x, side.buttons.x)
    write_float(buttons + PANE.y, side.buttons.y)
  end
end

-- how many letters a line shows: a picture is as wide as two
local function letters_of(line)
  local shown = line:gsub("<7=%d+>", "##")
  return utf8.len(shown) or #shown
end

-- What there was before, then everybody with the moves they get, then what is stored, each part under its heading. Two of the same: once, with x2. Each has
-- its grade in front, as everywhere in the game: moves of one name and another grade are not the same (user 2026-12-30).
-- Lines have at most so many letters. `how` says what is left out of a list that is too long
local function describe_in(planned, most, how)
  local lines, longest = {}, 0
  local function add_line(line, is_heading)
    lines[#lines + 1] = is_heading and not how.plain and HEADING:format(line) or line
    longest = math.max(longest, letters_of(line))
  end
  local function add(title, belongs, in_rows, may_be_empty)
    local names, count = {}, {}
    for _, move in ipairs(planned.moves) do
      if belongs(move) then
        local name = move.grade .. move.name
        if not count[name] then names[#names + 1] = name end
        count[name] = (count[name] or 0) + 1
      end
    end
    if #names == 0 and not may_be_empty then return end
    if #lines > 0 then add_line("") end
    add_line(title, true)
    local line = #names == 0 and "-" or ""
    for number, name in ipairs(names) do
      local text = name .. (count[name] > 1 and " x" .. count[name] or "") .. (in_rows and number < #names and "," or "")
      if line ~= "" and (not in_rows or letters_of(line) + 3 + letters_of(text) > most) then
        add_line("  " .. line)
        line = ""
      end
      line = line .. (line == "" and "" or " ") .. text
    end
    add_line("  " .. line)
  end
  -- two people: a fusion was undone, the moves are what it had. One: two were fused, the moves are what they had
  if not how.short then add(#planned.people == 2 and "Moves of the fusion" or "Moves before the fusion", function() return true end, true) end
  for _, person in ipairs(planned.people) do add(person.name, function(move) return move.to == person end, how.in_rows, true) end
  add("Special Move Storage", function(move) return not move.to end, how.in_rows)
  add_line("")
  add_line("Place them like this?", true)
  return { text = table.concat(lines, "\n"), high = #lines, longest = longest }
end

-- The list with its text, how large its letters are and how many the longest line has. A move a line; a long list has them in rows, then
-- without what is there twice, then without colours, whose tags count as text
local WAYS = { {}, { in_rows = true }, { in_rows = true, short = true }, { in_rows = true, short = true, plain = true } }
local function describe(planned)
  local width, height = TEXT.right - TEXT.left, BOX.bottom - BOX.top - TEXT.edges
  for number, how in ipairs(WAYS) do
    for _, scale in ipairs(LIST_SCALES) do
      local list = describe_in(planned, width / TEXT.letter / scale, how)
      list.scale = scale
      local fits = list.high * TEXT.line * scale <= height and list.longest * TEXT.letter * scale <= width
      if number == #WAYS then
        if fits or scale == LIST_SCALES[#LIST_SCALES] then return list end
      elseif fits and scale >= READABLE and utf8.len(list.text) <= QUESTION.LONGEST then
        return list
      end
    end
  end
end

-- returns how many moves are left for the player
local function carry_out(planned)
  for _, person in ipairs(planned.people) do
    with_character(planned.arguments, planned.heap, person.id, function(character)
      local learnt = false
      for _, move in ipairs(planned.moves) do
        if move.to == person then
          -- one that can't have it after all: stored below
          if game.call(FUNCTION.learn, character, move.hash, 0) & 0xFF ~= 0 then learnt = true else move.to = nil end
        end
      end
      if learnt then game.call(FUNCTION.save, planned.all, character) end
    end)
  end
  local room, left = storage_room(), 0
  for _, move in ipairs(planned.moves) do
    if not move.to then
      if room > 0 then
        room = room - 1
        game.call(FUNCTION.store, mem.read32(planned.all + STORED_MOVES), move.hash)
      else
        -- no room at all: these stay for the player
        mem.write32(planned.arguments + ARGUMENTS.moves + left * 4, move.hash)
        left = left + 1
      end
    end
  end
  mem.write32(planned.arguments + ARGUMENTS.count, left)
  return left
end

-- The question comes instead of the page of the moves, so that one is only there after a No (user 2026-12-28)
local function offer_moves(page)
  if mem.read32(page + PAGE.next) ~= MOVES_PAGE then return end
  local arguments = mem.read32(page + PAGE.next_arguments)
  local planned = arguments ~= 0 and plan(arguments, mem.read32(page + PAGE.heap))
  if not planned then return end
  local list = describe(planned)
  local question = ask_next(page, list.text)
  if not question then return end
  question.before = function(menu) fit_box(menu, list) end
  question.after = function(at, yes)
    if yes and carry_out(planned) == 0 then
      mem.write8(at + PAGE.leaving, BACK)
      mem.write8(at + PAGE.result, NONE_LEFT)
    else
      follow_with(at, MOVES_PAGE, arguments)
    end
  end
end

---------------------------------------------------------------------------------------------------- the clothes
-- in a look: top, bottom, boots, accessory and their colours (Gloves, Top, Top 2, Bottom, Bottom 2, Boots, Boots 2 of
-- the character editor's list). Skin, hair and face stay those of the fusion
local CLOTHES_AT = { 0x0, 0x4, 0x8, 0x10, 0x1C, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C }
local RECORD = { partner = 0x8, flags = 0x20, FUSED = 2 }
-- the clothes the main character had when the machine was opened, or since the last answer
local before

local function clothes_now()
  local record = hero.record()
  local look, words = save_editor.look_in_use(record), {}
  for number, at in ipairs(CLOTHES_AT) do words[number] = mem.read32(look + at) end
  return words, mem.read32(record + RECORD.partner), mem.read8(record + RECORD.flags) & RECORD.FUSED
end

local function same(one, other)
  for number in ipairs(CLOTHES_AT) do if one[number] ~= other[number] then return false end end
  return true
end

-- The save has three looks: the original, the fusion's and the one in use. Fused, the original stays, it comes back with the end of
-- the fusion. Otherwise all three are the same in the game (0x425598), and the menus show the original where the field shows the last
-- one: with only one of them written the machine's picture had other clothes (user 2026-12-28)
local function put_on(page, clothes)
  local record = hero.record()
  local looks = { hero.SECOND, hero.PRESENT }
  if mem.read8(record + RECORD.flags) & RECORD.FUSED == 0 then looks[3] = hero.ORIGINAL end
  for _, look in ipairs(looks) do
    for number, at in ipairs(CLOTHES_AT) do mem.write32(record + look + at, clothes[number]) end
  end
  before.clothes = clothes
  game.call(FUNCTION.read_looks, mem.read32(GLOBAL.looks))
  game.call(FUNCTION.show_hero, page)
end

-- The page that shows the result goes on by itself, to the page that saves or to the one of the moves. The question
-- comes between the two: it opens instead of that page, which takes the question's place when it closes.
local function offer_clothes(page, state)
  local clothes, partner, fused = clothes_now()
  if before.fused == fused and (fused == 0 or before.partner == partner) then return end
  if same(clothes, before.clothes) then
    before.partner, before.fused = partner, fused
    return
  end
  local follows = gets_covered(state) or ends(state) and mem.read8(page + PAGE.leaving) == REPLACED
  if not follows then return end
  local hash, arguments, old = mem.read32(page + PAGE.next), mem.read32(page + PAGE.next_arguments), before.clothes
  local question = ask_next(page, "Keep the clothes that\n" .. save_editor.hero_name() .. " wore before?")
  if not question then return end
  question.after = function(at, yes)
    follow_with(at, hash, arguments)
    if yes then put_on(at, old) end
  end
  before.clothes, before.partner, before.fused = clothes, partner, fused
end

-- while a question is on top, until the page that was meant to come follows
local function wait_for_answer(hash, page, menu, state)
  if hash == QUESTION_PAGE and mem.read32(page + PAGE.arguments) == asked.question then
    asked.shown = true
    if asked.before and not asked.answered then asked.before(menu) end
    if not asked.answered and ends(state) then
      asked.answered = true
      asked.after(page, mem.read8(asked.question + QUESTION.answer) == QUESTION.YES)
    end
  elseif asked.shown then
    game.call(FUNCTION.delete, asked.question)
    asked = nil
  end
end

---------------------------------------------------------------------------------------------------- called by the port
-- what comes after the result of a fusion and of an undone one
local AFTER_PAGES = { [0x9DBB7B26] = true, [0x18CBF136] = true }

function M.step()
  local hash, page, menu = top_page()
  if not hash then
    before, asked = nil, nil
    return false
  end
  if not before or before.menu ~= menu then
    local clothes, partner, fused = clothes_now()
    before, asked = { menu = menu, clothes = clothes, partner = partner, fused = fused }, nil
  end
  local state = mem.read8(page + PAGE.state)
  if asked then wait_for_answer(hash, page, menu, state) end
  if asked then return false end
  if AFTER_PAGES[hash] then
    offer_clothes(page, state)
  elseif hash == BEFORE_MOVES and ends(state) then
    offer_moves(page)
  end
  return false
end
