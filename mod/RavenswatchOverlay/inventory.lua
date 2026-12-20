local R = require "rsmm"
local inventory_owner = require "inventory_owner"
local observers = require "observers"
local ids = require "item_ids"
local identity = require "identity"
local runtime = require "runtime_items"
local probe = require "inventory_probe"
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

local catalog_miss
local copies, origin, interrupted, resume
local previous, chapter_registrations, grant_calls, unresolved
function M.reset(started)
    probe.clear()
    previous, chapter_registrations = nil, 0
    catalog_miss = nil
    grant_calls, unresolved = 0, 0
    resume = nil
    copies, origin, interrupted = {}, started and "starting" or "partial", nil
    names, next_id, pool_size = {}, 1, nil
    definitions, grants = {}, {}
end
M.reset()

function M.invalidate()
    probe.clear()
    interrupted = "removal"
end

-- Trade dialogues can consume a copy without sending REMOVE_*.
-- Successful dialogue alone does not distinguish trading from declining.
local trades = {
    Refugee_Scenario_Woman_4 = true,   -- Maria
    Refugee_Scenario_Child_2 = true,   -- Dodger
    Refugee_Scenario_Old_Man_2 = true, -- Shylock
}

function M.refugee(ev)
    if ev.status ~= "success" or ev.type ~= "refugee" then return end
    if trades[ev.event_name] then
        probe.clear()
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
    if type(n) ~= "number" or n % 1 ~= 0 or n < 1 or n > 1024 then
        -- A rebuilt pool can have the same size and entirely new definitions.
        if pool_size then names, next_id, definitions, pool_size = {}, 1, {}, nil end
        return
    end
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

local function low_bits(value, modulus)
    if type(value) == "number" and value >= 0 and value % 1 == 0 then
        return math.tointeger(value % modulus)
    end
end

-- Inspect only while the SDK owns the argument. Keep the two identity
-- sources separate until a recorded selection corroborates them.
local grant_armed = observers.observe("grant", "Hero_GrantMagicalObject", "vppuup",
    function(_, hero, def, count, duplicate)
        if not inventory_owner.matches(hero) then return end
        probe.clear()
        grant_calls = grant_calls + 1
        local key = definitions[def]
        local entry = { key = key, label = M.label(def),
            count = low_bits(count, 65536), flag = low_bits(duplicate, 256) }
        grant_serial = grant_serial + 1
        entry.serial = grant_serial
        local screen = screens.current()
        entry.screen = screen and screen.serial
        local ok, kind, resource, _, method = pcall(runtime.owner_resource, def, M)
        if ok then
            entry.kind = kind
            if method == "catalog_miss" then catalog_miss = true end
            if type(resource) == "string" and known[resource:lower()] == resource then
                entry.resource = resource
            end
        end
        local id = entry.resource
        if id and entry.count and entry.count > 0 then
            copies[id] = (copies[id] or 0) + entry.count
        else
            unresolved = unresolved + 1
            interrupted = interrupted or "unresolved"
        end
        grants[#grants + 1] = entry
        if #grants > 8 then table.remove(grants, 1) end
        R.log("[buddy] grant", names[key] or "unknown", entry.count or "?", entry.flag or "?")
    end)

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
    probe.attach(snapshot)
    snapshot.grant_observer = grant_armed
    if origin == "starting" then
        if snapshot.chapter == 0 then
            origin = "first_chapter"
        elseif grant_calls > 0 or (snapshot.item_registrations or 0) > 0 then
            origin = "partial"
        elseif snapshot.chapter and snapshot.chapter > 0 and snapshot.level and snapshot.level > 0
            and snapshot.shards and snapshot.shards >= 0 then
            resume = {chapter=snapshot.chapter, level=snapshot.level, shards=snapshot.shards}
            origin = "resumed"
        end
    end
    if resume then
        snapshot.resume_level, snapshot.resume_shards = resume.level, resume.shards
        snapshot.resume_chapter = resume.chapter
    end
    local totals, granted = {}, 0
    local object_types, object_copies = 0, 0
    for id, count in pairs(copies) do
        granted = granted + count
        if not id:match("^Power_Up_") then
            object_types = object_types + 1
            object_copies = object_copies + count
        end
        totals[#totals + 1] = id .. "=" .. tostring(count)
    end
    table.sort(totals)
    snapshot.grant_totals = table.concat(totals, "|")
    snapshot.catalog_miss = catalog_miss
    snapshot.grant_history = interrupted or (origin == "starting" and "partial" or origin)
    track_chapter(snapshot, #totals, granted)
    -- Cumulative local grants only. Neither count establishes current ownership.
    if grant_armed then
        snapshot.grant_calls, snapshot.grant_unresolved = grant_calls, unresolved
        snapshot.grant_types, snapshot.grant_copies = #totals, granted
        snapshot.grant_object_types, snapshot.grant_object_copies = object_types, object_copies
        if snapshot.item_registrations then
            local calls = snapshot.item_registrations - (snapshot.chapter_registrations or 0)
            snapshot.registration_copy_delta = calls - granted
            snapshot.registration_type_delta = calls - #totals
        end
    end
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
