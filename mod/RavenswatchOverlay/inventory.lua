local R = require "rsmm"
local ids = require "item_ids"
local M = {}
local names, next_id, pool_size, definitions, grants

function M.reset()
    names, next_id, pool_size = {}, 1, nil
    definitions, grants = {}, {}
end
M.reset()

local function guid(lo, hi)
    if lo and hi then return string.format("0x%x:0x%x", lo, hi) end
end

-- The global pool is a catalog, not the hero's inventory.
function M.refresh()
    if not R.run.playing() or not R.entity.hero() then return end
    local n = R.give.count()
    if n < 1 or n > 1024 then return end
    if n ~= pool_size then
        M.reset()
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

local grant_armed = false
if R.debug and R.debug.observe then
    local ok, armed = pcall(R.debug.observe, "Hero_GrantMagicalObject", "vppuup",
        function(_, hero, def, count, duplicate)
            if hero == nil or hero ~= R.entity.hero() then return end
            local key = definitions[def]
            local entry = { key = key, count = count % 65536, flag = duplicate % 256 }
            grants[#grants + 1] = entry
            if #grants > 8 then table.remove(grants, 1) end
            R.log("[buddy] grant", names[key] or "unknown", entry.count, entry.flag)
        end)
    grant_armed = ok and armed or false
    R.log("[buddy] grant observer", grant_armed)
end

function M.definition(def) return names[definitions[def]] end
function M.progress() return next_id > #ids and "ready" or "pending" end

function M.identify(card) return names[card] end

function M.attach(snapshot, events)
    snapshot.grant_observer = grant_armed
    for i, entry in ipairs(grants) do
        local prefix = "grant_" .. i .. "_"
        snapshot[prefix .. "id"] = names[entry.key] or "unknown"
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
