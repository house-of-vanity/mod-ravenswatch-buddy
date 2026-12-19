package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local values = {dream_shard_costs_modifier=1, gamemodifier_more_experience=0,
    gamemodifier_no_boss_timer=0, gamemodifier_less_day_night_half_cycle=0}
local function read(k) return values[k] end
local game = {get=read}
package.loaded.rsmm = {game=game}
local modifiers = require "modifiers"
assert(modifiers.read() == nil)
values.gamemodifier_no_boss_timer = 1
values[0x0c1d13d8] = 1
assert(modifiers.read() == "NoBossTimer")
game.get_key = function() error("unavailable") end
assert(modifiers.read() == "NoBossTimer")
game.get_key = read
values.gamemodifier_no_minimap = 1
assert(modifiers.read() == "NoBossTimer|OneFreeReroll|NoMinimap")
values = {dream_shard_costs_modifier=2, gamemodifier_more_experience=0.5,
    gamemodifier_less_day_night_half_cycle=2}
assert(modifiers.read() == "MoreExperience|HigherPrices|OneLessDayNightCycle")
values = {}
assert(modifiers.read() == nil)
