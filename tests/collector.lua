package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local function zero() return 0 end
local scene = {hero_count = 1, deathdoor_hero_count = 0, perma_death_hero_count = 0,
    current_map_id = 12, random_seed = -44, dream_shard_costs_modifier = 0.9,
    last_map_hourglass_time_ratio = 0.25}
local resolved = {}
local stats = { status_shield = 1, extra_mo_choice = 1, extra_skill_choice = -1, free_reroll = 0,
    reduce_all_dream_shard_prices = 0.1, reduce_sandman_dream_shard_prices = 0.2,
    crit_chance_secondary = 0.4, attack_power_basic = 0.2,
    crit_chance_primary = 0, cooldown_reduction_dash = 0.8, life_on_hit_ultimate = 1}
local playing = true
local register, handlers = nil, {}
package.loaded.rsmm = {
    log = function() end,
    debug = {observe = function(_, _, cb) register = cb; return true end},
    on = function(name, cb) handlers[name] = cb end, game = {
        get = function(k) resolved[k] = true; return scene[k] end,
        cached = function(k) return resolved[k] and scene[k] end,
    },
    stat = {get = function(name) assert(scene[name] == nil); return stats[name] end, cached = zero},
    run = {playing = function() return playing end}, entity = {hero = function() return 1 end},
    hp = {get = zero, max = zero}, xp = {level = zero}, damage = {engine_totals = function() end},
    reroll = {get = zero}, shards = {get = zero},
}
local collector = require "collector"
local observers = require "observers"
assert(observers.meta().sdk_registration == "armed")
collector.refresh_records()
local row = collector.sample()
for key, value in pairs(stats) do assert(row[key] == value, key) end
for k, v in pairs(scene) do assert(row[k] == v, k) end
for _, n in ipairs({0, -1, 1.5, 5}) do
    scene.hero_count = n
    row = collector.sample()
    assert(not row.hero_count and not row.deathdoor_hero_count)
end
scene.hero_count, scene.deathdoor_hero_count, scene.perma_death_hero_count = 2, 1, 3
local entity = package.loaded.rsmm.entity
local owned = entity.hero
entity.hero = function(opts) if not opts then return 1 end end
collector.refresh_records()
assert(not collector.sample())
register(nil, 1, 55, 1)
entity.hero = owned
assert(not collector.sample())
collector.refresh_records()
row = collector.sample()
assert(row.hero_count == 2 and row.deathdoor_hero_count == 1 and not row.perma_death_hero_count)
stats.free_reroll = 1
assert(collector.sample().free_reroll == 0)
collector.refresh_records()
assert(collector.sample().free_reroll == 1)
playing = false
collector.refresh_records()
assert(not collector.sample())
playing = true
assert(not collector.sample())
scene.hero_count = 1
assert(not collector.sample().extra_mo_choice)

register(nil, 2, 55, 1)
register(nil, 1, 66, 0)
register(nil, 1, 77, 257)
register(nil, 1, 88, nil)
row = collector.sample()
assert(not row.item_count and row.item_registrations == 3)
assert(row.item_registrations_flagged == 1 and row.item_registrations_unknown == 1)
handlers["run:start"]()
assert(not collector.sample().item_registrations)
scene.gamemodifier_night_only = 1
collector.refresh_records()
assert(collector.sample().run_modifiers == "NightOnly")
handlers["run:end"]()
assert(not collector.sample().run_modifiers)
scene.gamemodifier_night_only = nil

package.loaded.rsmm.stat.keys = {crit_chance_secondary=true, cooldown_reduction_secondary=true}
stats.cooldown_reduction_secondary = 0.75
collector.refresh_records()
row = collector.sample()
assert(row.crit_chance_secondary == 0.4 and not row.attack_power_basic)
assert(row.special_cooldown_multiplier == 0.75 and not row.cooldown_reduction_secondary)

package.loaded.rsmm.game.cached = function(key)
    if key == "current_chapter" then return 3 end
    if key == "game_difficulty" then return 2 end
    if key == "play_time" then return 42.375 end
    if key == "is_in_pause" then return 1 end
    return 0
end
row = collector.sample()
assert(row.chapter == 3 and row.game_difficulty == 2)
assert(row.play_ms == 42375 and row.paused == 1)
package.loaded.rsmm.game.cached = function() return nil end
assert(collector.sample().play_ms == nil)

-- A restricted loader can reject debug calls even though the functions exist.
local sdk = package.loaded.rsmm
sdk.game.cached = zero
for status, debug_api in pairs({
    restricted = {observe = function()
        error("raw native access disabled (set RSMM_ALLOW_RAW_NATIVE=1 to opt in)")
    end},
    unavailable = {observe = function() return false end},
    error = {observe = function() error("internal details") end},
    unsupported = false,
}) do
    sdk.debug = debug_api
    package.loaded.collector = nil
    local restricted = require "collector"
    assert(observers.meta().sdk_registration == status)
    restricted.refresh_records()
    local sample = restricted.sample()
    assert(sample.level == 0 and sample.crit_chance_secondary == 0.4)
    assert(sample.item_registrations == nil)
end

sdk.stat.keys.status_shield = {key=0x173fcd75, kind="int"}
stats.status_shield = 1112014848
sdk.entity.value = function(key) assert(key == 0x173fcd75); return 50 end
collector.refresh_records()
row = collector.sample()
assert(row.status_shield == 1112014848 and row.shield_amount == 50)
sdk.stat.keys.status_shield.kind, stats.status_shield = "f32", 0.6
collector.refresh_records()
assert(collector.sample().shield_amount == 0.6)

-- A projectile replaces the SDK handle but never owns the hero's inventory.
local owner = require "inventory_owner"
local current, maximum = 100, 160
sdk.entity.hero = function() return current end
sdk.hp.max = function() return maximum end
sdk.game.cached = function(key) return scene[key] end
scene.hero_count, scene.game_session_size, scene.current_chapter = 1, 1, 1
scene.is_in_loading_screen, scene.is_in_main_menu = 0, 0
owner.confirm(current)
current, maximum = 200, nil
register(nil, 100, 1, 1)
register(nil, 200, 2, 1)
register(nil, 300, 3, 1)
assert(collector.sample().item_registrations == 1)
current, maximum = 100, 160
assert(collector.sample().item_registrations == 1)
current, maximum = 200, nil
scene.current_chapter = 2
assert(not owner.matches(100))
scene.current_chapter = 1
assert(not owner.matches(100))
for _, key in ipairs({"hero_count","game_session_size","is_in_loading_screen","is_in_main_menu"}) do
    current = 100
    owner.confirm(100)
    current = 200
    scene[key] = scene[key] + 1
    assert(not owner.matches(100))
    scene[key] = scene[key] - 1
end
current = 100
owner.confirm(100)
current, maximum = 200, 100
assert(not owner.matches(100))

-- Scene values must independently agree with a live hero before a switch.
sdk.game.keys = {reroll_count=true, current_dream_shards_count=true, game_session_size=true}
local stars, shards = 0, 0
sdk.reroll.get = function() return stars end
sdk.shards.get = function() return shards end
current, maximum = 100, 160
owner.confirm(current)
scene.reroll_count, scene.current_dream_shards_count = 0, 0
collector.refresh_records()
assert(resolved.reroll_count and resolved.current_dream_shards_count)
assert(collector.sample().shards == 0)
current, maximum, stars = 200, nil, -24874
assert(not collector.rerolls() and not collector.sample().shards)
current, maximum, stars, shards = 100, 160, 3, 573
scene.reroll_count, scene.current_dream_shards_count = 3, 574
row = collector.sample()
assert(row.shards == 573 and not row.scene_shards)
current, maximum, stars = 200, nil, 19502
assert(collector.rerolls() == 3 and not collector.sample().shards)
current, maximum, stars = 100, 160, 3
scene.current_dream_shards_count = 573
collector.sample()
owner.confirm(current)
current, maximum = 200, nil
scene.reroll_count, scene.current_dream_shards_count = 0, 450
row = collector.sample()
assert(row.rerolls == 0 and row.scene_rerolls == 0 and collector.rerolls() == 0)
assert(row.shards == 450 and row.scene_shards == 450)
scene.reroll_count, scene.current_dream_shards_count = 19502, -1
assert(not collector.rerolls() and not collector.sample().shards)
scene.current_chapter, scene.reroll_count = 2, 1
assert(not collector.rerolls() and not collector.sample().scene_shards)
current, maximum, shards = 100, 160, 45.25
assert(collector.sample().shards == 45.25)

-- The SDK may keep Kintaro after the swap back, even for later purchases.
scene.current_chapter, scene.is_connected_to_session = 2, 0
scene.current_dream_shards_count, shards, maximum = 1388, 1388, 400
owner.confirm(current,true)
assert(collector.sample().shards == 1388)
current = 301
assert(collector.sample().scene_shards == 1388)
scene.game_session_size = 0
owner.returned()
assert(not collector.sample())
scene.game_session_size, scene.current_dream_shards_count = 1, 1238
register(nil, 100, 4, 1)
register(nil, 301, 5, 1)
row = collector.sample()
assert(owner.form(100) == false and row.scene_shards == 1238 and row.shards == 1238)
assert(row.item_registrations == 2)
