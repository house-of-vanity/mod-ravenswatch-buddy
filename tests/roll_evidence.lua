package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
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
