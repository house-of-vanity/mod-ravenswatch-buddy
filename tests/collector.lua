package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local function zero() return 0 end
local stats = {extra_mo_choice = 1, extra_skill_choice = -1, free_reroll = 0,
    reduce_all_dream_shard_prices = 0.1, reduce_sandman_dream_shard_prices = 0.2,
    dream_shard_costs_modifier = 0.9}
local playing = true
package.loaded.rsmm = {
    debug = {observe = zero}, on = zero, game = {get = zero, cached = zero},
    stat = {get = function(name) return stats[name] end, cached = zero},
    run = {playing = function() return playing end}, entity = {hero = function() return 1 end},
    hp = {get = zero, max = zero}, xp = {level = zero}, damage = {engine_totals = function() end},
    reroll = {get = zero}, shards = {get = zero},
}
local collector = require "collector"
collector.refresh_records()
local row = collector.sample()
for key, value in pairs(stats) do assert(row[key] == value, key) end
stats.free_reroll = 1
assert(collector.sample().free_reroll == 0)
collector.refresh_records()
assert(collector.sample().free_reroll == 1)
playing = false
collector.refresh_records()
assert(not collector.sample())
playing = true
assert(not collector.sample().extra_mo_choice)
