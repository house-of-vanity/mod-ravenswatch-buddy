-- Exercise menu discovery, runtime owner validation and publication together.
package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local names = {"Damage_Per_Vitality", "Dash_Crit_Chance", "Healing_Effect", "Reduce_All_DS_Price"}
local menu, holder, first = 100000, 200000, 300000
local cards, now = {1, 2, 3, 4}, 1
os.time = function() return now end
local function component(i) return first + i * 16 end
local function arrays(p, opts)
    local target, off, values
    if opts.data_off == 0x230 then
        target, off, values = holder, menu + 0x138 - p, {}
        for i, index in ipairs(cards) do values[i] = component(index) end
    else
        assert(opts.data_off == 0x190)
        target, off, values = p + 8, 8, {p}
    end
    if #values == 0 or #values > opts.max_count or off >= opts.max_off then return {} end
    for i, value in ipairs(values) do
        if not opts.check_entry(value, target, i - 1) then return {} end
    end
    return {{off=off, holder=target, count=#values}}
end
package.loaded.rsmm = {
    game = {cached = function() return 1 end}, log = function() end,
    ui = {open = function() return {{class="SelectionMenu", ptr=menu}} end},
    debug = {find_arrays=arrays, find_u32=function() return {} end},
    give = {
        count=function() return #names end, owned_count=function() return #names end,
        guid_at=function(i) return i, 0 end,
        owned=function()
            local i = 0
            return function()
                i = i + 1
                if i <= #names then return i - 1, i, 0, component(i) end
            end
        end,
    },
    rtti = {name=function(p)
        if p == holder then return "oCDtEntityCpntMagicalObjectsDrop" end
        if p % 16 == 8 then return "oCEntity" end
        return "oCDtEntityCpntMagicalObject"
    end},
}
package.loaded.inventory = {
    resource=function(p) return names[(p - first - 8) // 16] end,
    catalog_id=function() end, prototype=function() return nil, "unknown" end,
    label=tostring, progress=function() return "ready" end,
}
local offers = require "offers"
local function sample()
    now = now + 1
    offers.sample("SelectionMenu", 1, 0)
    local row = {selection_kind="item_or_reward", selection_serial=1, rerolls=0}
    offers.attach(row)
    return row.stock_probe, row.stock_sources
end
local ids, sources = sample()
assert(ids == table.concat(names, "|"))
assert(sources == "owner_resource|owner_resource|owner_resource|owner_resource")
cards = {4, 3, 2, 1}
assert(sample() == "Reduce_All_DS_Price|Healing_Effect|Dash_Crit_Chance|Damage_Per_Vitality")
cards = {}
for _ = 1, 4 do assert(sample() == "no_drop_link") end
now = now + 3
cards = {2, 1}
assert(sample() == "Dash_Crit_Chance|Damage_Per_Vitality")
cards = {1, 5}
assert(sample() == "Damage_Per_Vitality|?")

-- A paid roll can leave the old array in place across several snapshots.
local state = {}
local function publish(stars)
    now = now + 1
    offers.sample("SelectionMenu", 2, stars)
    local row = {selection_kind="item_or_reward", selection_serial=2, rerolls=stars}
    offers.attach(row, state)
    return row
end
cards = {1, 2, 3}
assert(publish(3).stock_probe)
assert(publish(2).stock_probe_status == "awaiting_reroll")
assert(not publish(2).stock_probe)
cards = {}
assert(not publish(2).stock_probe)
cards = {1, 2, 3}
assert(not publish(2).stock_probe)
cards = {3, 4, 1}
assert(publish(2).stock_probe == "Healing_Effect|Reduce_All_DS_Price|Damage_Per_Vitality")

-- Free roll with a repeated item, then a paid roll in the same menu.
cards = {3, 2, 4}
assert(publish(2).stock_probe == "Healing_Effect|Dash_Crit_Chance|Reduce_All_DS_Price")
assert(not publish(1).stock_probe)
cards = {1, 4, 2}
assert(publish(1).stock_probe == "Damage_Per_Vitality|Reduce_All_DS_Price|Dash_Crit_Chance")

-- A reopened Well drop can pause gameplay callbacks immediately after
-- the Star spend. Only the publisher ticks until the player picks.
local well = {}
local function paused(stars)
    local row = {selection_kind="item_or_reward", selection_screen="SelectionMenu",
        item_menu=1, selection_serial=64, rerolls=stars}
    offers.attach(row, well)
    return row
end
cards = {1,2,3}
offers.sample("SelectionMenu",64,1,menu)
assert(paused(1).stock_probe)
offers.sample("SelectionMenu",64,0)
assert(paused(0).stock_probe_status == "awaiting_reroll")
cards = {1,5,4}
assert(not paused(0).stock_probe)
cards = {4,2,1}
assert(not paused(0).stock_probe)
cards = {3,4,2}
assert(not paused(0).stock_probe)
local recovered = paused(0)
assert(recovered.stock_probe == "Healing_Effect|Reduce_All_DS_Price|Dash_Crit_Chance")
assert(recovered.stock_sources == "owner_resource|owner_resource|owner_resource")
assert(paused(0).stock_probe == recovered.stock_probe)

-- Paused chest: only the publisher ticks after a free roll. The next
-- gameplay callback may still see this set while charging for a paid roll.
local chest = {}
local function tick(stars)
    now = now + 1
    local row = {selection_kind="item_or_reward", selection_screen="SelectionMenu",
        item_menu=1, selection_serial=230, rerolls=stars}
    offers.attach(row, chest)
    return row
end
cards = {1,2,3}
offers.sample("SelectionMenu",230,4,menu)
assert(tick(4).stock_probe == "Damage_Per_Vitality|Dash_Crit_Chance|Healing_Effect")
cards = {4,2,1}
assert(not tick(4).stock_probe)
assert(tick(4).stock_probe == "Reduce_All_DS_Price|Dash_Crit_Chance|Damage_Per_Vitality")
offers.sample("SelectionMenu",230,3)
assert(not tick(3).stock_probe)
cards = {3,1,2}
assert(not tick(3).stock_probe)
assert(tick(3).stock_probe == "Healing_Effect|Damage_Per_Vitality|Dash_Crit_Chance")

-- Even if the paid roll sampled the previous set before the publisher
-- noticed the free roll, a later paused sample must still catch up.
cards = {4,2,1}
offers.sample("SelectionMenu",230,2)
tick(2)
cards = {2,3,4}
assert(not tick(2).stock_probe)
assert(tick(2).stock_probe == "Dash_Crit_Chance|Healing_Effect|Reduce_All_DS_Price")

-- The menu retains the last complete offer across probe resets.
local screens = require "screens"
names[5], names[6], names[7], names[8] = "Damage_Attack", "Damage_Power", "Damage_Special", "Reduce_Dash_CD"
local function replay_roll(size, spent)
    screens.reset()
    offers.clear()
    local serial = 2
    if size == 3 then screens.event("gameplay:WISHING_WELL_FILLED", {}, serial - 1) end
    screens.event("ui:open", {class="SelectionMenu"}, serial)
    local function frame(stars)
        now = now + 1
        local row = {rerolls=stars, item_menu=1, skill_menu=0}
        screens.attach(row)
        offers.attach(row, screens.current())
        return row
    end
    cards = {}
    for i = 1, size do cards[i] = i end
    offers.sample("SelectionMenu", serial, 2, menu)
    local original = table.concat(names, "|", 1, size)
    assert(frame(2).stock_probe == original)
    -- A free reroll may replace the holder while keeping all the same items.
    holder = holder + 16
    offers.sample("SelectionMenu", serial, 2)
    assert(frame(2).stock_probe == original)

    local balance = 2 - spent
    offers.sample("SelectionMenu", serial, balance)
    local pending = frame(balance)
    assert(not pending.stock_probe and pending.stock_probe_status == "awaiting_reroll")
    assert(not pending.stock_labels and not pending.stock_sources and not pending.stock_runtime)
    for i = 1, size do cards[i] = i + 4 end
    assert(not frame(balance).stock_probe)
    assert(frame(balance).stock_probe == table.concat(names, "|", 5, size + 4))
end
replay_roll(3, 1)
replay_roll(4, 1)
replay_roll(4, 2)
