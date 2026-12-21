local party = require "party"
-- Analytics can repeat per chapter. Keep the latest report, never add reports.
local R = require "rsmm"
local M = {}
local data, chapter, modifier, hero, template
local fields = {"enemy_killed", "damage_dealt", "damage_received", "level_reached",
    "dream_shard_collected", "dream_shard_spend", "reroll_used", "revive_token"}
local stats = {}
for name, spec in pairs(R.stat and R.stat.keys or {}) do
    if type(spec) == "table" and spec.key and name:match("^[%w_]+$") then stats[spec.key] = name end
end

local function number(n, max)
    n = tonumber(n)
    if n and n >= 0 and n <= max then return n end
end

local function integer(n, max)
    local value = number(n, max)
    return value and math.tointeger(value)
end

local function float(bits)
    bits = integer(bits, 0xffffffff)
    if bits and string.unpack and string.pack then
        local value = string.unpack("<f", string.pack("<I4", bits))
        return number(value, 1e6)
    end
end

local function reset()
    party.reset()
    data, chapter, modifier, hero, template = {}, nil, nil, nil, nil
end
reset()
R.on("run:start", reset)
R.on("run_start", function(ev)
    local n = integer(ev.player_count, 4)
    if n and n > 0 then data.reported_players = n; party.report(n) end
end)
R.on("chapter_end", function(ev)
    chapter = {}
    for _, key in ipairs(fields) do
        chapter["chapter_report_" .. key] = number(ev[key], 1e12)
    end
    data.chapter_reports = (data.chapter_reports or 0) + 1
end)

-- Bus signals may refer to a teammate. Keep them out of the local life counters.
for event, key in pairs({HERO_DEATH_DOOR="down_signals", REVIVE_TOKEN_LOSS="token_loss_signals"}) do
    R.on("gameplay:" .. event, function()
        data[key] = (data[key] or 0) + 1
    end)
end

local function matches_hero(ev)
    -- Until RSMM learns the dispatcher offset, give.hero() can point to an ally.
    if party.size() then return false end
    local target = math.tointeger(tonumber(ev.dispatcher))
    return target and target > 0 and R.give and R.give.hero and R.give.hero() == target
end

-- Accept only the loader's typed layouts. Never copy raw event windows.
for name, schema in pairs({
    GAIN_DREAM_SHARDS={"oCDtNamedEventGainDreamShards", "u58", 0x7fffffff, "shards"},
    GAIN_REROLL={"oCDtNamedEventGainReroll", "u50", 0x7fff, "rerolls"},
}) do
    R.on("gameplay:" .. name, function(ev)
        if ev.class ~= schema[1] or not matches_hero(ev) then return end
        local amount = integer(ev[schema[2]], schema[3])
        if amount and amount > 0 then
            local key = "observed_gain_" .. schema[4]
            data[key] = (data[key] or 0) + amount
        end
    end)
end
R.on("gameplay:ADD_MODIFIER", function(ev)
    if ev.class ~= "oCGameEventNetworkModifier" or not matches_hero(ev) then return end
    local name = stats[tonumber(ev.u54)]
    if not name then return end
    data.modifier_signals = (data.modifier_signals or 0) + 1
    modifier = {modifier_stat=name, modifier_id=integer(ev.u58, 0xffffffff),
        modifier_duration=float(ev.u80), modifier_stack_factor=float(ev.u84)}
end)

function M.refresh()
    hero, template = nil, nil
    if not (R.hero and R.hero.entity and R.run.playing()) then return end
    local current = party.hero()
    if not current then return end
    local ok, name = pcall(R.hero.entity)
    if ok and type(name) == "string" then
        local base = name:match("([^/\\]+)$")
        base = base and base:gsub("%.entity%.ot$", "")
        if base and #base <= 96 and base:match("^Hero_[%w_]+$") then
            hero, template = current, base
        end
    end
end

function M.attach(row, terminal)
    if not terminal and hero and hero == party.hero() then row.hero_template = template end
    for k, v in pairs(data) do row[k] = v end
    if chapter then for k, v in pairs(chapter) do row[k] = v end end
    if modifier then for k, v in pairs(modifier) do row[k] = v end end
end
return M
