-- What scripts of mods get in place of Lua's own library: the same answer on every computer,
-- nothing outside the game, and no memory between two calls.
-- Called once with the extender's functions. Returns what the extender itself needs.
local raw = ...

local assert, error, ipairs, next, pcall, rawequal, rawget, rawset, select, setmetatable, tonumber, tostring, type =
    assert, error, ipairs, next, pcall, rawequal, rawget, rawset, select, setmetatable, tonumber, tostring, type
local debug, string, table, math, utf8 = debug, string, table, math, utf8
local open_getmetatable, getmetatable = getmetatable, debug.getmetatable
local floor, format, match, gsub, pack, unpack, concat =
    math.floor, string.format, string.match, string.gsub, table.pack, table.unpack, table.concat

-- Tables that came out of a file are locked: hidden[table] holds what is in them.
local hidden = setmetatable({}, { __mode = "k" })

-- An error names the line of the mod, not a line in here.
local function fail(text)
    for level = 2, 40 do
        local at = debug.getinfo(level, "Sl")
        if not at then
            break
        elseif at.currentline > 0 and at.source ~= "=hoi4" then
            error(at.short_src .. ":" .. at.currentline .. ": " .. text, 0)
        end
    end
    error(text, 0)
end
local function done(value, why)
    if why then
        fail(why)
    end
    return value
end

local function plain(value)
    local kind = type(value)
    if kind == "userdata" then
        return (match(tostring(value), "^[^\n]*"))
    elseif kind == "table" or kind == "function" then
        local meta = getmetatable(value)
        if kind == "table" and type(meta) == "table" and (hidden[value] or rawget(meta, "__tostring")) then
            local own = hidden[value] and getmetatable(hidden[value]) or meta
            local text = type(own) == "table" and rawget(own, "__tostring")
            if text then
                return text(value)
            end
        end
        return kind
    end
    return tostring(value)
end

local function sorted_pairs(object)
    if type(object) ~= "table" then
        fail("pairs needs a table, not " .. type(object))
    end
    local keys, at = raw.keys(hidden[object] or object), 0
    return function()
        while true do
            at = at + 1
            local key = keys[at]
            if key == nil then
                return nil
            end
            local value = object[key]
            if value ~= nil then
                return key, value
            end
        end
    end
end

-- Lua's own sort may look at the clock. This one keeps equal entries in their order.
local function sort(list, before)
    before = before or function(a, b) return a < b end
    local count, from, to = #list, {}, {}
    for i = 1, count do
        from[i] = list[i]
    end
    local width = 1
    while width < count do
        for left = 1, count, 2 * width do
            local middle = math.min(left + width, count + 1)
            local right = math.min(left + 2 * width, count + 1)
            local a, b = left, middle
            for i = left, right - 1 do
                if b >= right or (a < middle and not before(from[b], from[a])) then
                    to[i], a = from[a], a + 1
                else
                    to[i], b = from[b], b + 1
                end
            end
        end
        from, to, width = to, from, 2 * width
    end
    for i = 1, count do
        list[i] = from[i]
    end
end

local function copy(from, names)
    local to = {}
    for name in names:gmatch("%S+") do
        to[name] = from[name]
    end
    return to
end

local G = copy(_G, "assert error ipairs select tonumber type")
G.tostring = plain
G.pairs = sorted_pairs
function G.next(object, key)
    if key ~= nil then
        fail("next with a key is not here, use pairs")
    end
    return sorted_pairs(object)()
end
function G.pcall(f, ...)
    local result = pack(pcall(f, ...))
    if not result[1] and raw.spent() then
        error(result[2], 0)
    end
    return unpack(result, 1, result.n)
end
function G.setmetatable(object, meta)
    if type(meta) == "table" and (meta.__gc ~= nil or meta.__mode ~= nil) then
        fail("__gc and __mode are not here")
    end
    return setmetatable(object, meta)
end
function G.getmetatable(object)
    return type(object) == "table" and open_getmetatable(object) or nil
end

G.math = copy(math, "abs ceil floor fmod max min modf pi sqrt tointeger type ult huge maxinteger mininteger")
G.table = copy(table, "concat insert move pack remove unpack")
G.table.sort = sort
G.utf8 = copy(utf8, "char charpattern codepoint codes len offset")

-- Text methods such as ("x"):upper() reach this table, so it is changed in place.
string.dump = nil
local rep = string.rep
function string.rep(text, times, between)
    if (#text + #(between or "")) * (tonumber(times) or 0) > 1000000 then
        fail("the text would be too long")
    end
    return rep(text, times, between)
end
function string.format(form, ...)
    if match(gsub(form, "%%%%", ""), "%%[^%a]*p") then
        fail("%p is not here")
    end
    local values = pack(...)
    for i = 1, values.n do
        if type(values[i]) == "table" or type(values[i]) == "function" then
            values[i] = plain(values[i])
        end
    end
    return format(form, unpack(values, 1, values.n))
end
G.string = string

-- Writes a Lua value the way script writes it.
local script
local function number_text(value)
    if value ~= value or value == math.huge or value == -math.huge then
        fail("this number cannot go into script: " .. tostring(value))
    end
    local whole = math.tointeger(value)
    if whole then
        return format("%d", whole)
    end
    local text = gsub(gsub(format("%.5f", value), "0+$", ""), "%.$", "")
    return text == "-0" and "0" or text
end
local function block(value)
    local parts = {}
    for key, inner in sorted_pairs(value) do
        if type(key) == "number" then
            parts[#parts + 1] = script(inner)
        else
            parts[#parts + 1] = key .. " = " .. script(inner)
        end
    end
    return "{ " .. concat(parts, " ") .. " }"
end
function script(value)
    local kind = type(value)
    if kind == "number" then
        return (number_text(value))
    elseif kind == "boolean" then
        return value and "yes" or "no"
    elseif kind == "table" then
        return block(value)
    elseif kind == "string" then
        if match(value, "^[%w_%.:@%^%?%-]+$") then
            return value
        end
        return '"' .. gsub(gsub(value, "\\", "\\\\"), '"', '\\"') .. '"'
    end
    fail("a " .. kind .. " cannot go into script")
end

local function name_of(name)
    if type(name) ~= "string" or not match(name, "^[%a_%d][%w_%.:@%^%?%-]*$") then
        fail("not a variable name: " .. plain(name))
    end
    return name
end
local function changes()
    if raw.asking() then
        fail("a trigger may only look: changes and random numbers need an effect")
    end
end

local UNIT <const> = 100000
local hoi4 = {}
hoi4.neighbours, hoi4.distance, hoi4.path = raw.neighbours, raw.distance, raw.path
function hoi4.regions(list)
    return raw.regions(hidden[list] or list)
end
-- hoi4.get("x", 5): 5 when nothing is stored. hoi4.has("x") tells the two apart.
function hoi4.has(name)
    return done(raw.has(name_of(name)))
end
function hoi4.get(name, default)
    if default ~= nil and not hoi4.has(name) then
        return default
    end
    local value = done(raw.read(name_of(name)))
    return value % UNIT == 0 and value // UNIT or value / UNIT
end
function hoi4.set(name, value)
    changes()
    name_of(name)
    if type(value) == "string" then
        return done(raw.point(name, script(value)))
    elseif type(value) ~= "number" then
        fail("a variable takes a number or a name, not " .. type(value))
    end
    if not (value > -9.0e13 and value < 9.0e13) then
        fail("this number does not fit into a variable: " .. tostring(value))
    end
    local whole = math.tointeger(value)
    done(raw.write(name, whole and whole * UNIT or floor(value * UNIT + 0.5)))
end

-- A variable can point at a country or a state. The game keeps these as marked numbers.
function hoi4.country(name)
    local value = done(raw.read(name_of(name)))
    if value >> 24 == 0x40 then
        local tag = string.char(value & 255, value >> 8 & 255, value >> 16 & 255)
        if match(tag, "^%u[%u%d][%u%d]$") then
            return tag
        end
    end
end
function hoi4.state(name)
    local value = done(raw.read(name_of(name)))
    if value // 0x10000000 == -4 then
        return value & 0xfffffff
    end
end
local function array(read)
    return function(name)
        local list, count = {}, hoi4.get(name_of(name) .. "^num")
        for i = 0, count - 1 do
            list[#list + 1] = read(name .. "^" .. i)
        end
        return list
    end
end
hoi4.numbers, hoi4.countries, hoi4.states = array(hoi4.get), array(hoi4.country), array(hoi4.state)

function hoi4.date()
    return { year = hoi4.get("global.year"), days = hoi4.get("global.num_days") }
end
function hoi4.random(most)
    changes()
    if raw.chance() then
        fail("a tooltip cannot know a random number")
    end
    local text = "set_temp_variable_to_random = { var = hse_lua_random }"
    done(raw.run(text))
    local high = done(raw.read("hse_lua_random"))
    done(raw.run(text))
    local part = high * UNIT + done(raw.read("hse_lua_random"))
    if most == nil then
        return part / (UNIT * UNIT)
    end
    most = math.tointeger(most)
    if not most or most < 1 or most > 100000000 then
        fail("random takes a whole number from 1 to 100000000")
    end
    return part * most // (UNIT * UNIT) + 1
end
-- The text of a localisation key instead of what the game would write by itself.
function hoi4.tooltip(key)
    if type(key) ~= "string" or not match(key, "^[%w_%.%-]+$") then
        fail("not a localisation key: " .. plain(key))
    end
    done(raw.tooltip(key))
end
function hoi4.log(...)
    local words = pack(...)
    for i = 1, words.n do
        words[i] = plain(words[i])
    end
    raw.log(concat(words, " "))
end
G.print = hoi4.log

-- hoi4.effect("text"), hoi4.effect.add_stability(0.1), hoi4.trigger.has_country_flag("x")
local function words(act)
    return setmetatable({}, {
        __index = function(_, name)
            return function(value)
                return act(name .. " = " .. script(value))
            end
        end,
        __call = function(_, text)
            if type(text) ~= "string" then
                fail("script text is missing")
            end
            return act(text)
        end,
    })
end
hoi4.effect = words(function(text)
    changes()
    done(raw.run(text))
end)
hoi4.trigger = words(function(text)
    return done(raw.check(text))
end)

local CALL <const> = ' = { %s log = "lua: @call" }'
function hoi4.scope(who, act)
    local result = { n = 0 }
    done(raw.enter(script(who) .. format(CALL, ""), function()
        result = pack(act())
        return true
    end))
    return unpack(result, 1, result.n)
end
function hoi4.each(kind, limit, act)
    if act == nil then
        limit, act = nil, limit
    end
    if type(act) ~= "function" or type(kind) ~= "string" then
        fail("each needs a kind such as \"owned_state\" and a function")
    end
    local asking = raw.asking()
    limit = limit or ""
    if not asking and limit ~= "" then
        limit = "limit = { " .. limit .. " }"
    end
    done(raw.enter((asking and "any_" or "every_") .. kind .. format(CALL, limit), function()
        return act() == true
    end))
end
local function register(window, name, event, fn, options)
    local at = debug.getinfo(3, "Sl")
    if not at or at.what ~= "main" or not match(at.source, "^@common/lua/") then
        fail("register window handlers at the top of a common/lua file")
    end
    if type(fn) ~= "function" then fail("a window handler needs a function") end
    local function run(w, n, e, shift, ctrl, wheel)
        fn({ window=w, name=n, event=e, shift=shift, ctrl=ctrl, wheel=wheel,
             element=hoi4.element(w, n) })
    end
    -- Keep fn separately so settle can also visit locals of anonymous handlers.
    return done(raw.register(window, name, event, fn, options and options.replace == true or false,
                             at.short_src, at.currentline, run))
end
local function widget(w, n, action, a, b, seconds)
    local value, second, why = raw.widget(w, n, action, a, b, seconds)
    if why then fail(why) end
    return value, second
end
function hoi4.element(w, n)
    if type(w) ~= "string" or type(n) ~= "string" then fail("element needs two names") end
    local handle = {window=w, name=n}
    for _, op in ipairs({"exists", "position", "size", "set_position", "move", "set_size",
                         "set_picture", "set_frame", "set_visible", "set_enabled", "set_text"}) do
        handle[op] = function(_, a, b, seconds) return widget(w, n, op, a, b, seconds) end
    end
    function handle:point(seconds) return widget(w, n, "point", nil, nil, seconds) end
    function handle:on(event, fn, options)
        if event ~= "click" and event ~= "right_click" and event ~= "hover" and event ~= "leave" and event ~= "wheel" then
            fail("unknown element event")
        end
        local ok = register(w, n, event, fn, options)
        return ok
    end
    return handle
end
function hoi4.is_open(w) return widget(w, "", "is_open") end
function hoi4.on_open(w, fn)
    local ok = register(w, "", "open", fn)
    return ok
end
function hoi4.hotkey(key, fn, options)
    local ok = register(options and options.window or "", key, "hotkey", fn, options)
    return ok
end
G.hoi4 = hoi4

-- After the files are read, everything that outlives a call is locked. A value that a file keeps
-- in a local is put back after each call: only variables and flags of the game are in a save.
local kept = {}
local function lock(object)
    local inside, own = {}, getmetatable(object)
    for key, value in next, object do
        inside[key] = value
    end
    local meta = {}
    if type(own) == "table" then
        for key, value in next, own do
            meta[key] = value
        end
    end
    for key in next, inside do
        -- A class serves as its own metatable, and Lua looks for these names in the table itself.
        if not (type(key) == "string" and match(key, "^__")) then
            object[key] = nil
        end
    end
    debug.setmetatable(inside, own)
    hidden[object] = inside
    meta.__index = inside
    meta.__len = meta.__len or function() return #inside end
    meta.__newindex = function(_, key)
        fail("'" .. plain(key) .. "' would be forgotten in a save: write 'local', or keep it in a variable or flag of the game")
    end
    meta.__metatable = own or false
    debug.setmetatable(object, meta)
end
local function settle(callbacks)
    local seen, tables, queue, cells = {}, {}, { G }, {}
    for _, callback in ipairs(callbacks) do queue[#queue+1] = callback end
    while #queue > 0 do
        local object = table.remove(queue)
        if not seen[object] then
            seen[object] = true
            local function add(value)
                if type(value) == "table" or type(value) == "function" then
                    queue[#queue + 1] = value
                end
            end
            if type(object) == "table" then
                tables[#tables + 1] = object
                add(getmetatable(object))
                for key, value in next, object do
                    add(key)
                    add(value)
                end
            elseif match(debug.getinfo(object, "S").source, "^@common/lua/") then
                for i = 1, 255 do
                    local name, value = debug.getupvalue(object, i)
                    if not name then
                        break
                    end
                    add(value)
                    local cell = debug.upvalueid(object, i)
                    if name ~= "_ENV" and not cells[cell] then
                        cells[cell] = true
                        kept[#kept + 1] = { object, i, value, name }
                    end
                end
            end
        end
    end
    for _, object in ipairs(tables) do
        lock(object)
    end
end
local function put_back()
    for _, one in ipairs(kept) do
        local _, value = debug.getupvalue(one[1], one[2])
        if not rawequal(value, one[3]) and (value == value or one[3] == one[3]) then
            debug.setupvalue(one[1], one[2], one[3])
            if not one[5] then
                one[5] = true
                raw.log(debug.getinfo(one[1], "S").short_src .. ": the local '" .. one[4]
                    .. "' was changed and is set back after each call: only variables and flags of the game are in a save")
            end
        end
    end
end

return G, settle, put_back
