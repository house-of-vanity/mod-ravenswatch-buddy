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

local function snapshot(data)
    local row = data or {}
    inventory.attach(row, {})
    return row
end

-- A loading sample may not have a chapter or the opening balances yet.
inventory.reset(true)
assert(snapshot().grant_history == "partial")
assert(snapshot({chapter=0}).grant_history == "first_chapter")
inventory.reset(true)
assert(snapshot({chapter=1, level=5}).grant_history == "partial")
local resumed = snapshot({chapter=1, level=5, shards=0})
assert(resumed.grant_history == "resumed" and resumed.resume_shards == 0)
inventory.reset(true)
assert(snapshot({chapter=1, item_registrations=1}).grant_history == "partial")
assert(snapshot({chapter=1, level=5, shards=0}).grant_history == "partial")

start()
grant(nil, 2, "Damage_Attack", 5, 1)
grant(nil, 1, "Damage_Attack", 65537, 257)
local row = snapshot({chapter=0, item_registrations=4, item_registrations_flagged=4})
assert(row.grant_calls == 3 and row.grant_unresolved == 0)
assert(row.grant_types == 2 and row.grant_copies == 4)
assert(row.grant_object_types == 1 and row.grant_object_copies == 3)
assert(row.registration_copy_delta == 0 and row.registration_type_delta == 2)
row = snapshot({chapter=1, item_registrations=6, item_registrations_flagged=6})
assert(row.chapter_registrations == 2 and row.registration_copy_delta == 0)
assert(row.registration_type_delta == 2 and row.grant_calls == 3)
inventory.invalidate()
grant(nil, 1, "not a catalog ID", 1, nil)
grant(nil, 1, "Damage_Attack", nil, 0)
row = snapshot({chapter=1, item_registrations=8})
assert(row.grant_history == "removal" and row.grant_calls == 5 and row.grant_unresolved == 2)
assert(row.grant_object_copies == 3 and not row.grant_4_resource)
inventory.reset(true)
assert(not snapshot({chapter=0}).registration_copy_delta)
grant(nil, 1, "Damage_Attack", -1, 0)
assert(snapshot().grant_history == "unresolved")
assert(snapshot().grant_totals == "" and snapshot().grant_unresolved == 1)

-- Rebuilding a pool with the same entry count must discard its old bindings.
local sdk = package.loaded.rsmm
local n, def = 1, 123
local id = require("item_ids")[1]
sdk.run = {playing = function() return true end}
sdk.give = {
    count = function() return n end,
    guid_at = function() return 7, 8, def end,
    find = function(name) if name == id then return 7, 8 end end,
}
inventory.refresh()
assert(inventory.definition(123) == id)
n = nil
inventory.refresh()
assert(not inventory.definition(123))
n, def = 1, 234
inventory.refresh()
assert(inventory.definition(234) == id and not inventory.definition(123))

inventory.reset(true)
package.loaded.runtime_items.owner_resource = function() return "object", nil, 1, "catalog_miss" end
grant(nil, 1, "New_Item", 1, 1)
assert(snapshot().catalog_miss and snapshot().grant_totals == "")
inventory.reset(true)
assert(not snapshot().catalog_miss)
