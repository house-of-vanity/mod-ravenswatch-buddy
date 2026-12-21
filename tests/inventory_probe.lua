package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local build = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68"
local hero, array, claw, card = 0x100000, 0x200000, 0x300000, 0x400000
local base = hero + 0xdb0
local memory = {[base]=array, [base+8]=2, [base+12]=4, [array]=claw, [array+8]=card}
local types = {[hero]="oCDtEntityCpntHeroController"}
local ids = {}
local function put(p, id, n)
    types[p], types[p+0x1000] = "oCDtEntityCpntMagicalObject", "oCEntity"
    ids[p+0x1000], memory[p+8] = id, p+0x1000
    memory[p+0x2a8], memory[p+0x2050] = p+0x2000, n
end
put(claw, "Reduce_Primary_CD", 2)
put(card, "Damage_Power", 3)
local armed, reads, flushes, now = false, 0, 0, 10
local game = {is_in_main_menu=0, is_in_loading_screen=0, current_chapter=1, hero_count=1, game_session_size=1}
local current, fail, mutate = hero
os.time = function() return now end
package.loaded.engine_gen = {_va_build=build}
package.loaded.observers = {meta=function() return {sdk_grant=armed and "armed" or "restricted"} end}
package.loaded.rsmm = {
    game={cached=function(k) return game[k] end},
    run={playing=function() return true end},
    give={count=function() return 104 end},
    ptr={plausible=function(p) return p and p >= hero and p % 8 == 0 end},
    rtti={name=function(p) return types[p] end},
    entity={hero=function(opts) assert(opts.local_only); return current end},
    damage={
        _pflush=function()
            flushes = flushes + 1
            if mutate and flushes == 2 then memory[array] = card end
        end,
        _pread=function(p)
            reads = reads + 1
            if fail then error("failed read") end
            return memory[p]
        end,
    },
}
local probe = require "inventory_probe"
local row = {chapter=1, hero_count=1, game_session_size=1, grant_totals="Damage_Power=3"}
local function publish(status, expected)
    probe.attach(row)
    assert(row.inventory_probe_status == status, tostring(row.inventory_probe_status))
    assert(row.inventory_probe == expected, tostring(row.inventory_probe))
    assert(not row.active_items and not row.item_stacks and not row.inventory_status)
    assert(row.grant_totals == "Damage_Power=3")
end
local function sample(status, expected)
    flushes = 0
    probe.refresh(function(entity) return ids[entity] end)
    publish(status, expected)
end
sample("inactive")
armed = true
package.loaded.engine_gen._va_build = "other"
sample("build")
package.loaded.engine_gen._va_build = build
game.game_session_size = 2
sample("session")
game.game_session_size = 1
game.is_in_loading_screen = 1
sample("inactive")
game.is_in_loading_screen = 0
current = nil
sample("owner")
assert(reads == 0)
current = hero
sample("pending")
publish("pending")
sample("sampled", "Damage_Power=3|Reduce_Primary_CD=2")
memory[claw+0x2050] = 0
sample("pending")
sample("sampled", "Damage_Power=3|Reduce_Primary_CD=0")
memory[claw+0x2050] = 1234567
sample("pending")
sample("sampled", "Damage_Power=3|Reduce_Primary_CD=?")
now = now+3
publish("changed")
sample("pending")
current = card
publish("changed")
current = hero
sample("pending")
row.chapter = 2
publish("changed")
row.chapter = 1
mutate = true
sample("changed")
mutate = false
sample("duplicate")
memory[array] = claw
memory[base+8] = 105
sample("bounds")
memory[base+8] = 0
sample("empty")
memory[base+8] = 2
fail = true
sample("unreadable")
assert(flushes == 2)
fail = false
ids[card+0x1000] = nil
sample("resource")
types[card] = "unrelated"
sample("component")
put(card, "Damage_Power", 3)
sample("pending")
probe.clear()
publish(nil)
sample("pending")

-- After a verified return the SDK can still report the spent actor.
current = card
local function verified()
    probe.refresh(function(entity) return ids[entity] end, hero)
end
verified()
publish("pending")
verified()
publish("sampled", "Damage_Power=3|Reduce_Primary_CD=?")
current = hero
publish("changed")
