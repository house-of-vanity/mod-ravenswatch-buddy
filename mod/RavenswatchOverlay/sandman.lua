-- Keep visible shop slots separate from the pool of possible replacements.
local R = require "rsmm"
local inventory = require "inventory"
local guard = require "probe_guard"
local M = {}
local pending, generation

local function active()
    local ptr
    for _, ui in ipairs(R.ui.open() or {}) do
        if ui.kind == "menu" and ui.class == "SandmanMenu" and not ptr then
            if not R.ptr.plausible(ui.ptr) then return end
            ptr = ui.ptr
        elseif ui.kind ~= "root" and ui.kind ~= "hud" then
            return
        end
    end
    return ptr
end

local function typed(ptr, class)
    return R.ptr.plausible(ptr) and R.rtti.name(ptr) == class
end

-- Check the back-reference without logging component addresses every tick.
local function resource(read, object)
    if not typed(object, "oCDtEntityCpntMagicalObject") then return end
    local owner = read(object + 8, 8)
    if not typed(owner, "oCEntity") then return end
    local member = false
    local valid = R.ptr.vector_valid(owner, 0x190, 0x198, {
        min = 1, max = 256,
        check_entry = function(component)
            if component == object then member = true end
            return R.ptr.plausible(component)
        end,
    })
    if valid and member then return inventory.resource(owner) end
end

-- RSMM's SandmanMenuUi_PopulateObjectSlots and MagicalObjectsDrop_RollChoices.
-- Pair the parallel arrays only within a single sample. Cross-check instance
-- identities where the item also has its own resolvable owner resource.
local function sample(read)
    local menu = active()
    if not typed(menu, "oCDtEntityCpntSandmanMenuUiController") then return nil, "menu" end
    local names, holders = {}, {}
    for i = 0, 6 do
        local drop = read(menu + 0x138 + 8*i, 8)
        if not typed(drop, "oCDtEntityCpntMagicalObjectsDrop") or holders[drop] then
            return nil, "drop"
        end
        holders[drop] = true
        local count = read(drop + 0x238, 4)
        if not count or count < 1 or count > 4 or read(drop + 0x258, 4) ~= count then
            return nil, "count"
        end
        local defs, items = read(drop + 0x230, 8), read(drop + 0x250, 8)
        if not R.ptr.plausible(defs) or not R.ptr.plausible(items) then return nil, "array" end
        for j = 0, count - 1 do
            local def, item = read(defs + 8*j, 8), read(items + 8*j, 8)
            if not R.ptr.plausible(item) then return nil, "entry" end
            local id = resource(read, def)
            if not id or (names[item] and names[item] ~= id) then return nil, "mapping" end
            names[item] = id
        end
    end
    local rows, seen, matches = {}, {}, 0
    for i = 0, 5 do
        local slot = menu + 0x170 + 0x20*i
        local viewer, sold = read(slot + 0x10, 8), read(slot, 1)
        if not typed(viewer, "oe::dt::MagicalObjectUiViewerEntityCpnt") or seen[viewer] then
            return nil, "viewer"
        end
        seen[viewer] = true
        if (sold ~= 0 and sold ~= 1) or sold ~= read(viewer + 0x5e1, 1) then
            return nil, "sold"
        end
        local item = read(viewer + 0xf0, 8)
        local id = names[item]
        if not id then return nil, "unbound" end
        local independent = resource(read, item)
        if independent and independent ~= id then return nil, "conflict" end
        if independent then matches = matches + 1 end
        rows[i+1] = id .. "=" .. sold
    end
    if active() ~= menu then return nil, "closed" end
    return table.concat(rows, "|"), "sampled", matches
end

local function probe()
    local ready, reason = guard.ready()
    if not ready then return nil, reason end
    local d = R.damage
    d._pflush()
    local success, slots, status, matches = pcall(sample, d._pread)
    d._pflush()
    if not success then return nil, "unreadable" end
    return slots, status, matches
end

function M.clear()
    pending, generation = nil, nil
end

function M.attach(row)
    row.shop_slots, row.shop_slots_status, row.shop_slots_matched = nil, nil, nil
    if row.selection_kind ~= "shop" or row.selection_screen ~= "SandmanMenu"
        or not row.selection_serial or row.selection_blocked then
        M.clear()
        return
    end
    local ok, slots, status, matches = pcall(probe)
    if not ok then slots, status = nil, "unreadable" end
    local current = table.concat({row.selection_serial, row.chapter or "-", row.shop_revision or row.shop_purchases or 0}, "/")
    if slots and (slots ~= pending or generation ~= current) then
        row.shop_slots_status = "pending"
    else
        row.shop_slots, row.shop_slots_status, row.shop_slots_matched = slots, status, matches
    end
    pending, generation = slots, current
end
return M
