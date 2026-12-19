local R = require "rsmm"
local guard = require "probe_guard"

-- On e04d only the ordinary cost (1) has been verified. This is diagnostic:
-- never infer a Star payment, a free roll or a locked chest from this field.
local function probe(kind)
    if not guard.ready() or not R.debug or not R.debug.find_u32 then return end
    local ptr
    for _, ui in ipairs(R.ui.open() or {}) do
        if ui.class == "SelectionMenu" then
            if ptr or not R.ptr.plausible(ui.ptr) then return end
            if ui.flow == "talent" and kind ~= "talent" or ui.flow == "chest" and kind ~= "item_or_reward" then return end
            ptr = ui.ptr
        elseif ui.kind == "menu" or ui.kind == "modal" or ui.kind == "loading" then
            return
        end
    end
    if not ptr then return end
    local name = R.rtti.name(ptr)
    if not name or name:match("([^:]+)$") ~= "oCDtEntityCpntSelectionMenuUiController" then return end

    -- find_u32 rejects unaligned bases. Inspect +0xf4 from aligned +0xf0.
    local value
    for cost = 0, 2 do
        for _, hit in ipairs(R.debug.find_u32(ptr + 0xf0, cost, {max_off=8, log=false})) do
            if hit.off == 4 then
                if value then return end
                value = cost
            end
        end
    end
    return value
end

return { cost = probe }
