-- Tile placement does not imply marker visibility. Keep locations off the HUD.
local R = require "rsmm"
local M = {}
local generation, pending, status = 0, nil, "unavailable"

local labels, label_count, reveals, summary = {}, 0, 0, nil

-- A dispatcher can receive multiple events. It does not identify a visible POI.
function M.observe(entry, ev)
    if entry.event == "gameplay:CROWS_MAP_REVEAL" then
        reveals = reveals + 1
        entry.reveal_index = reveals
    elseif entry.event ~= "gameplay:MINIMAP_PING"
        and entry.event ~= "gameplay:LOCAL_INTERACTION_SUCCESS" then return end
    entry.generation = generation
    local handle = ev.dispatcher
    if type(handle) ~= "string" or not handle:match("^0[xX]%x+$") then return end
    local key = handle:sub(3):lower():gsub("^0+", "")
    if key == "" or #key > 16 then return end
    if not labels[key] and label_count < 512 then
        label_count = label_count + 1
        labels[key] = label_count
    end
    entry.dispatcher_label = labels[key]
end

local function generated(spawner)
    labels, label_count, reveals, summary = {}, 0, 0, nil
    generation = generation + 1
    pending, status = nil, "read_failed"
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
    status = "sampled"
end

function M.start()
    if R.poi and R.poi.on_generated and R.poi.placed then
        local ok, armed = pcall(R.poi.on_generated, generated)
        if ok and armed then status = "armed" end
    end
    R.log("[buddy] map observer", status)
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
    if summary then row.map_named_tiles, row.map_misses = summary.named, summary.misses end
end
return M
