local R = require "rsmm"
local M = {}
local local_only = {local_only=true}
local names = {
    Red="Scarlet", Piper="Pied Piper", Beowulf="Beowulf", Snow_Queen="The Snow Queen",
    Aladdin="Aladdin", Melusine="Melusine", Geppetto="Geppetto", Sun_Wukong="Sun Wukong",
    Carmilla="Carmilla", Romeo="Romeo", Juliet="Juliet", Merlin="Merlin", Kintaro="Kintaro",
}
local reported, snapshot, multiplayer
local function cached(key)
    if R.game and R.game.cached and (not R.game.keys or R.game.keys[key]) then
        return R.game.cached(key)
    end
end

local function size(n)
    if type(n) == "number" and n >= 2 and n <= 4 then return math.tointeger(n) end
end

function M.session_size()
    return size(cached("game_session_size")) or reported or multiplayer
end

function M.size()
    return M.session_size() or size(cached("hero_count"))
end

function M.clear()
    snapshot = nil
end

function M.reset()
    snapshot, reported, multiplayer = nil, nil, nil
end

function M.report(n)
    reported = size(n)
    if reported then multiplayer = reported end
end

function M.hero()
    local hero
    if M.size() then hero = R.entity.hero(local_only)
    else hero = R.entity.hero() end
    if hero and hero ~= 0 then return hero end
end

local function display_name(value)
    if type(value) ~= "string" or #value > 128 or value:find("%c") or not value:find("%S") then return end
    if utf8 and utf8.len and not utf8.len(value) then return end
    return value
end

local function roster(s)
    if not (R.player and R.player.name and R.lobby and R.lobby.members) then return "unavailable" end
    local me, members = display_name(R.player.name()), R.lobby.members()
    if not me or type(members) ~= "table" or #members ~= s.count then return "incomplete" end
    local by_name, allies, picks = {}, {}, {}
    for _, m in ipairs(members) do
        local name = display_name(m.name)
        if not name or by_name[name] then return "ambiguous" end
        local pick = R.lobby.hero_name and names[R.lobby.hero_name(m.hero_id)] or nil
        local member = {name=name, pick=pick}
        by_name[name] = member
        if name ~= me then
            allies[#allies + 1] = member
            if pick then picks[#picks + 1] = pick end
        end
    end
    if not by_name[me] then return "incomplete" end
    -- Stable across lobby reordering. These indices are independent of damage slots.
    table.sort(allies, function(a, b) return a.name < b.name end)
    s.recorder, s.allies = me, allies
    if not by_name[me].pick or #picks ~= #allies then return "incomplete" end
    table.sort(picks)
    s.mine, s.picks = by_name[me].pick, table.concat(picks, "|")
    if not (R.damage and R.damage.board) then return "lobby" end
    -- Rank and label are unstable. Only join an explicitly identified player.
    local matched, used, slots = {}, {}, {}
    for _, entry in ipairs(R.damage.board()) do
        if not entry.pending then
            local player, slot = entry.player, math.tointeger(entry.slot)
            if not slot or slot < 1 or slot > 4 or slots[slot] then return "ambiguous" end
            slots[slot] = true
            if entry.is_local == true and player and not entry.label_guess and player ~= me then
                return "ambiguous"
            end
            if entry.is_local == false and player and not entry.label_guess then
                if player == me or used[player] or not by_name[player] then return "ambiguous" end
                used[player], matched[slot] = slot, by_name[player].pick
            end
        end
    end
    s.matched, s.slots = matched, used
    return next(matched) and "matched" or "lobby"
end

local function consistent(n)
    local heroes, session = cached("hero_count"), cached("game_session_size")
    return (heroes == n or session == n or reported == n)
        and (not heroes or heroes == n) and (not session or session == n)
        and (not reported or reported == n) and cached("is_connected_to_session") ~= 0
end

-- Poll on the main thread only. No lobby scans or identity sweeps.
function M.refresh()
    snapshot = nil
    local n = M.size()
    if not n or not R.run.playing() or cached("is_in_loading_screen") == 1 then return end
    -- A disconnect or map change can briefly leave only the local controller.
    if size(cached("game_session_size")) or reported then multiplayer = n end
    local s = {count=n, chapter=cached("current_chapter"), controller=M.hero()}
    snapshot = s
    if not s.controller or not consistent(n) then s.status = "uncertain"; return end
    local ok, status = pcall(roster, s)
    s.status = ok and status or "unavailable"
end

function M.attach(row, controller)
    local n, s = M.size(), snapshot
    if not n then return end
    row.party_run = true
    controller = controller or M.hero()
    if not controller then row.roster_status = "uncertain"; return end
    row.local_confirmed = true
    if R.damage and R.damage.tracks_allies then
        local ok, available = pcall(R.damage.tracks_allies)
        if ok and type(available) == "boolean" then row.ally_meter = available end
    end
    if not s or n ~= s.count or s.chapter ~= row.chapter
        or controller ~= s.controller or not consistent(n) then
        row.roster_status = "uncertain"
        return
    end
    row.roster_status = s.status
    if s.allies then
        row.recorder_name = s.recorder
        for i, member in ipairs(s.allies) do
            local prefix = "lobby_ally_" .. i .. "_"
            row[prefix .. "name"], row[prefix .. "pick"] = member.name, member.pick
            if s.slots then row[prefix .. "slot"] = s.slots[member.name] end
        end
    end
    if s.status ~= "matched" and s.status ~= "lobby" then return end
    row.lobby_self, row.lobby_allies = s.mine, s.picks
    for i = 1, n - 1 do
        local prefix = "party_" .. i .. "_"
        if s.matched then row[prefix .. "pick"] = s.matched[row[prefix .. "slot"]] end
    end
end
return M
