-- Diagnostic evidence only. A menu reference does not prove a visible slot.
local R = require "rsmm"
local M = {}
local known = {}
for _, id in ipairs(require "item_ids") do known[id] = true end
local actors = {"Child", "Man", "Woman", "Old_Man", "Old_Woman"}
for _, actor in ipairs(actors) do
    for i = 1, 4 do known["Refugee_Scenario_" .. actor .. "_" .. i] = true end
end

local function inspect(ptr, shop)
    if not R.debug or not R.debug.strings then return "unavailable" end
    local found = {}
    local fields = R.debug.strings(ptr, {max_off=shop and 0x170 or 0x148, max_len=128, log=false})
    for _, field in ipairs(fields) do
        local id = field.text:match("([%w_]+)%.entity%.ot$") or field.text
        if known[id] then found[#found+1] = field.off .. "=" .. id end
    end
    return #found > 0 and table.concat(found, ";") or "no_known_ids"
end

function M.sample(menu, ptr)
    if not ptr or ptr == 0 then return end
    local ok, result = pcall(inspect, ptr, menu.class == "SandmanMenu")
    menu.references = ok and result or "inspection_error"
end

-- A first frame can precede menu population. Reacquire the live menu once.
function M.refresh(menu)
    if menu.checked or not R.ui or not R.ui.open then return end
    for _, live in ipairs(R.ui.open() or {}) do
        if live.class == menu.class and live.ptr and live.ptr ~= 0 then
            menu.checked = true
            M.sample(menu, live.ptr)
            return
        end
    end
end

return M
