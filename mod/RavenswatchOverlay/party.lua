-- Other players’ names are only transient join keys.
local R = require "rsmm"
local M = {}
local local_only = {local_only=true}
local names = {
    Red="Scarlet", Piper="Pied Piper", Beowulf="Beowulf", Snow_Queen="The Snow Queen",
    Aladdin="Aladdin", Melusine="Melusine", Geppetto="Geppetto", Sun_Wukong="Sun Wukong",
    Carmilla="Carmilla", Romeo="Romeo", Juliet="Juliet", Merlin="Merlin", Kintaro="Kintaro",
}
local reported, snapshot
local function cached(key)
    if R.game and R.game.cached and (not R.game.keys or R.game.keys[key]) then
        return R.game.cached(key)
    end
end

local function size(n)
    if type(n) == "number" and n >= 2 and n <= 4 then return math.tointeger(n) end
end

function M.size()
    return size(cached("game_session_size")) or size(cached("hero_count")) or reported
end

function M.clear()
    snapshot = nil
end

function M.reset()
    snapshot, reported = nil, nil
end

function M.report(n)
    reported = size(n)
end

function M.hero()
    if not M.size() then return R.entity.hero() end
    return R.entity.hero(local_only)
end

local function roster(s)
    if not (R.player and R.player.name and R.lobby and R.lobby.members and R.lobby.hero_name) then
        return "unavailable"
    end
    local me, members = R.player.name(), R.lobby.members()
    if type(me) ~= "string" or me == "" or type(members) ~= "table" or #members ~= s.count then
        return "incomplete"
    end
    local by_name, picks = {}, {}
    for _, m in ipairs(members) do
        local pick = names[R.lobby.hero_name(m.hero_id)]
        if not pick or type(m.name) ~= "string" or m.name == "" or by_name[m.name] then
            return "ambiguous"
        end
        by_name[m.name] = pick
        if m.name ~= me then picks[#picks + 1] = pick end
    end
    if not by_name[me] then return "incomplete" end
    s.recorder = me
    table.sort(picks)
    s.mine, s.picks = by_name[me], table.concat(picks, "|")
    if not (R.damage and R.damage.board) then return "lobby" end
    -- Rank and label are unstable. Only join an explicitly identified player.
    local matched, used, slots = {}, {}, {}
    for _, entry in ipairs(R.damage.board()) do
        if not entry.pending and entry.is_local == false then
            local player, slot = entry.player, math.tointeger(entry.slot)
            if not slot or slot < 1 or slot > 4 or slots[slot] then return "ambiguous" end
            slots[slot] = true
            if player and not entry.label_guess then
                if player == me or used[player] or not by_name[player] then return "ambiguous" end
                used[player], matched[slot] = true, by_name[player]
            end
        end
    end
    s.matched = matched
    return next(matched) and "matched" or "lobby"
end

local function consistent(n)
    local heroes, session = cached("hero_count"), cached("game_session_size")
    return (not heroes or heroes == n) and (not session or session == n)
        and (not reported or reported == n) and cached("is_connected_to_session") ~= 0
end

-- Poll on the main thread only. No lobby scans or identity sweeps.
function M.refresh()
    snapshot = nil
    local n = M.size()
    if not n or not R.run.playing() or cached("is_in_loading_screen") == 1 then return end
    local s = {count=n, chapter=cached("current_chapter")}
    snapshot = s
    if not consistent(n) then s.status = "uncertain"; return end
    local ok, status = pcall(roster, s)
    s.status = ok and status or "unavailable"
end

-- Called only for explicit local opt-in. Never use a board or remote name.
function M.include_recorder(row)
    if not snapshot or row.local_confirmed ~= true or not row.lobby_self
        or (row.roster_status ~= "lobby" and row.roster_status ~= "matched") then return end
    local name = snapshot.recorder
    if not name or #name > 128 or name:find("%c") or not name:find("%S") then return end
    if utf8 and utf8.len and not utf8.len(name) then return end
    row.recorder_name = name
end

function M.attach(row)
    local n, s = M.size(), snapshot
    if not n then return end
    row.local_confirmed = true
    if R.damage and R.damage.tracks_allies then
        local ok, available = pcall(R.damage.tracks_allies)
        if ok and type(available) == "boolean" then row.ally_meter = available end
    end
    if not s or n ~= s.count or s.chapter ~= row.chapter or not consistent(n) then
        row.roster_status = "uncertain"
        return
    end
    row.roster_status = s.status
    if s.status ~= "matched" and s.status ~= "lobby" then return end
    row.lobby_self, row.lobby_allies = s.mine, s.picks
    for i = 1, n - 1 do
        local prefix = "party_" .. i .. "_"
        if s.matched then row[prefix .. "pick"] = s.matched[row[prefix .. "slot"]] end
    end
end
return M
