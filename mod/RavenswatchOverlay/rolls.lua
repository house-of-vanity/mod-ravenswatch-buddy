-- Describe changes to a single open selection. This never changes the offer.
local probe = require "roll_probe"
local M = {}

local function slots(values, pattern)
    if not values then return end
    local count = 0
    for value in (values .. "|"):gmatch("([^|]*)|") do
        if not value:match(pattern) then return end
        count = count + 1
    end
    return count
end

local function item_set(row)
    if row.item_menu ~= 1 or row.skill_menu == 1 or row.stock_probe_error then return end
    local count = slots(row.stock_probe, "^[%w_]+$")
    if not count or count > 6 or slots(row.stock_sources, "^owner_resource$") ~= count
        or slots(row.stock_labels, "^%d+$") ~= count then return end
    -- Labels distinguish different instances of the same item. Never use a
    -- label alone as an identity: the game can reuse the underlying address.
    return row.stock_probe .. "/" .. row.stock_labels, count
end

local function talent_set(row)
    local count = row.candidate_count
    if row.skill_menu ~= 1 or row.item_menu == 1 or row.candidates_cached
        or row.talent_stage ~= "level_up" or not count or count < 2 or count > 6 then return end
    local cards = {}
    for i = 1, count do
        local name, tier = row["candidate_" .. i], row["candidate_tier_" .. i]
        if not name or not tier then return end
        cards[i] = name .. "=" .. tier
    end
    return table.concat(cards, "|"), count
end

function M.attach(row, menu)
    if not menu or menu.class ~= "SelectionMenu" or menu.serial ~= row.selection_serial then return end
    local kind = row.selection_kind
    local read = kind == "talent" and talent_set or kind == "item_or_reward" and item_set
    if not read or row.selection_blocked or row.shop == 1 then
        menu.roll = nil
        return
    end
    local key, count = read(row)
    local roll = menu.roll
    if not key then
        -- A paid roll can hide the offer for several ticks. Keep the last
        -- confirmed balance, but discard any half-observed replacement.
        if roll then roll.pending, roll.cost = nil, nil end
        return
    end
    if not roll or roll.kind ~= kind or roll.count ~= count then
        roll = {kind=kind, count=count, index=0}
        menu.roll = roll
    end
    local ok, cost = pcall(probe.cost, kind)
    if not ok then cost = nil end
    if roll.cost == cost and (key == roll.pending or (not roll.pending and key == roll.key)) then
        row.roll_cost_probe = cost
    end
    roll.cost = cost
    if key ~= roll.key then
        if key ~= roll.pending then
            roll.pending = key
            return
        end
        roll.key, roll.index = key, roll.index + 1
        roll.before, roll.after = roll.stars, row.rerolls
        roll.stars = row.rerolls
    end
    roll.pending = nil
    row.roll_index = roll.index
    if roll.index > 1 then
        row.roll_stars_before, row.roll_stars_after = roll.before, roll.after
    end
end

return M
