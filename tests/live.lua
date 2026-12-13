package.path = "experiments/?.lua;mod/RavenswatchOverlay/?.lua;" .. package.path
local hero, data, inventory = 100000, 110000, 120000
local mem = {
    [hero + 0x1380] = data, [hero + 0x1388] = 2, [hero + 0x138c] = 8,
    [hero + 0xdb0] = inventory, [hero + 0xdb8] = 1, [hero + 0xdbc] = 8,
    [inventory] = 130000, [130008] = 140000, [140040] = 150000, [150008] = 160000,
    [160000] = "Reduce_Secondary_CD",
}
local function read(p) return mem[p] end
local function plausible(p) return p and p >= 65536 end
local build = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68"
package.loaded.rsmm = {
    entity = { hero = function() return hero end },
    ptr = { plausible = plausible, vector_valid = function() return true end },
    _internal = { exe_sha256 = function() return build end, va_trusted = function() return true end,
        read_u32 = read, read_u64 = read, read_cstr = read },
}
local live = require "live"
local controllers = {}
local function put(slot, name, tier)
    local c = 200000 + 1000 * slot
    mem[data + slot * 8] = c
    mem[c + 0x78], mem[c + 0x68], mem[c + 0x100] = hero, c + 0x100, tier
    controllers[c] = { name = name }
end
local function sample(open)
    local row = { skill_menu = open }
    live.attach(row, controllers, hero)
    return row
end
put(0, "Basic Big Shots", 0)
put(1, "Trait Pets Within Special", 0)
assert(sample(1).offer_1 == "Basic Big Shots")
assert(sample(1).active_items == "Reduce_Secondary_CD")
put(0, "Secondary Explosive Zone", 1)
put(1, "Defensive Deals Damage", 0)
assert(sample(1).offer_1 == "Secondary Explosive Zone" and sample(1).offer_tier_1 == 1)
assert(not sample(0).offer_1)
mem[160000] = "unknown"
assert(not sample(1).active_items)
mem[data + 8] = mem[data]
assert(not sample(1).offer_1)
mem[hero + 0x1388] = 1000
assert(not sample(1).offer_count)
mem[hero + 0x1388] = 2
put(1, "Defensive Deals Damage", 0)
controllers[mem[data]].held = true
assert(not sample(1).offer_count)
controllers[mem[data]].held = false
build = "another-build"
live = dofile("experiments/live.lua")
assert(not sample(1).offer_count)
