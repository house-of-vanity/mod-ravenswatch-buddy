-- Only changes are observable. A marker part switching on does not establish
-- visibility, current availability or the initial state of either map.
local R = require "rsmm"
local trace = R.trace
local function idle() end
local inactive = {generated=idle, target=idle, reset=idle, attach=idle}
if not trace or not trace.available or not trace.add or not trace.remove or not trace.events
    or not R.entity or not R.entity._parts or not R.rtti or not R.rtti.name
    or not R.ptr or not R.ptr.plausible then return inactive end
local ok, available = pcall(trace.available)
if not ok or not available then return inactive end

local M, session = {}, nil
local MAX_TILES, MAX_TARGETS, MAX_WATCHES, MAX_EVENTS = 8, 16, 48, 64
local marker, state = "oCDtEntityCpntMinimapMarker", "oCEntityCpntState"
local names = {
    ["Hero Presence Big Minimap Marker"] = "big",
    ["Hero Presence Small Minimap Marker"] = "small",
    ["Minimap Big Marker"] = "big",
    ["Minimap Small Marker"] = "small",
    ["State Hero Presence Detected"] = "detected",
    ["State Minimap Marker Displayed"] = "display",
    ["State Teleporter Activated"] = "activated",
}

-- The SDK replaces its event table on trace.start. In that case any watches
-- now at the same addresses belong to the replacement trace.
local function current()
    if not session then return end
    local success, events = pcall(trace.events)
    if not success then return end
    if session.events ~= events then session = nil end
    return session
end

function M.reset()
    local s = current()
    session = nil
    if s and #s.owned > 0 then pcall(trace.remove, s.owned) end
end

local function scan(s, entity, owner)
    if #s.owned >= MAX_WATCHES or not R.ptr.plausible(entity) then return end
    local parts = R.entity._parts(entity)
    if not parts then return end
    local found = {}
    for _, part in ipairs(parts) do
        local role = names[part.name]
        if role and R.ptr.plausible(part.ptr) then
            local class = R.rtti.name(part.ptr)
            local expected = (role == "big" or role == "small") and marker or state
            if class and class:match("([^:]+)$") == expected then
                if found[role] then return end
                found[role] = part.ptr
            end
        end
    end
    -- Detection, teleport and display states alone cannot identify a marker owner.
    if not found.big and not found.small then return end
    for _, role in ipairs({"big", "small", "display", "detected", "activated"}) do
        local ptr = found[role]
        if ptr and #s.owned < MAX_WATCHES then
            local label = owner .. "." .. role
            local alias = "buddy." .. s.generation .. "." .. label
            -- add returns a count, not the set of newly owned watches.
            if trace.add({{ptr=ptr, name=alias}}) == 1 then
                s.owned[#s.owned + 1] = ptr
                s.labels[alias] = label
            end
        end
    end
end

function M.generated(entries, generation)
    M.reset()
    local success, events = pcall(trace.events)
    if not success or type(events) ~= "table" or type(generation) ~= "number"
        or generation < 1 or generation % 1 ~= 0 then return end
    local last = events[#events]
    if last and (type(last) ~= "table" or type(last.seq) ~= "number") then return end
    session = {generation=generation, events=events, seq=last and last.seq or 0, changes=0,
        labels={}, owned={}, targets={}, target_count=0, tile_count=0}
    for i = 1, math.min(512, #entries) do
        local entity = entries[i].entity
        if entity and entity ~= 0 then
            session.tile_count = session.tile_count + 1
            pcall(scan, session, entity, "tile" .. i)
            if session.tile_count >= MAX_TILES then break end
        end
    end
end

-- Called with the SDK's request target only, never the actor or dispatcher.
function M.target(entity, label, generation)
    local s = current()
    if not s or s.generation ~= generation or s.target_count >= MAX_TARGETS
        or type(label) ~= "number" or label < 1 or label > 512 or label % 1 ~= 0
        or s.targets[label] then return end
    s.target_count = s.target_count + 1
    s.targets[label] = true
    pcall(scan, s, entity, "target" .. label)
end

function M.attach(row)
    local s = current()
    if not s then return end
    row.marker_tiles_sampled, row.marker_targets_sampled = s.tile_count, s.target_count
    row.marker_watches = #s.owned
    if #s.owned == 0 then return end
    row.marker_changes = s.changes
    local events = s.events
    local last = events[#events]
    if type(last) ~= "table" or type(last.seq) ~= "number" or last.seq <= s.seq then return end
    local changes = {}
    local first = math.max(1, #events - MAX_EVENTS + 1)
    for i = first, #events do
        local e = events[i]
        if type(e) == "table" and type(e.seq) == "number" and e.seq > s.seq then
            if e.seq > s.seq + 1 then row.marker_trace_gap = true end
            s.seq = e.seq
            local label = s.labels[e.name]
            if label and type(e.on) == "boolean" then
                changes[#changes + 1] = label .. (e.on and "+" or "-")
                s.changes = s.changes + 1
            end
        end
    end
    row.marker_changes = s.changes
    if #changes > 0 then row.marker_transitions = table.concat(changes, "|") end
end

return M
