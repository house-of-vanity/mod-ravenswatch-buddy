package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local handlers, hit = {}
local second = 1
os.time = function() return second end
local R = {
    on = function(name, cb) handlers[name] = cb end,
    damage = {enable = function() return true end, on = function(cb) hit = cb end},
}
package.loaded.rsmm = R
local combat = require "combat"
local function sample()
    local row = {}
    combat.attach(row)
    return row
end
assert(not sample().combat_run)
handlers["run:start"]()
hit{kind="dealt", is_local=false, damage_kind="attack", amount=100, is_enemy=true}
hit{kind="taken", is_local=true, damage_kind="attack", amount=20}
hit{kind="dealt", is_local=true, damage_kind="attack", amount=0/0}
hit{kind="dealt", is_local=true, damage_kind="power", amount=50, is_enemy=true}
hit{kind="dealt", is_local=true, damage_kind="power", amount=1, is_enemy=false}
hit{kind="dealt", is_local=true, damage_kind="power", amount=10}
hit{kind="dealt", is_local=true, damage_kind="new", amount=4, is_enemy=true}
local row = sample()
assert(row.combat_run == 1 and not row.dealt_attack)
assert(row.dealt_power == 61 and row.enemy_damage_power == 50 and row.enemy_hits_power == 1)
assert(row.scenery_damage == 1 and row.unknown_target_damage == 10 and row.enemy_damage_other == 4)
assert(row.recent_damage_power == 50 and row.recent_burst_power == 50)
for i = 1, 99 do
    second = 1 + i // 10
    hit{kind="dealt", is_local=true, damage_kind="special", amount=3, is_enemy=true}
end
row = sample()
assert(row.enemy_damage_power == 50 and not row.recent_damage_power)
assert(row.recent_burst_special == 30)
assert(row.recent_hits_special == 99 and row.recent_hits_other == 1)
second = 20
hit{kind="dealt", is_local=true, damage_kind="special", amount=60, is_enemy=true}
row = sample()
assert(not row.recent_hits_other and row.recent_burst_special == 60 and row.recent_damage_special == 357)
assert(sample().recent_hits_special == 100)
handlers["run:end"]()
assert(not sample().combat_run)
handlers["run:start"]()
assert(sample().combat_run == 2 and not sample().dealt_power and not sample().recent_damage_special)
for i = 1, 10 do
    second = 30 + i
    for _ = 1, 3 do
        hit{kind="dealt", is_local=true, damage_kind="attack", amount=10, is_enemy=true}
    end
end
second = 95
hit{kind="dealt", is_local=true, damage_kind="power", amount=10, is_enemy=true}
row = sample()
assert(row.recent_attack_seconds == 10 and row.recent_enemy_seconds == 11)
assert(row.recent_hits_attack == 30)
for _ = 1, 100 do
    hit{kind="dealt", is_local=true, damage_kind="special", amount=10, is_enemy=true}
end
assert(not sample().recent_attack_seconds)
R.damage.enable = function() error("unavailable") end
package.loaded.combat = nil
assert(require("combat").attach({}) == nil)
handlers["run:start"]()
hit{kind="dealt", slot=2, label="Private tag", is_local=false, damage_kind="attack", amount=10, is_enemy=true}
hit{kind="dealt", slot=2, label="Ally", is_local=false, damage_kind="attack", amount=6, is_enemy=false}
row=sample()
assert(row.party_1_label=="Ally 1" and row.party_1_slot==2 and row.party_1_enemy_damage_attack==10)
assert(row.party_1_dealt_attack==16 and not row.dealt_attack and not row.party_2_label)
handlers["run:end"]()
handlers["run:start"]()
assert(not sample().party_1_label)
hit{kind="dealt", is_local=true, damage_kind="attack", amount=99, is_enemy=true}
hit{kind="dealt", is_local=true, damage_kind="attack", amount=10, is_enemy=false}
handlers["run:end"]()
local result = {}
combat.result(result)
assert(result.final_damage_attack==99 and result.final_damage_dash==0)
handlers["run:start"]()
local fresh = {}
combat.result(fresh)
assert(fresh.final_run~=result.final_run and fresh.final_damage_attack==0)

-- SDK 69 ignores the options table. Newer versions honor it.
local options
R.damage.enable = function() return true end
R.damage.on = function(cb, opts) hit, options = cb, opts end
package.loaded.combat = nil
combat = require "combat"
assert(options.discarded)
handlers["run:start"]()
for _, source in ipairs({"local", "net", "hero-stats", "hero-stats"}) do
    hit{kind="taken", source=source, is_local=true, amount=12.5}
end
for _, kind in ipairs({"taken", "discarded"}) do
    hit{kind=kind, source="hero-stats", is_local=false, slot=2, amount=91}
    hit{kind=kind, source="hero-stats", amount=91}
    hit{kind=kind, source="hero-stats", is_local=true, amount=math.huge}
end
hit{kind="discarded", source="hero-stats", is_local=true, amount=8, damage_kind="power", killed=true, is_enemy=true}
hit{kind="dealt", is_local=false, slot=2, damage_kind="power", amount=6, killed=true, is_enemy=true}
row = sample()
assert(row.damage_taken == 25 and row.hits_taken == 2)
assert(row.discarded_hits == 1 and row.discarded_damage == 8)
assert(not row.dealt_power and not row.recent_damage_power and not row.enemy_kills_power)
assert(row.party_1_enemy_damage_power == 6)
for _, target in ipairs({{}, {enemy=false}, {enemy=true}}) do
    hit{kind="dealt", is_local=true, damage_kind="attack", amount=2, killed=true, is_enemy=target.enemy}
end
hit{kind="dealt", is_local=true, damage_kind="power", amount=4, killed=false, is_enemy=true}
hit{kind="dealt", is_local=true, damage_kind="dash", amount=2, is_enemy=true}
row = {}
combat.attach(row, {best=4})
assert(row.enemy_kills_attack == 1 and row.enemy_kills_power == 0 and not row.enemy_kills_dash)
assert(row.engine_best_hit == 4)
for _, best in ipairs({0/0, -1, 0, math.huge, "20"}) do
    row = {}
    combat.attach(row, {best=best})
    assert(not row.engine_best_hit)
end
hit{kind="dealt", is_local=true, damage_kind="power", amount=5, killed=true, is_enemy=true}
handlers["run:end"]()
result = {}
combat.result(result)
assert(result.final_party_epoch == 0 and result.final_party_1_epoch == 0)
assert(result.final_enemy_kills_power == 1 and result.final_dealt_power == 9)
assert(result.final_damage_taken == 25 and result.final_party_1_enemy_damage_power == 6 and result.final_party_1_enemy_kills==1)
handlers["run:start"]()
assert(not sample().damage_taken and not sample().discarded_hits and not sample().enemy_kills_power)

-- Rank and guessed names never identify a combat slot.
local function ally(slot, amount)
    hit{kind="dealt", slot=slot, label="Hidden", is_local=false, damage_kind="dash",
        amount=amount, is_enemy=true}
end
for _, slot in ipairs({0, 5, 1.5, -1}) do ally(slot, 90) end
assert(not sample().party_1_slot)
ally(4, 8)
ally(2, 20)
ally(4, 3)
ally(3, 10)
ally(1, 91)
row = sample()
assert(row.party_1_slot == 4 and row.party_1_enemy_damage_dash == 11)
assert(row.party_1_enemy_hits == 2 and row.party_2_enemy_damage_dash == 20)
assert(not row.party_4_slot and not row.recent_damage_dash)
hit{kind="dealt", is_local=true, damage_kind="dash", amount=8, is_enemy=true}
handlers["gameplay:MAP_GENERATION_DONE"]()
ally(2, 7)
row = sample()
assert(row.party_epoch == 1 and row.party_1_epoch == 1)
assert(row.party_1_slot == 2 and row.party_1_enemy_damage_dash == 7)
assert(not row.party_2_slot and row.enemy_damage_dash == 8)
