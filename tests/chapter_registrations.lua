package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local grant
package.loaded.rsmm = {
    debug = {observe = function(_, _, callback) grant = callback; return true end},
    entity = {hero = function() return 1 end}, log = function() end,
}
package.loaded.identity = {}
package.loaded.runtime_items = {owner_resource = function(id) return "object", id end}
package.loaded.screens = {current = function() end}
local inventory = require "inventory"
local function sample(chapter, calls, flagged, unknown)
    local row = {chapter=chapter, item_registrations=calls,
        item_registrations_flagged=flagged or calls, item_registrations_unknown=unknown or 0}
    inventory.attach(row, {})
    return row.chapter_registrations
end
local function start()
    inventory.reset(true)
    grant(nil, 1, "Damage_Attack", 2, 1)
    grant(nil, 1, "Power_Up_Critical_Chance", 1, 1)
    assert(not sample(0, 3))
end

start()
assert(sample(1, 5) == 2)
assert(sample(1, 5) == 2)
grant(nil, 1, "Damage_Attack", 2, 1)
assert(sample(1, 7) == 2)
assert(sample(2, 9) == 4)
for _, change in ipairs({{0,5}, {2,5}, {1,4}, {1,6}, {1,5,4}, {1,5,5,1}}) do
    start()
    assert(not sample(table.unpack(change)))
end
start()
assert(not sample(0, 4))
assert(not sample(1, 6))
start()
grant(nil, 1, "Damage_Attack", 1, 1)
assert(not sample(1, 6))
start()
inventory.invalidate()
assert(not sample(1, 5))
