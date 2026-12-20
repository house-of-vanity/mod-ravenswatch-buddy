-- Compare the SDK's experimental runtime pool with the source catalog.
-- A parallel index is a hypothesis, never an item recommendation.
local R = require "rsmm"
local M = {}

local function class(p)
    local name = R.rtti.name(p)
    return name and name:match("([%w_]+)$") or "unknown"
end

local function references(p, target)
    local hits = R.debug.find_u32(p, target & 0xffffffff,
        {pairs_with = target >> 32, max_off = 4, log = false})
    return #hits == 1
end

local function pool()
    if not R.give.owned or not R.give.owned_count then return nil, "unavailable" end
    local n = R.give.owned_count()
    if not n or n < 1 or n > 256 then return nil, "invalid_count" end
    local rows = {}
    for i, lo, hi, ptr in R.give.owned() do
        if i ~= #rows or i >= n or not ptr or ptr == 0 then return nil, "invalid_row" end
        rows[#rows+1] = {ptr=ptr, lo=lo, hi=hi}
    end
    if #rows ~= n then return nil, "partial" end
    return rows
end

-- Resolve a component's owner only if its component list contains the offer.
local function owner(p, kind)
    if kind == "oCEntity" then return p end
    if not kind:find("EntityCpnt", 1, true) then return end
    local member = {}
    local rows = R.debug.find_arrays(p, {
        data_off=0x190, count_off=0x198, max_off=16, max_count=256,
        check_entry=function(component, entity)
            if component == p then member[entity] = true end
            return component and component ~= 0
        end,
    })
    for _, row in ipairs(rows) do
        if row.off == 8 and member[row.holder] and class(row.holder) == "oCEntity" then
            return row.holder
        end
    end
end

function M.owner_resource(p, inventory)
    if not p or p == 0 then return "unknown" end
    local kind = class(p)
    local entity = owner(p, kind)
    if not entity then return kind end
    local resource, method = inventory.resource(entity)
    return kind, resource, entity, method
end

local function inspect(p, rows, status, inventory)
    local kind, resource, entity = M.owner_resource(p, inventory)
    resource = resource or "?"
    local info = {kind, resource, status or tostring(#rows)}
    if not rows then return table.concat(info, "/") end
    local exact = 0
    for i, row in ipairs(rows) do
        local link
        if row.ptr == p then
            link = "same"
            exact = exact + 1
        elseif row.ptr == entity then link = "owner"
        elseif kind == "oCDtEntityCpntMagicalObjectData" and references(p + 0x68, row.ptr) then
            link = "object"
        elseif kind == "oCDtEntityCpntMagicalObject" and references(p + 0x280, row.ptr) then
            link = "data"
        end
        if link then
            local index = i - 1
            local source = inventory.catalog_id(R.give.guid_at(index))
            local guid = inventory.catalog_id(row.lo, row.hi)
            info[#info+1] = table.concat({link, index, class(row.ptr), source or "?", guid or "?"}, ":")
        end
    end
    local verified = kind == "oCDtEntityCpntMagicalObject" and exact == 1 and resource ~= "?"
    return table.concat(info, "/"), verified and resource or nil, verified and entity or nil
end

function M.reader(inventory)
    local ok, rows, status = pcall(pool)
    if not ok then rows, status = nil, "pool_error" end
    return function(p)
        local success, result, id, entity = pcall(inspect, p, rows, status, inventory)
        if not success then return "inspection_error" end
        return result, id, entity
    end
end
-- Only record aligned references. Neither kind proves slot visibility.
local function references_in_menu(menu, items, label, name)
    if not R.debug or not R.debug.find_u32 then return "unavailable" end
    local matches = {}
    for p in pairs(items) do
        local hits = R.debug.find_u32(menu, p & 0xffffffff,
            {pairs_with = p >> 32, max_off = 0x170, log = false})
        for _, hit in ipairs(hits) do
            if hit.off % 8 == 0 then
                matches[#matches + 1] = label .. "+" .. hit.off .. "=" .. name(p)
            end
        end
    end
    table.sort(matches)
    return #matches > 0 and table.concat(matches, ";") or "no_links"
end

function M.owner_refs(menu, owners)
    if not next(owners) then return "no_verified_owners" end
    local ok, result = pcall(references_in_menu, menu, owners, "owner", function(p) return owners[p] end)
    return ok and result or "inspection_error"
end

local function merchant(menu, inventory)
    local rows, status = pool()
    if not rows then return status end
    local items, names = {}, {}
    for _, row in ipairs(rows) do items[row.ptr] = true end
    local function name(p)
        if not names[p] then
            local _, id = inspect(p, rows, status, inventory)
            names[p] = id or "?"
        end
        return names[p]
    end
    return references_in_menu(menu, items, "slot", name)
end

function M.merchant(menu, inventory)
    local ok, result = pcall(merchant, menu, inventory)
    return ok and result or "inspection_error"
end

return M
