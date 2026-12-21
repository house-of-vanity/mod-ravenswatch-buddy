-- Read-only e04d inventory evidence. Never populate active_items or item_stacks here.
local R = require "rsmm"
local party = require "party"
local guard = require "probe_guard"
local M = {}
local previous, owner, chapter, sampled_at, status, actor
local local_only = {local_only = true}

local function typed(p, expected)
    if not R.ptr.plausible(p) then return false end
    local name = R.rtti.name(p)
    return name and name:match("([^:]+)$") == expected
end

-- RSMM's deferred e04d notes: FilterOwnedMagicalObjects and GetRemainingStacks.
-- The latter may be remaining capacity, not the number of copies.
local function candidate(read, item)
    local data = read(item + 0x2a8, 8)
    if not R.ptr.plausible(data) then return "?" end
    local n = read(data + 0x50, 4)
    if n and n >= 0 and n <= 255 then return tostring(n) end
    return "?"
end

local function scan(hero, resource)
    local read = R.damage._pread
    local base = hero + 0xdb0
    local data, count, capacity = read(base, 8), read(base + 8, 4), read(base + 12, 4)
    if not count or not capacity or count > 104 or capacity < count or capacity > 256 then
        return nil, "bounds"
    end
    if count == 0 then return nil, "empty" end
    if not R.ptr.plausible(data) then return nil, "array" end
    local entries, names, pointers = {}, {}, {}
    for i = 1, count do
        local item = read(data + (i-1)*8, 8)
        if not typed(item, "oCDtEntityCpntMagicalObject") then return nil, "component" end
        local entity = read(item + 8, 8)
        if not typed(entity, "oCEntity") then return nil, "entity" end
        local id = resource(entity)
        if not id then return nil, "resource" end
        if names[id] then return nil, "duplicate" end
        names[id], pointers[i] = true, item
        entries[i] = id .. "=" .. candidate(read, item)
    end
    -- Re-read without the SDK page cache to reject a changing collection.
    R.damage._pflush()
    if data ~= read(base, 8) or count ~= read(base + 8, 4) or capacity ~= read(base + 12, 4) then
        return nil, "changed"
    end
    for i, item in ipairs(pointers) do
        if item ~= read(data + (i-1)*8, 8) then return nil, "changed" end
    end
    table.sort(entries)
    return table.concat(entries, "|")
end

local function sample(resource, verified)
    local ready, reason = guard.ready()
    if not ready then return nil, reason end
    local cached = R.game.cached
    if not R.run.playing() or cached("is_in_loading_screen") ~= 0
        or cached("is_in_main_menu") ~= 0 then return nil, "inactive" end
    if party.size() or cached("hero_count") ~= 1 or cached("game_session_size") ~= 1 then return nil, "session" end
    local ch = cached("current_chapter")
    local current = R.entity.hero(local_only)
    local hero = verified or current
    if not ch or not typed(hero, "oCDtEntityCpntHeroController") then return nil, "owner" end
    R.damage._pflush()
    local ok, raw, problem = pcall(scan, hero, resource)
    R.damage._pflush()
    if not ok then return nil, "unreadable" end
    if not raw then return nil, problem end
    if R.entity.hero(local_only) ~= current or cached("current_chapter") ~= ch then
        return nil, "changed"
    end
    return raw, nil, hero, ch, current
end

function M.clear()
    previous, owner, chapter, sampled_at, status, actor = nil, nil, nil, nil, nil, nil
end

-- Only scan from the main-thread timer. A publisher tick is not a second sample.
function M.refresh(resource, verified)
    local now = os.time()
    local ok, raw, problem, hero, ch, current = pcall(sample, resource, verified)
    if not ok then raw, problem = nil, "unreadable" end
    if not raw then
        M.clear()
        status = problem
        return
    end
    local stable = raw == previous and owner == hero and actor == current and chapter == ch
        and now >= sampled_at and now - sampled_at <= 2
    previous, owner, chapter, sampled_at, actor = raw, hero, ch, now, current
    status = stable and "sampled" or "pending"
end

function M.attach(row)
    if previous then
        local age = os.time() - sampled_at
        local ok, current = pcall(R.entity.hero, local_only)
        if age < 0 or age > 1 or not ok or current ~= actor or chapter ~= row.chapter
            or row.party_run or row.hero_count ~= 1 or row.game_session_size ~= 1 then
            M.clear()
            status = "changed"
        end
    end
    row.inventory_probe_status = status
    row.inventory_probe = status == "sampled" and previous or nil
end

return M
