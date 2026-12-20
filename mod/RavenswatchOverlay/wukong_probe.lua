-- RSMM talent_grant.lua, e04d. Only read the original solo roster on the game thread.
local R = require "rsmm"
local guard = require "probe_guard"
local M = {}

local function read_owner(owner, known)
    local read = R.damage._pread
    R.damage._pflush()
    if not R.entity._is_local(owner) or not R.entity._is_hero_object(owner) then return end
    local entity = read(owner + 8, 8)
    if not R.ptr.plausible(entity) then return end
    local name = R.interact.name(entity)
    if type(name) ~= "string" or not name:match("Hero_SunWukong[%w_]*%.entity%.ot$")
        and not name:match("^Hero_SunWukong[%w_]*$") then return end
    local held, seen = {}, {}
    for i = 0, 9 do
        local ptr = read(owner + 0x1020 + i * 0x20, 8)
        if ptr ~= 0 then
            local talent = known[ptr]
            if not talent or not talent.name or seen[ptr] or not R.ptr.has_vtable(ptr)
                or read(ptr + 8, 8) ~= entity or read(ptr + 0x78, 8) ~= owner then return end
            local value = read(ptr + 0x68, 8)
            if not R.ptr.plausible(value) then return end
            local tier = read(value, 4)
            if not tier or tier < 0 or tier > 4 then return end
            seen[ptr] = true
            held[#held + 1] = {ptr=ptr, tier=tier, name=talent.name, held=true}
        end
    end
    return held
end

function M.refresh(owner, known)
    if not guard.ready() then return end
    local ok, first = pcall(read_owner, owner, known)
    if not ok or not first then return end
    local stable, second = pcall(read_owner, owner, known)
    if not stable or not second or #second ~= #first then return end
    for i, t in ipairs(first) do
        if t.ptr ~= second[i].ptr or t.tier ~= second[i].tier then return end
    end
    return first
end

return M
