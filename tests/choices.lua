local handlers, timers, row, meta = {}, {}, nil, nil
local interact
local tier = 1
local observe_tier, observed, grant
local config_changed = {}
local R = {
    config = {
        get = function(k) return ({backup_saves=false, keep_runs="Unlimited", keep_saves="50"})[k] end,
        on_change = function(k,cb) config_changed[k] = cb end,
    },
    interact = {
        on = function(phase, cb) assert(phase == "*"); interact = cb end,
        name = function() return nil end,
    },
    events = { known = function() return { "DUPLICATE_RANDOM_RARE_OBJECT" } end },
    entity = { hero = function() return 1 end },
    give = {
        guid_at = function(i) if i == 0 then return 42, 43, 777 end end,
        count = function() return 2 end,
        find = function(id) if id == "TestItem" then return 42, 43 end end,
    },
    health = { checkpoint = function() end },
    debug = { observe = function(name, sig, cb)
        if name == "Hero_GrantMagicalObject" then
            assert(sig == "vppuup")
            grant = cb
            return true
        end
        assert(name == "SkillController_SetTier" and sig == "vpi")
        observe_tier = cb
        return true
    end },
    log = function(tag, name, value)
        if tag == "[buddy] tier observation" then observed = name .. "=" .. value end
    end,
    run = { playing = function() return true end },
    on = function(name, cb) handlers[name] = cb end,
    schedule = {
        every_main = function(period, cb) timers[period] = cb end,
        every = function(_, cb) timers.publish = cb end,
    },
    talent = {
        owned = function() return 1 end,
        controllers = function()
            return { { held = true, tier = tier, name = "Virtuoso" }, { held = false, name = "Sniper", ptr = 123 } }
        end,
    },
    overlay = {
        clear = function() row = nil end,
        publish = function(spec) row, meta = spec.rows[1], spec.meta end,
    },
}
package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
package.loaded.item_ids = { "TestItem" }
package.loaded.rsmm = R
package.loaded.collector = { rerolls = function() return 3 end, sample = function() return {} end }
dofile("mod/RavenswatchOverlay/init.lua")
timers[2]()
observe_tier(nil, 456, 0)
assert(not observed)
observe_tier(nil, 123, 2)
assert(observed == "Sniper=2")
handlers.skill_proposed({ seq = 11, skill_name = "Sniper" })
handlers.skill_proposed({ seq = 12, skill_name = "Chorus" })
handlers.skill_selected({ seq = 13, skill_name = "Sniper" })
handlers.object_proposed({ seq = 14, object_name = "Test", object_quality = 2 })
handlers.object_selected({ seq = 15, object_name = "Test" })
timers.publish()
assert(meta.sdk_tier == "armed" and meta.sdk_grant == "armed" and type(meta.heartbeat) == "number")
assert(not row.sdk_tier and not row.sdk_grant)
assert(row.held_talents == "Virtuoso")
assert(row.choice_1_skill_name == "Sniper" and row.choice_2_seq == 12)
assert(row.choice_3_event == "skill_selected" and row.choice_4_object_quality == 2)
assert(row.choice_5_event == "object_selected")
for n = 16, 30 do handlers.sandman_buy({ seq = n }) end
timers.publish()
assert(row.choice_1_seq == 19 and row.choice_12_seq == 30 and not row.choice_13_seq)
handlers["run:end"]()
observed = nil
observe_tier(nil, 123, 0)
assert(not observed)
timers.publish()
assert(not row.choice_1_event and not row.held_talents)
timers[1]()
timers[2]()
timers.publish()
assert(row.item_lookup_complete and not row.experimental_item_pool)
assert(row.talent_tiers == "Virtuoso=1")
tier = 2
handlers["gameplay:UPGRADE_RANDOM_SKILL"]({})
handlers["gameplay:GAIN_REROLL"]({})
for _ = 1, 25 do handlers["gameplay:POWER_UP_COLLECT_REQUEST"]({ card = "unknown" }) end
handlers["gameplay:POWER_UP_COLLECT_REQUEST"]({ card = "0x2a:0x2b" })
handlers["gameplay:DUPLICATE_RANDOM_RARE_OBJECT"]({})
timers[2]()
timers.publish()
assert(row.talent_tiers == "Virtuoso=2")
assert(row.choice_3_catalog_id == "TestItem" and row.choice_4_serial == 24)
grant(nil, 2, 777, 1, 0)
grant(nil, 1, 777, 2, 1)
handlers.event_end({event_name = "grimoire_medium"})
handlers["ui:open"]({class = "SelectionMenu"})
timers.publish()
assert(row.grant_1_id == "TestItem" and row.grant_1_count == 2 and not row.grant_2_id)
assert(row.selection_context == "grimoire_medium" and row.selection_kind == "other")
handlers["ui:close"]({class = "SelectionMenu"})
handlers["ui:open"]({class = "SandmanMenu"})
timers.publish()
assert(row.selection_kind == "shop" and not row.selection_context)
handlers["run:end"]()
timers.publish()
assert(not row.grant_1_id and not row.selection_screen)
local inventory = require "inventory"
R.debug.strings = function(_, opts)
    assert(opts.log == false)
    return {{text="unrelated"}, {text="testitem"}}
end
assert(inventory.prototype(321) == "TestItem")
assert(inventory.label(321) == inventory.label(321))
assert(inventory.label(321) ~= inventory.label(456))
R.debug.strings = function() return {{text="TestItem suffix"}} end
assert(not inventory.prototype(321))

local first, second = inventory.label(321), inventory.label(456)
inventory.reset()
assert(inventory.label(456) == second)
local third = inventory.label(789)
assert(third ~= first and third ~= second)
inventory.reset()
assert(inventory.label(321) == first and inventory.label(789) == third)

handlers["run:end"]()
handlers["gameplay:CROWS_MAP_REVEAL"]({seq=32, dispatcher="0x1af"})
handlers["gameplay:CROWS_MAP_REVEAL"]({seq=33, dispatcher="0x1af"})
handlers["gameplay:MINIMAP_PING"]({seq=34, dispatcher="0x1b0"})
timers.publish()
assert(row.map_reveal_events == 2 and row.choice_2_reveal_index == 2)
assert(row.choice_1_dispatcher_label == row.choice_2_dispatcher_label)
assert(row.choice_3_dispatcher_label ~= row.choice_1_dispatcher_label)
assert(not row.choice_1_dispatcher and not row.choice_3_reveal_index)

-- Prefer the full roster over the small set of held talents for hero identity.
handlers["run:end"]()
local scene = {hero_count=1,game_session_size=1,is_in_loading_screen=0,is_in_main_menu=0,current_chapter=1}
local actor, maximum, scans, held_tier, partial = 1, 160, 0, 0, false
R.game = {cached=function(key) return scene[key] end}
R.entity.hero = function() return actor end
R.hp = {max=function() return maximum end}
R.talent.controllers = function()
    scans = scans + 1
    local all = {{name="Skill Controller Attack Controller Burst",ptr=99,held=true,tier=held_tier}}
    if partial then return all end
    for _, name in ipairs({"Skill_Defense_Reload", "Skill Controller Passive More Ammo",
        "Skill Controller Passive Bonus Object", "Skill Controller Power Quest Explode",
        "Skill Controller Special Quest Dream Shard", "Skill Controller Attack Rose AOE",
        "Skill Controller Special Projectile"}) do
        all[#all+1] = {name=name,ptr=100+#all}
    end
    return all
end
timers[2]()
timers.publish()
assert(row.hero_controllers:find("Skill_Defense_Reload",1,true))
assert(row.held_talents == "Skill Controller Attack Controller Burst")

-- A rarity change can arrive without a separate skill or purchase event.
observed, held_tier = nil, 2
observe_tier(nil, 99, held_tier)
assert(not observed)
timers[2]()
timers.publish()
assert(row.talent_tiers == "Skill Controller Attack Controller Burst=2")
observe_tier(nil, 99, held_tier)
timers[2]()
assert(scans == 2)

-- A short scan must not make a partial lookup permanent.
handlers["skill_selected"]({seq=35})
partial = true
timers[2]()
timers.publish()
assert(not row.hero_controllers)
partial = false
timers[2]()
timers.publish()
assert(scans == 4 and row.hero_controllers)

-- A projectile replaces the SDK actor between the roster scan and the roll.
actor, maximum = 7, nil
handlers["skill_selected"]({seq=36})
timers[2]()
assert(scans == 4)
handlers["ui:open"]({class="SelectionMenu",flow="talent"})
observe_tier(nil, 101, 0)
observe_tier(nil, 102, 1)
timers.publish()
assert(row.candidate_count == 2 and row.candidate_1 == "Skill_Defense_Reload")
assert(row.candidate_tier_2 == 1 and not row.hero_controllers and not row.held_talents)
handlers["ui:close"]({class="SelectionMenu"})
observed = nil
scene.current_chapter = 2
observe_tier(nil, 101, 1)
assert(not observed)
handlers["gameplay:MAP_GENERATION_DONE"]({})
actor = nil
timers.publish()
assert(not row.talent_tiers and not row.held_talents)
R.game, R.hp = nil, nil
handlers["run:end"]()
timers.publish()
assert(not row.hero_controllers)
R.entity.hero = function() return 2 end
R.talent.controllers = function() return {} end
timers[2]()
timers.publish()
assert(not row.hero_controllers)

R.rtti = {name=function() return "oe::oCEntity" end}
R.interact = {name=function()
    return "TestItem", 40, {{via="resource", text="TestItem"}}
end}
grant(nil, 2, 555, 1, 0)
timers.publish()
assert(row.grant_1_resource == "TestItem" and row.grant_1_kind == "oCEntity")
assert(row.grant_1_id == "unknown")

-- Only accept the confirmed solo owner during a detached hero scan.
R.game = {cached=function(key) return scene[key] end}
R.hp = {max=function() return nil end}
require("inventory_owner").confirm(2)
R.entity.hero = function() return 7 end
grant(nil, 7, 555, 1, 0)
grant(nil, 2, 555, 2, 0)
timers.publish()
assert(row.grant_calls == 2 and row.grant_totals == "TestItem=3")
handlers["run:end"]()
grant(nil, 2, 555, 1, 0)
timers.publish()
assert(row.grant_calls == 0)
R.game, R.hp = nil, nil
R.entity.hero = function() return 2 end

-- Closing inventory must resample the live parent, not the closing pointer.
handlers["run:end"]()
local sampled = {}
local offers = require "offers"
offers.sample = function(class, serial, _, ptr)
    sampled[#sampled+1] = {class=class, serial=serial, ptr=ptr}
end
R.reroll = {get=function() return 2 end}
handlers["ui:open"]({class="SelectionMenu",ptr=101})
handlers["ui:open"]({class="InventoryMenu",ptr=102})
handlers["ui:close"]({class="InventoryMenu",ptr=102})
assert(#sampled == 2 and sampled[1].serial == sampled[2].serial)
assert(sampled[2].class == "SelectionMenu" and not sampled[2].ptr)
timers.publish()
assert(not row.choice_3_screen_serial)

handlers["run:end"]()
handlers["ui:open"]({class="SelectionMenu",ptr=104})
grant(nil, 2, 555, 1, 0)
grant(nil, 2, 555, 1, 0)
timers.publish()
assert(row.grant_2_serial == row.grant_1_serial + 1)
assert(row.grant_1_screen_serial == row.selection_serial)
assert(row.grant_2_resource == "TestItem")

handlers["run:end"]()
R.interact.name = function(p)
    assert(p == 14)
    return "Refugee_Scenario_Woman_2", 0x28, {{via="EntitySettings", text="Refugee_Scenario_Woman_2"}}
end
interact({phase="request",entity=14})
interact({phase="local_success", b=777})
handlers["ui:open"]({class="SelectionMenu"})
timers.publish()
assert(row.interaction_request == "Refugee_Scenario_Woman_2")
assert(row.interaction_local == "unresolved" and not row.interaction_source)
handlers["ui:close"]({class="SelectionMenu"})
interact({phase="request",entity=14})
interact({phase="canceled"})
handlers["ui:open"]({class="SelectionMenu"})
timers.publish()
assert(not row.interaction_request)

package.loaded.collector.sample = function() return {chapter=0} end
handlers["run:start"]()
R.interact.name = function()
    return "TestItem", 40, {{via="resource", text="TestItem"}}
end
for i = 1, 10 do grant(nil, 2, 555, 2, 1) end
timers.publish()
assert(row.grant_history == "first_chapter")
local function melody(event, name, status)
    handlers[event]({type="melody", event_name=name, status=status})
    timers.publish()
end
melody("event_start", "Otohime_Melody")
assert(row.pending_melody == "Otohime_Melody" and not row.completed_melodies)
melody("event_end", "Otohime_Melody", "success")
melody("event_start", "Lucky_Hans_Melody")
assert(row.completed_melodies == "Otohime_Melody" and row.pending_melody == "Lucky_Hans_Melody")
assert(row.melody_notice == "Otohime_Melody")
-- Two visible samples, then 41 seconds behind inventory and a talent menu.
handlers["ui:open"]({class="InventoryMenu"})
for _ = 1, 82 do
    timers.publish()
    assert(row.selection_blocked and not row.melody_notice)
end
handlers["ui:close"]({class="InventoryMenu"})
handlers["ui:open"]({class="SelectionMenu",flow="talent"})
timers.publish()
assert(not row.melody_notice)
handlers["ui:close"]({class="SelectionMenu"})
for _ = 1, 8 do
    timers.publish()
    assert(row.melody_notice == "Otohime_Melody")
end
melody("event_end", "Otohime_Melody", "success")
assert(not row.melody_notice)
melody("event_end", "Lucky_Hans_Melody", "failed")
assert(not row.pending_melody and row.completed_melodies == "Otohime_Melody")
for _ = 1, 2 do melody("event_end", "Lucky_Hans_Melody", "success") end
for i = 1, 15 do handlers.sandman_buy({seq=i}) end
timers.publish()
assert(row.completed_melodies == "Lucky_Hans_Melody|Otohime_Melody")
handlers["gameplay:REMOVE_MELODY"]({})
timers.publish()
assert(row.melody_seen and not row.completed_melodies and not row.melody_notice)
handlers["gameplay:CHOOSE_MELODY"]({})
timers.publish()
assert(row.melody_seen)
assert(row.grant_totals == "TestItem=20" and not row.grant_9_serial)
local function dialogue(name, status)
    handlers.event_end({type="refugee", event_name="Refugee_Scenario_" .. name, status=status})
    timers.publish()
end
dialogue("Woman_4", "failed")
dialogue("Woman_2", "success")
assert(row.grant_history == "first_chapter")
dialogue("Woman_4", "success")
assert(row.grant_history == "unresolved" and row.grant_totals == "TestItem=20")
handlers["gameplay:REMOVE_MAGICAL_OBJECT_FROM_ID"]({})
timers.publish()
assert(row.grant_history == "removal")
handlers["run:end"]()
timers.publish()
assert(row.grant_totals == "" and row.grant_history == "partial")
assert(not row.pending_melody and not row.completed_melodies and not row.melody_seen)

for _, trade in ipairs({"Old_Man_2", "Woman_4", "Child_2"}) do
    handlers["run:start"]()
    package.loaded.collector.sample = function() return {chapter=0} end
    dialogue(trade, "failed")
    assert(row.grant_history == "first_chapter")
    dialogue(trade, "success")
    assert(row.grant_history == "unresolved")
    handlers["run:end"]()
end

-- Resume identity stays fixed when shards and levels change.
local loaded = {chapter=1, level=5, shards=206}
package.loaded.collector.sample = function()
    return {chapter=loaded.chapter, level=loaded.level, shards=loaded.shards}
end
handlers["run:start"]()
timers.publish()
assert(row.grant_history == "resumed" and row.resume_chapter == 1)
loaded.shards, loaded.level = 0, 6
grant(nil, 2, 555, 1, 0)
timers.publish()
assert(row.resume_level == 5 and row.resume_shards == 206 and row.grant_totals == "TestItem=1")
dialogue("Child_2", "success")
assert(row.grant_history == "unresolved")
handlers["run:end"]()
timers.publish()
assert(not row.resume_chapter and row.grant_history == "partial")
handlers["run:start"]()
grant(nil, 2, 555, 1, 0)
timers.publish()
assert(row.grant_history == "partial" and not row.resume_level)

assert(row.backup_enabled == false)
assert(row.keep_runs == 0 and row.keep_saves == 50)
config_changed.backup_saves(true)
config_changed.keep_runs("20")
config_changed.keep_saves("Unlimited")
handlers.hero_death({enemy_name="test"})
handlers["gameplay:HERO_REVIVE"]({})
timers.publish()
assert(row.keep_runs == 20 and row.keep_saves == 0)
assert(row.backup_enabled and row.hero_deaths == 1 and row.hero_revives == 1 and row.token_revives == 0)
handlers.revive_token({})
timers.publish()
assert(row.token_revives == 1)
handlers["run:start"]()
timers.publish()
assert(row.hero_deaths == 0 and row.hero_revives == 0 and row.token_revives == 0)

-- Compare dispatchers without preserving addresses or changing grant reconciliation.
R.give.hero = function() return 500 end
local remove = handlers["gameplay:REMOVE_MAGICAL_OBJECT_FROM_ID"]
remove({dispatcher="500"})
remove({dispatcher="501"})
remove({})
timers.publish()
assert(row.choice_1_removal_dispatcher_match == true and row.choice_2_removal_dispatcher_match == false)
assert(row.choice_3_removal_dispatcher_match == nil and not row.choice_1_dispatcher)
assert(row.grant_history == "removal")

-- Co-op: another character can gain an item while our talent menu is open.
handlers["run:start"]()
local coop = {hero_count=2,game_session_size=2,current_chapter=0}
R.game = {cached=function(k) return coop[k] end}
local local_controller = 2
R.entity.hero = function(opts)
    if opts and opts.local_only then return local_controller end
    return 7
end
R.talent.owned = function() return 1 end
R.talent.controllers = function()
    return {{held=true,name="Virtuoso",tier=1},
        {ptr=101,name="First"},{ptr=102,name="Second"}}
end
package.loaded.collector.sample = function()
    return {hero_count=coop.hero_count,game_session_size=2,chapter=0,skill_menu=1,rerolls=3}
end
timers[2]()
handlers["ui:open"]({class="SelectionMenu",flow="talent"})
observe_tier(nil, 101, 0)
observe_tier(nil, 102, 1)
timers.publish()
assert(row.offer_1=="First" and row.offer_2=="Second")
local serial = row.selection_serial
grant(nil, 7, 555, 3, 0)
observe_tier(nil, 201, 2)
handlers.sandman_buy({article_name="Damage_Power",article_price=100})
timers.publish()
assert(row.selection_serial==serial and row.offer_1=="First" and row.offer_2=="Second")
assert(row.grant_calls==0 and not row.shop_last_article)
handlers.skill_selected({skill_name="OtherTalent"})
timers.publish()
assert(row.offer_1=="First" and row.offer_2=="Second")
local_controller = nil
grant(nil, 7, 555, 3, 0)
observe_tier(nil, 101, 2)
local_controller = 2
timers.publish()
assert(row.grant_calls==0 and row.offer_tier_1==0)
handlers["ui:close"]({class="SelectionMenu"})
handlers["ui:open"]({class="SelectionMenu",flow="talent"})
timers.publish()
assert(not row.offer_1)
handlers["ui:close"]({class="SelectionMenu"})
grant(nil, 2, 555, 1, 0)
timers.publish()
assert(row.grant_totals=="TestItem=1" and not row.offer_1)
-- A single spawned hero does not prove a solo session.
coop.hero_count=1
handlers["ui:open"]({class="SandmanMenu"})
handlers.sandman_buy({article_name="Damage_Attack",article_price=150})
timers.publish()
assert(not row.observed_shop_spent and not row.shop_last_article and not row.shop_last_price)
assert(not row.shop_bought_ids and not row.shop_purchases and row.shop_revision == 1)
package.loaded.collector.sample = function() return {chapter=0,hero_count=1,game_session_size=1} end
handlers.sandman_buy({article_name="Damage_Attack",article_price=150})
timers.publish()
assert(not row.observed_shop_spent and not row.shop_last_article and row.shop_revision == 2)

-- Solo Wukong, followed by a Beowulf controller that never leaves the SDK slot.
handlers["run:end"]()
handlers["run:start"]()
local solo = {hero_count=1,game_session_size=1,current_chapter=1,
    is_in_loading_screen=0,is_in_main_menu=0}
R.game.cached=function(k) return solo[k] end
local current = 40
R.entity.hero=function() return current end
R.hero={entity=function() return "Hero_SunWukong_Dragon.entity.ot" end}
local skills={}
for i,id in ipairs({"Ultimate Power 2","Trait Fire","Attack Finisher","Power Lightning",
                    "Special Attack AOE","Special Debuff","Dash Attack","Dash Sprint"}) do
    skills[i]={ptr=50+i, name="Skill Controller "..id, held=i<=6, tier=i==1 and 4 or 1}
end
R.talent.owned=function() return current==40 and 6 or 0 end
R.talent.controllers=function() return current==40 and skills or {} end
local owner = require "inventory_owner"
package.loaded.collector.sample=function()
    owner.current(current)
    return {hero_count=1,game_session_size=1,chapter=1}
end
timers[2]()
timers.publish()
assert(row.talent_count==6)
local function hit(slot)
    owner.hit({source="hero-stats",kind="dealt",slot=slot,is_local=true,damage_kind="attack"})
end
-- A missed entity name on the same roster must not demote the owner.
R.hero.entity=function() return nil end
timers[2]()
hit(1)
current=41
timers.publish()
hit(2)
timers[2]()
timers.publish()
assert(row.wukong_form and row.talent_count==6 and row.held_talents:find("Ultimate Power 2"))
hit(1)
handlers.skill_selected({skill_name="SkillControllerDashAttack"})
handlers.skill_selected({skill_name="SkillControllerDashSprint"})
package.loaded.wukong_probe.refresh=function(controller, known)
    assert(controller==40 and known[58].name=="Skill Controller Dash Sprint")
    return skills
end
timers[2]()
grant(nil, 41, 555, 3, 0)
grant(nil, 40, 555, 1, 0)
timers.publish()
assert(row.wukong_form==false and row.talent_count==8 and row.held_talents:find("Dash Sprint"))
assert(row.grant_totals=="TestItem=1")

local hourglass = require "hourglass"
local function chapter(n, timer, overtime, untimed)
    local sample = {chapter=n, is_in_safe_zone=timer and 0 or 1,
        current_hourglass_time=timer or 1080, is_in_overtime=overtime or 0}
    hourglass.attach(sample, untimed)
    return sample
end
handlers["run:start"]()
assert(chapter(0).hourglass_used == nil)
handlers["gameplay:BOSS_DEFEATED"]({})
chapter(0, 89.4)
chapter(0, 1080)
handlers["gameplay:MAP_GENERATION_DONE"]({})
assert(chapter(1).previous_hourglass_time == 89.4)
assert(chapter(1).hourglass_used == false)
handlers.hourglass({dream_shard=94, object_count=0})
for _ = 1, 15 do handlers.sandman_buy({}) end
assert(chapter(1).hourglass_used)
assert(chapter(1).hourglass_used)
handlers["gameplay:BOSS_DEFEATED"]({})
chapter(1, 0, 1)
assert(not chapter(2).previous_hourglass_time and chapter(2).hourglass_used == false)
handlers["gameplay:BOSS_DEFEATED"]({})
chapter(2, 1080, 0, true)
assert(not chapter(3).previous_hourglass_time)
assert(chapter(3, nil, nil, true).hourglass_used == nil)
handlers["run:start"]()
handlers.hourglass({dream_shard=65, object_count=1})
assert(chapter(2).hourglass_used)
handlers["run:end"]()
assert(chapter(2).hourglass_used == false and not chapter(2).previous_hourglass_time)
