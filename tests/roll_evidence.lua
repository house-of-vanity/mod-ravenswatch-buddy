package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local enabled = false
local sdk = {}
package.loaded.rsmm = sdk
package.loaded.probe_guard = {ready=function() return enabled end}
local screens = require "screens"
local rolls = require "rolls"
local function open(flow, serial)
    screens.event("ui:open", {class="SelectionMenu", flow=flow}, serial)
end
local function sample(row)
    screens.attach(row)
    rolls.attach(row, screens.current())
    return row
end
local owners = "owner_resource|owner_resource|owner_resource"
local function item(stars, ids, labels, sources)
    return sample({item_menu=1, rerolls=stars, stock_probe=ids, stock_labels=labels,
        stock_sources=sources or owners})
end
open("chest", 1)
assert(not item(3, "A|B|C", "1|2|3").roll_index)
assert(item(3, "A|B|C", "1|2|3").roll_index == 1)
-- A single transient, partial or ambiguous sample cannot confirm a replacement.
assert(not item(3, "C|D|E", "3|4|5").roll_index)
assert(not item(3, "C|?|E", "3|4|5").roll_index)
assert(not item(3, "C|D|E", "3|4|5").roll_index)
assert(not item(3, "C|D|E", "3|4|5", "owner_resource|unknown|owner_resource").roll_index)
assert(not item(3, "A|B;C|D", "1|2|3").roll_index)
assert(not item(3, "A||D", "1|2|3").roll_index)
assert(item(3, "A|B|C", "1|2|3").roll_index == 1)
local function replace(stars, ids, labels, index, before)
    assert(not item(stars, ids, labels).roll_index)
    local row = item(stars, ids, labels)
    assert(row.roll_index == index)
    assert(row.roll_stars_before == before and row.roll_stars_after == stars)
    assert(item(stars, ids, labels).roll_index == index)
end
-- Stable order, repetitions, and instance changes all matter.
replace(3, "C|A|A", "3|1|6", 2, 3)
assert(not item(2).roll_index)
replace(2, "A|A|C", "1|6|3", 3, 3)
assert(not item(0).roll_index)
replace(0, "A|A|C", "7|8|9", 4, 2)
-- A covering menu invalidates the comparison across the interruption.
screens.event("ui:open", {class="InventoryMenu"}, 2)
screens.event("ui:close", {class="InventoryMenu"}, 3)
assert(not item(0, "A|B|C", "1|2|3").roll_index)
assert(item(0, "A|B|C", "1|2|3").roll_index == 1)
open("chest", 4)
assert(not item(nil, "A|B|C", "1|2|3").roll_index)
assert(item(nil, "A|B|C", "1|2|3").roll_index == 1)
replace(0, "A|B|D", "1|2|4", 2, nil)

open("talent", 5)
local function talent(stars)
    return sample({skill_menu=1, rerolls=stars, talent_count=2, hero_name="Pied Piper"})
end
local function tier(a, b)
    screens.tier(a, 0)
    screens.tier(b, 1)
end
tier("A", "B")
assert(not talent(1).roll_index)
assert(talent(1).roll_index == 1)
tier("C", "D")
assert(not talent(1).roll_index)
local free = talent(1)
assert(free.roll_index == 2 and free.roll_stars_before == 1 and free.roll_stars_after == 1)
assert(not talent(0).roll_index)
tier("E", "F")
assert(not talent(0).roll_index)
local paid = talent(0)
assert(paid.roll_index == 3 and paid.roll_stars_before == 1 and paid.roll_stars_after == 0)
screens.event("skill_selected", {}, 6)
assert(not talent(0).roll_index)

-- SDK diagnostics are independent of release advice and Star observations.
local menu = {class="SelectionMenu", kind="menu", ptr=0x20000, flow="chest"}
local active = {menu}
local value, reads = 1, 0
local name = "oe::dt::oCDtEntityCpntSelectionMenuUiController"
sdk.ui = {open=function() return active end}
sdk.rtti = {name=function() return name end}
sdk.ptr = {plausible=function(p) return p == menu.ptr end}
sdk.debug = {find_u32=function(base, target, opts)
    assert(base == menu.ptr + 0xf0 and opts.max_off == 8 and opts.log == false)
    reads = reads + 1
    -- +0xf0 is a decoy. Only +0xf4 is the candidate cost.
    local hits = {{off=0}}
    if value == target then hits[#hits + 1] = {off=4} end
    return hits
end}
open("chest", 7)
local function cost()
    return item(3, "A|B|C", "1|2|3").roll_cost_probe
end
assert(cost() == nil and cost() == nil and reads == 0)
enabled = true
if arg[1] == "--standard" then
    assert(not cost() and not cost() and reads == 0)
    return
end
assert(not cost() and cost() == 1)
value = 0
menu.ptr = 0x30000
assert(not cost() and cost() == 0)
value = 2
assert(not cost() and cost() == 2)
value = 10
assert(not cost() and not cost())
reads = 0
active = {menu, menu}
assert(not cost())
active = {menu, {kind="modal"}}
assert(not cost())
active = {menu}
menu.flow = "talent"
assert(not cost())
menu.flow = "chest"
name = "Not_oCDtEntityCpntSelectionMenuUiController"
assert(not cost() and reads == 0)
name = "oCDtEntityCpntSelectionMenuUiController"
sdk.debug.find_u32 = function() error("raw native access disabled") end
assert(not cost())
assert(item(3, "A|B|C", "1|2|3").roll_index == 1)
