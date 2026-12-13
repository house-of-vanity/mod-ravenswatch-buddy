-- Shop pools may include hidden or sold stock. Keep their results diagnostic.
local R = require "rsmm"
local inventory = require "inventory"
local runtime = require "runtime_items"
local M = {}
local diagnostics, progress
local last, report, attempts, labels, sources

function M.clear()
    diagnostics, progress = nil, nil
    last, report, attempts, labels, sources = nil, nil, 0, nil, nil
end

-- The e04d Sandman controller holds seven drop components. A chest may
-- instead own its SelectionMenu indirectly, so a missing link is normal.
local function probe(menu, shop)
    local entries, groups, seen = {}, {}, {}
    local keys, methods, details = {}, {}, {}
    local inspect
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
            ids[index + 1] = def
            return true
        end,
    })
    for _, row in ipairs(rows) do
        local ids = entries[row.holder]
        if ids and #ids == row.count and not seen[row.holder]
            and (not shop or row.off >= 0x138) then
            local names, tokens, origins = {}, {}, {}
            inspect = inspect or runtime.reader(inventory)
            local checks = {}
            for i, def in ipairs(ids) do
                local detail, id = inspect(def)
                checks[i] = detail
                local origin = "owner_resource"
                if not id then id, origin = inventory.prototype(def) end
                names[i], tokens[i], origins[i] = id or "?", inventory.label(def), origin
            end
            groups[#groups + 1] = table.concat(names, "|")
            keys[#keys + 1] = table.concat(tokens, "|")
            methods[#methods + 1] = table.concat(origins, "|")
            details[#details + 1] = table.concat(checks, "|")
            seen[row.holder] = true
        end
    end
    if #groups == 0 then return "no_drop_link" end
    return table.concat(groups, ";"), table.concat(keys, ";"), table.concat(methods, ";"), table.concat(details, ";")
end

local function key(serial, rerolls)
    return table.concat({serial, rerolls or -1}, "/")
end

function M.sample(screen, serial, rerolls, opening_ptr)
    local shop = screen == "SandmanMenu"
    local opening = opening_ptr and opening_ptr ~= 0
    -- The cached menu flag may lag the UI event while gameplay is paused.
    if not serial or (not shop and (screen ~= "SelectionMenu"
        or (not opening and R.game.cached("is_mos_menu_open") ~= 1))) then
        M.clear()
        return "menu_flag_off"
    end
    local current = key(serial, rerolls)
    if last ~= current then
        M.clear()
        last = current
    end
    if not R.ui or not R.ui.open or not R.debug or not R.debug.find_arrays
        or not R.rtti or not R.rtti.name then
        report = "unavailable"
        return report
    end
    if R.give.count() < 1 then
        report, labels, sources, diagnostics = "catalog_unavailable", nil, nil, nil
        return report
    end
    -- Catalog readiness can change between the game and publishing callbacks.
    -- Retry incomplete lookups without invalidating the current roll.
    local ready = inventory.progress()
    if ready ~= progress then attempts, progress = 0, ready end
    if attempts >= 3 then return report end
    local menus = opening and {{class = screen, ptr = opening_ptr}} or R.ui.open() or {}
    for _, menu in ipairs(menus) do
        if menu.class == screen and menu.ptr and menu.ptr ~= 0 then
            -- The first menu frame can precede population of the drop arrays.
            if report and report ~= "no_drop_link" and report ~= "catalog_unavailable"
                and not report:find("?", 1, true) then return report end
            attempts = attempts + 1
            local result, previous = nil, labels
            result, labels, sources, diagnostics = probe(menu.ptr, shop)
            if report ~= result or previous ~= labels then
                if diagnostics then R.log("[buddy] runtime items", serial, diagnostics) end
                R.log("[buddy] stock probe", screen, serial, result, labels or "-", sources or "-")
            end
            report = result
            return report
        end
    end
    M.clear()
    return "menu_missing"
end

function M.attach(snapshot)
    snapshot.stock_runtime = nil
    snapshot.stock_probe, snapshot.stock_labels, snapshot.stock_sources = nil, nil, nil
    if snapshot.selection_serial and last == key(snapshot.selection_serial, snapshot.rerolls)
        and (snapshot.selection_kind == "shop" or snapshot.selection_kind == "item_or_reward") then
        snapshot.stock_runtime = diagnostics
        snapshot.stock_probe, snapshot.stock_labels, snapshot.stock_sources = report, labels, sources
    end
end
return M
