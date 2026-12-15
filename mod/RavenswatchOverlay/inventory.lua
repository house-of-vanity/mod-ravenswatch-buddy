local R = require "rsmm"
local ids = require "item_ids"
local identity = require "identity"
local runtime = require "runtime_items"
local screens = require "screens"
local grant_serial = 0
local M = {}
local names, next_id, pool_size, definitions, grants
local known, labels, sequence = {}, {}, 0
for _, id in ipairs(ids) do known[id:lower()] = id end

-- Keep labels across run and pool resets until Lua unloads.
-- Reused addresses may refer to different items. Never use labels as catalog IDs.
function M.label(def)
    if not def or def == 0 then return "?" end
    if not labels[def] then
        sequence = sequence + 1
        labels[def] = tostring(sequence)
    end
    return labels[def]
end

-- Accept only an unambiguous exact catalog name. Never log arbitrary strings.
function M.prototype(def)
    local direct = M.definition(def)
    if direct then return direct, "pool" end
    local candidate, method = identity.lookup(def, definitions, names, known)
    if method then return candidate, method end
    if not R.debug.strings then return nil, "unavailable" end
    local ok, fields = pcall(R.debug.strings, def, { max_off = 0x100, max_len = 96, log = false })
    if not ok or not fields then return nil, "unreadable" end
    local found
    for _, field in ipairs(fields) do
        local id = known[field.text:lower()]
        if id and found and found ~= id then return nil, "ambiguous" end
        found = id or found
    end
    return found, found and "name" or "unknown"
end

local copies, origin, interrupted, resume
local previous, chapter_registrations
function M.reset(started)
    previous, chapter_registrations = nil, 0
    resume = nil
    copies, origin, interrupted = {}, started and "starting" or "partial", nil
    names, next_id, pool_size = {}, 1, nil
    definitions, grants = {}, {}
end
M.reset()

function M.invalidate()
    interrupted = "removal"
end

-- Trade dialogues can consume a copy without sending REMOVE_*.
-- Successful dialogue alone does not distinguish trading from declining.
function M.refugee(ev)
    if ev.status ~= "success" or ev.type ~= "refugee" then return end
    if ev.event_name == "Refugee_Scenario_Woman_4" or ev.event_name == "Refugee_Scenario_Child_2" then
        interrupted = interrupted or "unresolved"
    end
end

local function guid(lo, hi)
    if lo and hi then return string.format("0x%x:0x%x", lo, hi) end
end

-- The global pool is a catalog, not the hero's inventory.
function M.refresh()
    if not R.run.playing() or not R.entity.hero() then return end
    local n = R.give.count()
    if n < 1 or n > 1024 then return end
    if n ~= pool_size then
        names, next_id, definitions = {}, 1, {}
        pool_size = n
        if R.give.guid_at then
            for i = 0, n - 1 do
                local lo, hi, def = R.give.guid_at(i)
                if def and def ~= 0 then definitions[def] = guid(lo, hi) end
            end
        end
    end
    -- Spread the SDK's linear searches over multiple callbacks.
    for i = 1, 3 do
        local id = ids[next_id]
        if not id then break end
        local key = guid(R.give.find(id))
        if key then
            if names[key] == nil then names[key] = id
            elseif names[key] ~= id then names[key] = false end
        end
        next_id = next_id + 1
    end
end

-- Inspect only while the SDK owns the argument. Keep the two identity
-- sources separate until a recorded selection corroborates them.
local grant_armed = false
if R.debug and R.debug.observe then
    local ok, armed = pcall(R.debug.observe, "Hero_GrantMagicalObject", "vppuup",
        function(_, hero, def, count, duplicate)
            if hero == nil or hero ~= R.entity.hero() then return end
            local key = definitions[def]
            local entry = { key = key, label = M.label(def), count = count % 65536, flag = duplicate % 256 }
            grant_serial = grant_serial + 1
            entry.serial = grant_serial
            local screen = screens.current()
            entry.screen = screen and screen.serial
            local ok, kind, resource = pcall(runtime.owner_resource, def, M)
            if ok then entry.kind, entry.resource = kind, resource end
            local id = entry.resource
            if id and known[id:lower()] == id and entry.count > 0 then
                copies[id] = (copies[id] or 0) + entry.count
            else
                interrupted = "unresolved"
            end
            grants[#grants + 1] = entry
            if #grants > 8 then table.remove(grants, 1) end
            R.log("[buddy] grant", names[key] or "unknown", entry.count, entry.flag)
        end)
    grant_armed = ok and armed or false
    R.log("[buddy] grant observer", grant_armed)
end

function M.catalog_id(lo, hi) return names[guid(lo, hi)] end
function M.resource(entity) return identity.resource(entity, known) end
function M.definition(def) return names[definitions[def]] end
function M.progress() return next_id > #ids and "ready" or "pending" end

function M.identify(card) return names[card] end

-- A chapter load can register each distinct grant type again without a new grant.
local function track_chapter(snapshot, distinct, count)
    if origin ~= "first_chapter" or interrupted or not grant_armed then return end
    local chapter = snapshot.chapter
    local calls = snapshot.item_registrations or 0
    local flagged = snapshot.item_registrations_flagged or 0
    local unknown = snapshot.item_registrations_unknown or 0
    if previous and chapter == previous.chapter + 1 and distinct > 0
        and previous.grants == snapshot.grant_totals
        and previous.calls == count + chapter_registrations
        and calls - previous.calls == distinct
        and flagged - previous.flagged == distinct
        and unknown == 0 and previous.unknown == 0 then
        chapter_registrations = chapter_registrations + distinct
    end
    previous = chapter and {chapter=chapter, grants=snapshot.grant_totals,
        calls=calls, flagged=flagged, unknown=unknown}
    if chapter_registrations > 0 then
        snapshot.chapter_registrations = chapter_registrations
    end
end

function M.attach(snapshot, events)
    snapshot.grant_observer = grant_armed
    if origin == "starting" then
        origin = snapshot.chapter == 0 and "first_chapter" or "partial"
        if snapshot.chapter and snapshot.chapter > 0 and snapshot.level and snapshot.shards
            and not next(copies) and (snapshot.item_registrations or 0) == 0 then
            resume = {chapter=snapshot.chapter, level=snapshot.level, shards=snapshot.shards}
            origin = "resumed"
        end
    end
    if resume then
        snapshot.resume_level, snapshot.resume_shards = resume.level, resume.shards
        snapshot.resume_chapter = resume.chapter
    end
    local totals, granted = {}, 0
    for id, count in pairs(copies) do
        granted = granted + count
        totals[#totals + 1] = id .. "=" .. tostring(count)
    end
    table.sort(totals)
    snapshot.grant_totals = table.concat(totals, "|")
    snapshot.grant_history = interrupted or origin
    track_chapter(snapshot, #totals, granted)
    for i, entry in ipairs(grants) do
        local prefix = "grant_" .. i .. "_"
        snapshot[prefix .. "id"] = names[entry.key] or "unknown"
        snapshot[prefix .. "serial"] = entry.serial
        snapshot[prefix .. "screen_serial"] = entry.screen
        snapshot[prefix .. "kind"] = entry.kind
        snapshot[prefix .. "resource"] = entry.resource
        snapshot[prefix .. "label"] = entry.label
        snapshot[prefix .. "count"] = entry.count
        snapshot[prefix .. "flag"] = entry.flag
    end
    snapshot.item_lookup_complete = next_id > #ids
    for i, ev in ipairs(events) do
        local key
        if ev.mo_guid_lo and ev.mo_guid_hi then
            key = ev.mo_guid_lo .. ":" .. ev.mo_guid_hi
        end
        if key and names[key] then
            snapshot["choice_" .. i .. "_catalog_id"] = names[key]
        end
    end
end

return M
