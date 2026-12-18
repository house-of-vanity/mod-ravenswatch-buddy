-- Shop pools may include hidden or sold stock. Keep their results diagnostic.
local R = require "rsmm"
local inventory = require "inventory"
local runtime = require "runtime_items"
local sandman = require "sandman"
local M = {}
local diagnostics, progress, watched, merchant
local checked, retry_at, owners, owner_refs, resample
local last, report, attempts, labels, sources

function M.clear()
    sandman.clear()
    checked, retry_at = nil, nil
    owners, owner_refs, resample = nil, nil, nil
    diagnostics, progress, watched, merchant = nil, nil, nil, nil
    last, report, attempts, labels, sources = nil, nil, 0, nil, nil
end

-- Check the live connections before reusing a roll. A free reroll can
-- replace or reorder the cards without changing the Stars of Fate balance.
local function unchanged(menu)
    if not watched then return true end
    -- The public array inspector logs each call. Limit checks on paused menus.
    local now = os.time()
    if checked == now then return true end
    checked = now
    for _, group in ipairs(watched) do
        local count = #group.ids
        local rows = R.debug.find_arrays(menu + group.off, {
            data_off = 0x230, count_off = 0x238, max_off = 8, max_count = count,
            check_entry = function(value, holder, i)
                return holder == group.holder and value == group.ids[i + 1]
            end,
        })
        if #rows ~= 1 or rows[1].count ~= count then return false end
    end
    return true
end

-- The e04d Sandman controller holds seven drop components. A chest may
-- instead own its SelectionMenu indirectly, so a missing link is normal.
local function probe(menu, shop, retry)
    local entries, groups, seen = {}, {}, {}
    local keys, methods, details = {}, {}, {}
    local inspect
    if shop then owners = {} end
    local links = {}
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
            if not inspect then
                if retry then
                    inspect = function(def) return runtime.owner_resource(def, inventory) end
                else
                    inspect = runtime.reader(inventory)
                end
            end
            local checks = {}
            for i, def in ipairs(ids) do
                local detail, id, entity = inspect(def)
                if shop and entity and id then owners[entity] = id end
                checks[i] = detail
                local origin = "owner_resource"
                if not id and retry then return nil end
                if not id then id, origin = inventory.prototype(def) end
                names[i], tokens[i], origins[i] = id or "?", inventory.label(def), origin
            end
            groups[#groups + 1] = table.concat(names, "|")
            keys[#keys + 1] = table.concat(tokens, "|")
            methods[#methods + 1] = table.concat(origins, "|")
            details[#details + 1] = table.concat(checks, "|")
            links[#links + 1] = {off = row.off, holder = row.holder, ids = ids}
            seen[row.holder] = true
        end
    end
    if retry then
        if #groups == 1 then return groups[1], keys[1], methods[1], details[1], links end
        return nil
    end
    watched = #links > 0 and links or nil
    if #groups == 0 then return "no_drop_link" end
    return table.concat(groups, ";"), table.concat(keys, ";"), table.concat(methods, ";"), table.concat(details, ";")
end

local function key(serial, rerolls)
    return table.concat({serial, rerolls or -1}, "/")
end

function M.sample(screen, serial, rerolls, opening_ptr)
    local shop, mirror = screen == "SandmanMenu", screen == "MagicMirrorMenu"
    local opening = opening_ptr and opening_ptr ~= 0
    -- The cached menu flag may lag the UI event while gameplay is paused.
    if not serial or (not shop and not mirror and (screen ~= "SelectionMenu"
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
    local menus = opening and {{class = screen, ptr = opening_ptr}} or R.ui.open() or {}
    for _, menu in ipairs(menus) do
        if menu.class == screen and menu.ptr and menu.ptr ~= 0 then
            if not shop and not mirror and not unchanged(menu.ptr) then
                M.clear()
                last, progress = current, ready
            end
            if (shop or mirror) and not merchant then
                merchant = runtime.merchant(menu.ptr, inventory)
                R.log("[buddy] merchant references", serial, merchant)
            end
            -- Compare the opening callback against the first populated UI tick.
            if shop and resample and not opening then
                owner_refs = runtime.owner_refs(menu.ptr, owners)
                resample = false
            end
            if attempts >= 3 then
                -- A free reroll can temporarily leave the menu with no holder.
                if shop or mirror or report ~= "no_drop_link" or os.time() < retry_at then
                    return report
                end
            end
            -- The first menu frame can precede population of the drop arrays.
            if report and report ~= "no_drop_link" and report ~= "catalog_unavailable"
                and not report:find("?", 1, true) then return report end
            attempts = attempts + 1
            local result, previous = nil, labels
            result, labels, sources, diagnostics = probe(menu.ptr, shop)
            if shop then
                owner_refs = runtime.owner_refs(menu.ptr, owners)
                resample = opening
                R.log("[buddy] shop owner references", serial, owner_refs)
            end
            if report ~= result or previous ~= labels then
                if diagnostics then R.log("[buddy] runtime items", serial, diagnostics) end
                R.log("[buddy] stock probe", screen, serial, result, labels or "-", sources or "-")
            end
            if result == "no_drop_link" then retry_at = os.time() + 3 end
            report = result
            return report
        end
    end
    M.clear()
    return "menu_missing"
end

-- Gameplay callbacks can stop while a selection is paused. Resolve only
-- typed owners from a freshly enumerated, unambiguous menu on publish.
local function retry_roll()
    local ptr
    for _, ui in ipairs(R.ui.open() or {}) do
        if ui.class == "SelectionMenu" then
            if ptr then return nil end
            ptr = ui.ptr
        elseif ui.kind == "modal" or ui.kind == "menu" then
            return nil
        end
    end
    if ptr and ptr ~= 0 then return probe(ptr, false, true) end
end

-- The star counter can update before the drop array. Keep the last complete
-- list on the menu itself so clearing the probe cache cannot erase it.
local function check_roll(row, menu)
    if not menu or row.selection_kind ~= "item_or_reward" then return end
    if row.rerolls and menu.stars and row.rerolls < menu.stars then
        menu.waiting, menu.retry_ids, menu.retries = true, nil, 0
    end
    menu.stars = row.rerolls or menu.stars
    local ids = row.stock_probe
    local function changed(value, origins)
        return value and origins and not value:find("[?;]") and value ~= menu.previous_ids
    end
    -- A paused free roll may only run the publisher. Recheck at most
    -- once a second unless confirming a change or recovering a paid roll.
    local now = os.time()
    local polling = menu.previous_ids and (menu.retry_ids or menu.last_check ~= now)
    local recovering = menu.waiting and menu.retries < 8
    if (polling or recovering) and not changed(ids, row.stock_sources)
        and row.selection_screen == "SelectionMenu" and row.item_menu == 1
        and row.skill_menu ~= 1 and not row.stock_probe_error and row.selection_serial then
        menu.last_check = now
        if recovering then menu.retries = menu.retries + 1 end
        local ok, fresh, tokens, origins, detail, links = pcall(retry_roll)
        if ok and changed(fresh, origins) and menu.previous_ids
            and select(2, fresh:gsub("|", "")) == select(2, menu.previous_ids:gsub("|", "")) then
            if menu.retry_ids == fresh then
                watched = links
                last, attempts, checked = key(row.selection_serial, row.rerolls), 0, nil
                report, labels, sources, diagnostics = fresh, tokens, origins, detail
                ids, row.stock_probe, row.stock_labels = fresh, fresh, tokens
                row.stock_sources, row.stock_runtime = origins, detail
                row.stock_probe_status = "sampled"
                R.log("[buddy] reroll recovered", row.selection_serial, fresh)
            end
            menu.retry_ids = fresh
        else
            menu.retry_ids = nil
        end
    end
    if changed(ids, row.stock_sources) then
        menu.previous_ids, menu.waiting, menu.retry_ids = ids, false, nil
        menu.last_check = now
    end
    if menu.waiting or menu.retry_ids then
        row.stock_probe, row.stock_labels, row.stock_sources, row.stock_runtime = nil, nil, nil, nil
        row.stock_probe_status = "awaiting_reroll"
    end
end

function M.attach(snapshot, menu)
    sandman.attach(snapshot)
    snapshot.shop_owner_refs = nil
    snapshot.stock_runtime, snapshot.merchant_refs = nil, nil
    snapshot.stock_probe, snapshot.stock_labels, snapshot.stock_sources = nil, nil, nil
    if snapshot.selection_serial and last == key(snapshot.selection_serial, snapshot.rerolls)
        and (snapshot.selection_kind == "shop" or snapshot.selection_kind == "mirror" or snapshot.selection_kind == "item_or_reward") then
        snapshot.shop_owner_refs = owner_refs
        snapshot.stock_runtime, snapshot.merchant_refs = diagnostics, merchant
        snapshot.stock_probe, snapshot.stock_labels, snapshot.stock_sources = report, labels, sources
    end
    check_roll(snapshot, menu)
end
return M
