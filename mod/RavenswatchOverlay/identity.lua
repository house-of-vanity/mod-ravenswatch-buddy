-- Diagnostic only. Return catalog names and match methods, never raw addresses.
local R = require "rsmm"
local M = {}

local function matches(obj, value, limit)
    return R.debug.find_u32(obj, value & 0xffffffff,
        {pairs_with = value >> 32, max_off = limit, log = false})
end

local function inspect(def, definitions, names, known)
    local found, source
    local function match(id, method)
        if found and found ~= id then source = "ambiguous"
        elseif not found then found, source = id, method end
    end
    if R.debug.find_u32 then
        for ptr, key in pairs(definitions) do
            local id = names[key]
            if id then
                -- Compare the entire catalog reference, including its high bits.
                for _, hit in ipairs(matches(def, ptr, 0x98)) do
                    if hit.off % 8 == 0 then match(id, "source+" .. hit.off) end
                end
                local lo, hi = key:match("^(0x%x+):(0x%x+)$")
                lo, hi = tonumber(lo), tonumber(hi)
                if lo and hi and lo ~= 0 and hi ~= 0 then
                    for _, hit in ipairs(matches(def, lo, 0x90)) do
                        if hit.off % 8 == 0 and #matches(def + hit.off + 8, hi, 4) == 1 then
                            match(id, "guid+" .. hit.off)
                        end
                    end
                end
            end
        end
    end
    if not found then return M.resource(def, known) end
    if source == "ambiguous" then return nil, source end
    return found, source
end

-- Ignore loose text guesses. Require a typed resource and an exact catalog ID.
function M.resource(def, known)
    if not R.interact or not R.interact.name then return end
    local text, off, hits = R.interact.name(def)
    local hit = hits and hits[1]
    if hit and hit.via and hit.text == text and off and off < 0x100 then
        local stem = text:match("([%w_]+)%.entity%.ot$") or text
        local id = known[stem:lower()]
        if id then return id, "resource+" .. off end
        if off == 0x28 and text:match("[%w_]+%.entity%.ot$") then return nil, "catalog_miss" end
    end
end

function M.lookup(...)
    local success, id, method = pcall(inspect, ...)
    if not success then return nil, "lookup_error" end
    return id, method
end

return M
