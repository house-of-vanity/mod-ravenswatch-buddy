-- Read-only observations from build 26864515. Never call engine functions with these addresses.
local R = require "rsmm"
local I = R._internal
local M = {}
local build = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68"
local ok, enabled = pcall(function()
    return I and I.exe_sha256 and I.va_trusted and I.read_u64 and I.read_u32
    and I.read_cstr and R.ptr and I.exe_sha256() == build and I.va_trusted()
end)
local known = {}
for _, id in ipairs(require "item_ids") do known[id] = true end

local function pointer(base, offset)
    if not R.ptr.plausible(base) then return nil end
    local p = I.read_u64(base + offset)
    if R.ptr.plausible(p) then return p end
end

local function vector(hero, offset, limit)
    if not R.ptr.vector_valid(hero, offset, offset + 8, { min = 1, max = limit }) then return end
    local count, capacity = I.read_u32(hero + offset + 8), I.read_u32(hero + offset + 12)
    if not count or count < 1 or count > limit or not capacity or count > capacity then return end
    return pointer(hero, offset), count
end

local function items(hero)
    -- Distinct active definitions, not stack sizes or the global R.give pool.
    local data, count = vector(hero, 0xdb0, 104)
    if not data then return end
    local result = {}
    for i = 0, count - 1 do
        local holder = pointer(data, i * 8)
        local definition = pointer(pointer(holder, 8), 0x28)
        local name = pointer(definition, 8)
        local id = name and I.read_cstr(name, 96)
        if not known[id] then return end
        result[#result + 1] = id
    end
    if pointer(hero, 0xdb0) == data and I.read_u32(hero + 0xdb8) == count then
        return table.concat(result, "|")
    end
end

local function offers(hero, controllers)
    local data, count = vector(hero, 0x1380, 6)
    if not data or count < 2 then return end
    local seen, result = {}, {}
    for i = 0, count - 1 do
        local c = pointer(data, i * 8)
        local talent = controllers[c]
        if not talent or not talent.name or talent.held or seen[c] then return end
        if pointer(c, 0x78) ~= hero then return end
        local tier_ptr = pointer(c, 0x68)
        local tier = tier_ptr and I.read_u32(tier_ptr)
        if not tier or tier > 4 then return end
        seen[c] = true
        result["offer_" .. (i + 1)] = talent.name
        result["offer_tier_" .. (i + 1)] = tier
    end
    if pointer(hero, 0x1380) ~= data or I.read_u32(hero + 0x1388) ~= count then return end
    for i = 0, count - 1 do
        local c = pointer(data, i * 8)
        if not controllers[c] or controllers[c].name ~= result["offer_" .. (i + 1)] then return end
    end
    result.offer_count = count
    return result
end

function M.attach(snapshot, controllers, captured)
    if not ok or not enabled then return end
    local hero = R.entity.hero()
    if not hero or hero ~= captured then return end
    snapshot.active_items = items(hero)
    if snapshot.skill_menu ~= 1 then return end
    local pair = offers(hero, controllers)
    if pair then
        for key, value in pairs(pair) do snapshot[key] = value end
    end
end

return M
