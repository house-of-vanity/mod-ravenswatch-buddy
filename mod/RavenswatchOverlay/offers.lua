-- Diagnostic only. Rolled pools may include unavailable or already sold stock.
local R = require "rsmm"
local inventory = require "inventory"
local M = {}
local last, report

function M.clear()
    last, report = nil, nil
end

-- The e04d Sandman controller holds seven drop components. A chest may
-- instead own its SelectionMenu indirectly, so a missing link is normal.
local function probe(menu, shop)
    local entries, groups, seen = {}, {}, {}
    local rows = R.debug.find_arrays(menu, {
        data_off = 0x230, count_off = 0x238,
        max_off = shop and 0x170 or 0x148, max_count = shop and 4 or 6,
        check_entry = function(def, holder, index)
            if not def or def == 0 then return false end
            if index == 0 then
                local class = R.rtti.name(holder)
                if not class or not class:match("oCDtEntityCpntMagicalObjectsDrop$") then return false end
                entries[holder] = {}
            end
            local ids = entries[holder]
            if not ids then return false end
            ids[index + 1] = inventory.definition(def) or "?"
            return true
        end,
    })
    for _, row in ipairs(rows) do
        local ids = entries[row.holder]
        if ids and #ids == row.count and not seen[row.holder]
            and (not shop or row.off >= 0x138) then
            groups[#groups + 1] = table.concat(ids, "|")
            seen[row.holder] = true
        end
    end
    if #groups == 0 then return "no_drop_link" end
    return table.concat(groups, ";")
end

function M.sample(screen, serial, rerolls)
    if not screen or not serial or not R.ui or not R.ui.open
        or not R.debug or not R.debug.find_arrays or not R.rtti or not R.rtti.name then return end
    local shop = screen == "SandmanMenu"
    if not shop and (screen ~= "SelectionMenu" or R.game.cached("is_mos_menu_open") ~= 1) then return end
    if R.give.count() < 1 then return end
    local key = table.concat({serial, rerolls or -1, inventory.progress()}, "/")
    if last == key then return end
    for _, menu in ipairs(R.ui.open() or {}) do
        if menu.class == screen and menu.ptr and menu.ptr ~= 0 then
            last = key
            report = probe(menu.ptr, shop)
            R.log("[buddy] stock probe", screen, serial, report)
            return
        end
    end
end

function M.attach(snapshot)
    snapshot.stock_probe = report
end
return M
