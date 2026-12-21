package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local h, hero, name = {}, 1, "res/Hero_Aladdin_Guardian.entity.ot"
package.loaded.rsmm = {
    on = function(k, cb) h[k] = cb end,
    run = {playing=function() return true end},
    entity = {hero=function() return hero end},
    hero = {entity=function() return name end},
    stat = {keys={armor={key=12}}},
    give = {hero=function() return 16 end},
}
local m = require "encounters"
local function read(terminal)
    local row = {}
    m.attach(row, terminal)
    return row
end
m.refresh()
assert(read().hero_template == "Hero_Aladdin_Guardian")
hero = 2
assert(not read().hero_template)
name = "Hero_X\nsecret"
m.refresh()
assert(not read().hero_template)
h.run_start{player_count="2"}
h.chapter_end{damage_dealt=34, player_id=16}
h.chapter_end{enemy_killed=6, player_id=42}
h["gameplay:HERO_DEATH_DOOR"]{}
h["gameplay:REVIVE_TOKEN_LOSS"]{}
local row = read(true)
assert(row.chapter_reports == 2 and row.chapter_report_enemy_killed == 6)
assert(not row.chapter_report_damage_dealt and not row.chapter_report_player_id)
assert(row.reported_players == 2 and row.down_signals == 1 and row.token_loss_signals == 1)
local gain = h["gameplay:GAIN_REROLL"]
gain{dispatcher=16,class="oCDtNamedEventGainReroll",u50=4}
h["gameplay:ADD_MODIFIER"]{dispatcher=16,class="oCGameEventNetworkModifier",u54=12}
assert(not read().observed_gain_rerolls and not read().modifier_stat)
h["run:start"]()
gain{dispatcher=16,w50=3}
gain{dispatcher=32,class="oCDtNamedEventGainReroll",u50=4}
gain{dispatcher=16,class="oCDtNamedEventGainReroll",u50=65535}
assert(not read().observed_gain_rerolls)
gain{dispatcher="0x10",class="oCDtNamedEventGainReroll",u50=2}
h["gameplay:GAIN_DREAM_SHARDS"]{dispatcher=16,class="oCDtNamedEventGainDreamShards",u58=100}
local mod = h["gameplay:ADD_MODIFIER"]
local ev = {dispatcher=16,class="oCGameEventNetworkModifier",u54=12,u58=8,u80=0x42700000,u84=0x3fc00000,u90=123}
mod(ev)
row = read()
assert(row.observed_gain_shards == 100 and row.observed_gain_rerolls == 2)
assert(row.modifier_stat == "armor" and row.modifier_duration == 60 and row.modifier_stack_factor == 1.5)
assert(not row.u90 and not row.dispatcher)
ev.u80, ev.u84 = 0x7fc00000, nil
mod(ev)
assert(not read().modifier_duration and not read().modifier_stack_factor)
h["run:start"]()
assert(not next(read()))
