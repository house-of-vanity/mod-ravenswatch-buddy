-- Tile placement does not imply marker visibility. Keep locations off the HUD.
local R = require "rsmm"
local markers = require "marker_trace"
local probe = require "map_probe"
local M = {}
local generation, pending, status = 0, nil, "unavailable"

local labels, label_count, reveals, summary = {}, 0, 0, nil

local positions, revealed, visits, teleports = {}, {}, 0, {}
local active = false
local journal, serial, overflow, publications = {}, 0, 0, 0

-- A loading screen can displace an entire reveal burst from the choice ring.
-- Keep a separate, bounded stream with generation-local IDs and no handles.
local function record(kind, id, seq, index, info)
    if publications == 0 then journal = {} end
    serial, publications = serial + 1, 3
    info = info or {}
    local event = table.concat({serial, kind, id or "-", seq or "-", index or "-",
        info.status or "-", info.name or "-", info.bits or "-", info.tile or "-",
        info.position or "-"}, ":")
    if #journal == 32 then
        table.remove(journal, 1)
        overflow = overflow + 1
    end
    journal[#journal + 1] = event
    R.log("[buddy] map signal", generation, event)
end

local function label(handle)
    local key
    if type(handle) == "string" and handle:match("^0[xX]%x+$") then
        key = handle:sub(3):lower():gsub("^0+", "")
    elseif type(handle) == "number" and handle > 0 and math.tointeger(handle) then
        key = string.format("%x", handle)
    end
    if not key or key == "" or #key > 16 then return end
    if not labels[key] and label_count < 512 then
        label_count = label_count + 1
        labels[key] = label_count
    end
    return labels[key]
end

-- Accept only an isolated position match within one world unit. A tile is
-- not the interaction target and can contain several different actors.
local function nearby(pos)
    if type(pos) ~= "table" then return end
    for i=1,3 do if type(pos[i]) ~= "number" then return end end
    local match
    for i, t in ipairs(positions) do
        if t.x and t.y and t.z and t.spawned then
            local d = (pos[1]-t.x)^2 + (pos[2]-t.y)^2 + (pos[3]-t.z)^2
            if d <= 1 then
                if match then return end
                match = i
            end
        end
    end
    return match
end

local function request(ev)
    if not active or not ev.entity or ev.entity == 0 or ev.entity == ev.interactor then return end
    local id = label(ev.dispatcher)
    if not id then return end
    summary.request_label, summary.nearby_tile = id, nearby(ev.pos)
    local info = probe.target(ev.dispatcher, id, ev.entity) or {}
    info.tile = summary.nearby_tile
    record("request", id, ev.seq, revealed[id], info)
    markers.target(ev.entity, id, generation)
end

-- Repeated labels are evidence of continuity only, never visibility.
function M.observe(entry, ev)
    local reveal = entry.event == "gameplay:CROWS_MAP_REVEAL"
    if reveal then
        reveals = reveals + 1
        entry.reveal_index = reveals
    elseif entry.event ~= "gameplay:MINIMAP_PING"
        and entry.event ~= "gameplay:LOCAL_INTERACTION_SUCCESS" then return end
    entry.generation = generation
    local id = label(ev.dispatcher)
    entry.dispatcher_label = id
    if not active then return end
    if reveal then
        if id then revealed[id] = reveals end
        record("reveal", id, ev.seq, reveals, id and probe.target(ev.dispatcher, id))
    elseif entry.event == "gameplay:LOCAL_INTERACTION_SUCCESS" then
        if revealed[id] then
            entry.prior_reveal_index = revealed[id]
            visits = visits + 1
        end
        record("visit", id, ev.seq, revealed[id], id and probe.target(ev.dispatcher, id))
    else
        record("ping", id, ev.seq, revealed[id])
    end
end

local function reset()
    markers.reset()
    probe.reset()
    journal, serial, overflow, publications = {}, 0, 0, 0
    labels, label_count, reveals, summary, pending = {}, 0, 0, nil, nil
    positions, revealed, visits, teleports, active = {}, {}, 0, {}, false
    if status == "sampled" or status == "read_failed" then status = "armed" end
end

local function generated(spawner)
    reset()
    generation = generation + 1
    status = "read_failed"
    local ok, entries, misses = pcall(R.poi.placed, spawner)
    if not ok or type(entries) ~= "table" then return end
    -- Copy values while the SDK owns the placement records. Never retain addresses.
    local tiles = {}
    for i = 1, math.min(#entries, 512) do
        local e = entries[i]
        local pos = e.pos or {}
        tiles[i] = {name = e.name, spawned = e.entity ~= nil and e.entity ~= 0,
            x = pos[1], y = pos[2], z = pos[3]}
    end
    pending = {tiles = tiles, total = #entries, misses = misses or 0, id = generation}
    summary = {named = #entries, misses = misses or 0}
    positions, active, status = tiles, true, "sampled"
    markers.generated(entries, generation)
end

function M.start()
    if R.poi and R.poi.on_generated and R.poi.placed then
        local ok, armed = pcall(R.poi.on_generated, generated)
        if ok and armed then
            status = "armed"
            if R.interact and R.interact.on then R.interact.on("request", request) end
            if R.on then
                R.on("run:end", reset)
                R.on("menu:enter", reset)
                R.on("gameplay:GAME_END_NEXT_CHAPTER", reset)
                for name, key in pairs({REVEAL_TELEPORTER="reveal", BEHAVIOUR_TELEPORTER_ACTIVATION="activation"}) do
                    R.on("gameplay:" .. name, function(ev)
                        if not active then return end
                        teleports[key] = (teleports[key] or 0) + 1
                        local id = label(ev.dispatcher)
                        teleports[key .. "_label"] = id
                        record("tp_" .. key, id, ev.seq, revealed[id], id and probe.target(ev.dispatcher, id))
                    end)
                end
            end
        end
    end
    R.log("[buddy] map observer", status)
end

function M.refresh()
    if active then probe.refresh(record) end
end

function M.flush()
    local batch = pending
    if not batch then return end
    pending = nil
    R.log("[buddy] map generation", batch.id, "named", batch.total, "misses", batch.misses,
        "logged", #batch.tiles)
    for i, t in ipairs(batch.tiles) do
        local pos = "?"
        if t.x and t.y and t.z then pos = string.format("%.2f,%.2f,%.2f", t.x, t.y, t.z) end
        local name = tostring(t.name or "?"):gsub("%c", " "):sub(1, 160)
        R.log("[buddy] map tile", batch.id, i, t.spawned and "spawned" or "chosen", pos, name)
    end
end

function M.attach(row)
    row.map_observer, row.map_generation = status, generation
    row.map_reveal_events = reveals
    if summary then
        row.map_named_tiles, row.map_misses = summary.named, summary.misses
        row.map_request_label, row.map_request_near_tile = summary.request_label, summary.nearby_tile
        row.map_prior_reveal_matches = visits
        for key, value in pairs(teleports) do row["map_teleporter_" .. key] = value end
        row.map_signal_count, row.map_signal_drops = serial, overflow
        if publications > 0 then
            row.map_signals = table.concat(journal, "|")
            publications = publications - 1
        end
        probe.attach(row)
        markers.attach(row)
    end
end
return M
