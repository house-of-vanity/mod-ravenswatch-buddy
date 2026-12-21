package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local s = require "screens"
local serial = 0
local function fire(event, class, extra)
    serial = serial + 1
    local ev = extra or {}
    ev.class = class
    s.event(event, ev, serial)
end
local function row(flags)
    local r = flags or {}
    s.attach(r)
    return r
end
fire("ui:open", "MagicMirrorMenu")
assert(row().selection_kind == "mirror")
fire("ui:open", "SelectionMenu", {flow="chest"})
assert(row().selection_kind == "item_or_reward")
fire("ui:open", "InventoryMenu")
assert(row().selection_blocked and row().map_open)
fire("ui:open", "EscapeGameMenu")
assert(row().selection_blocked and not row().map_open)
fire("ui:close", "EscapeGameMenu")
assert(row().map_open)
fire("ui:close", "InventoryMenu")
assert(not row().map_open)
assert(row().selection_serial == 2)
fire("ui:close", "SelectionMenu")
assert(row().selection_serial == 1)
fire("ui:close", "MagicMirrorMenu")
assert(not row().selection_serial)
for _, who in ipairs({"Old_Man_3","Old_Woman_4","Child_1"}) do
    fire("ui:open", "SelectionMenu")
    assert(row().selection_kind == "other" and not row().selection_context)
    local id = "Refugee_Scenario_" .. who
    fire("event_end", nil, {event_name=id,type="refugee"})
    assert(row().selection_context == id)
    fire("ui:close", "SelectionMenu")
end
fire("event_end", nil, {event_name="grimoire_medium", status="success"})
fire("ui:open", "SelectionMenu")
assert(row().selection_context == "grimoire_medium")
fire("ui:close", "SelectionMenu")
fire("ui:open", "SelectionMenu", {flow="talent"})
assert(row().selection_kind == "talent" and not row().selection_context)
fire("ui:open","LoadingScreen",{kind="loading"})
assert(not row().selection_kind)
fire("ui:open","SelectionMenu")
local function skill(n) return row({skill_menu=1,rerolls=n}) end
s.tier("First",1)
s.tier("Second",1)
assert(skill(2).offer_source == "tier_inference" and skill(2).offer_1 == "First")
assert(not skill(1).offer_1)
s.tier("Third",0)
s.tier("Fourth",0)
assert(skill(1).offer_2 == "Fourth")
s.tier("Ambiguous",0)
assert(not skill(1).offer_1)
for i = 1,4 do s.tier("Card" .. i,0) end
assert(not skill(1).offer_1 and skill(1).candidate_4 == "Card4")
fire("ui:close","SelectionMenu")
assert(not skill(1).offer_1)

s.reset()
s.interaction("Astral_Shrine")
fire("ui:open", "SelectionMenu")
assert(row().interaction_source == "Astral_Shrine")
fire("ui:close", "SelectionMenu")
fire("ui:open", "SelectionMenu")
assert(row().interaction_source == nil)

s.tier("First", 1, 0)
s.tier("Second", 0, 0)
local locked = row({skill_menu=1, talent_count=0})
assert(locked.talent_stage == "starting" and not locked.offer_count)
assert(locked.candidate_tier_1 == 1 and locked.candidate_category_2 == 0)
s.tier("First", 0)
s.tier("Second", 1)
s.tier("Third", 2)
local extra = row({skill_menu=1, talent_count=1})
assert(extra.offer_count == 3 and extra.offer_tier_3 == 2)
s.tier("Skill Controller Ultimate Power 1", 0, 2)
s.tier("Skill Controller Ultimate Power 2", 0, 2)
local ulti = row({skill_menu=1, talent_count=4})
assert(ulti.talent_stage == "ultimate" and ulti.offer_count == 2)
s.tier("Duplicate", 0)
s.tier("Duplicate", 0)
assert(not skill(0).candidate_count)
fire("ui:close", "SelectionMenu")
fire("ui:open", "SandmanMenu")
fire("sandman_buy",nil,{article_name="Damage_Attack", article_price=90})
assert(row().shop_last_price == 90 and row().shop_purchases == 1)
fire("ui:close", "SandmanMenu")
assert(row({hero_count=1}).observed_shop_spent == 90)
fire("ui:open", "SandmanMenu")
assert(row().shop_purchases == 0 and not row().shop_last_article)

assert(row().shop_bought_ids == "Damage_Attack")
fire("sandman_buy",nil,{article_name="SkillControllerDefenseReload", article_price=90})
assert(row().shop_bought_ids == "Damage_Attack")
for _, price in ipairs({0, -50, 1.5, 4294967295}) do
    fire("sandman_buy",nil,{article_name="Damage_Attack", article_price=price})
end
assert(row({hero_count=1}).observed_shop_spent == 180)
assert(not row({hero_count=1,reported_players=2}).observed_shop_spent)
assert(not row({hero_count=2}).observed_shop_spent)
assert(not row({hero_count=1}).observed_shop_spent)
fire("gameplay:GAME_END_NEXT_CHAPTER")
assert(not row({hero_count=1}).observed_shop_spent)
fire("ui:open","SandmanMenu")
assert(not row().shop_bought_ids)
fire("ui:close","SandmanMenu")
s.trace_interaction("request", "Refugee_Scenario_Man_2")
s.trace_interaction("local_success")
fire("ui:open","SelectionMenu")
assert(row().interaction_request == "Refugee_Scenario_Man_2")
assert(row().interaction_local == "unresolved" and not row().selection_context)
fire("ui:close","SelectionMenu")
fire("ui:open","SelectionMenu")
assert(not row().interaction_request)

-- A free roll replaces cards and tiers without a menu transition or Star spend.
s.reset()
fire("ui:open", "SelectionMenu", {flow="talent"})
local function talents()
    return row({skill_menu=1, talent_count=1, rerolls=0})
end
s.tier("First", 0)
s.tier("Second", 1)
local before = talents()
s.tier("Third", 2)
s.tier("Second", 0)
local after = talents()
assert(before.selection_serial == after.selection_serial and before.rerolls == after.rerolls)
assert(before.offer_1 == "First" and after.offer_1 == "Third" and after.offer_tier_1 == 2)
assert(after.offer_2 == "Second" and after.offer_tier_2 == 0)
assert(talents().offer_1 == "Third")

-- Reopening a pending talent choice does not emit a second batch.
local function reopen()
    fire("ui:close", "SelectionMenu")
    assert(not talents().offer_1)
    fire("ui:open", "SelectionMenu")
end
reopen()
assert(not row({item_menu=1, talent_count=1, rerolls=0}).offer_1)
reopen()
assert(talents().offer_1 == "Third" and talents().offer_tier_1 == 2 and talents().candidates_cached)
fire("skill_selected")
assert(not talents().offer_1)
reopen()
assert(not talents().offer_1)
local function pending()
    s.tier("First", 1)
    s.tier("Second", 0)
    assert(talents().offer_2 == "Second")
    reopen()
end
pending()
assert(not row({skill_menu=1, talent_count=2, rerolls=0}).offer_1)
pending()
assert(not row({skill_menu=1, talent_count=1, rerolls=1}).offer_1)
pending()
fire("gameplay:RESET_SKILLS")
assert(not talents().offer_1)
pending()
s.tier("Incomplete", 1)
assert(not talents().offer_1)
reopen()
assert(not talents().offer_1)

-- A chest reroll must not discard a pending level's cards.
local function pending_level()
    s.reset()
    fire("ui:open", "SelectionMenu", {flow="talent"})
    s.tier("First", 1)
    s.tier("Second", 0)
    assert(row({skill_menu=1, talent_count=1, level=2, rerolls=2}).offer_1 == "First")
    reopen()
end
pending_level()
for _, stars in ipairs({2,1}) do
    assert(not row({item_menu=1, talent_count=1, level=3, rerolls=stars}).offer_1)
end
reopen()
local restored = row({skill_menu=1, talent_count=1, level=3, rerolls=1})
assert(restored.candidates_cached and restored.offer_2 == "Second")
assert(not row({skill_menu=1, talent_count=1, level=3, rerolls=0}).offer_1)

-- An unexplained spend before opening the chest remains ambiguous.
pending_level()
row({item_menu=1, talent_count=1, rerolls=1})
reopen()
assert(not row({skill_menu=1, talent_count=1, rerolls=1}).offer_1)

-- A shrine can grant Stars and close between two collector samples.
for _, sampled in ipairs({true, false}) do
    pending_level()
    row({item_menu=1, talent_count=1, rerolls=2})
    fire("gameplay:GAIN_REROLL")
    if sampled then
        assert(not row({item_menu=1, talent_count=1, rerolls=6}).offer_1)
    end
    fire("ui:close", "SelectionMenu")
    fire("ui:open", "SelectionMenu")
    local cards = row({skill_menu=1, talent_count=1, rerolls=6})
    assert(cards.candidates_cached and cards.offer_1 == "First" and cards.offer_2 == "Second")
    assert(not row({skill_menu=1, talent_count=1, rerolls=5}).offer_1)
end

-- Only a successful solo Hua trade explains this spend.
for _, status in ipairs({"success", "failed"}) do
    pending_level()
    fire("gameplay:GAIN_REROLL")
    for _ = 1, 3 do fire("gameplay:CROWS_MAP_REVEAL") end
    fire("event_end", nil, {type="refugee", event_name="Refugee_Scenario_Old_Woman_4", status=status})
    fire("ui:close", "SelectionMenu")
    row({talent_count=1, rerolls=1})
    fire("ui:open", "SelectionMenu")
    local cards = row({skill_menu=1, talent_count=1, rerolls=1})
    assert((cards.offer_1 == "First") == (status == "success"))
    assert(not row({skill_menu=1, talent_count=1, rerolls=0}).offer_1)
end

-- A grant cannot explain a decrease or a second unrelated change.
pending_level()
fire("gameplay:GAIN_REROLL")
assert(not row({skill_menu=1, talent_count=1, rerolls=1}).offer_1)
pending_level()
fire("gameplay:GAIN_REROLL")
row({talent_count=1, rerolls=6})
assert(not row({skill_menu=1, talent_count=1, rerolls=7}).offer_1)

-- Unlocking a chest and opening the reward are separate interactions.
local function unlock_chest()
    s.reset()
    fire("gameplay:LOCAL_INTERACTION_SUCCESS")
    fire("key_used")
    fire("gameplay:GAIN_INGREDIENT")
end
local function chest_menu()
    fire("gameplay:LOCAL_INTERACTION_SUCCESS")
    fire("ui:open", "SelectionMenu")
    return row({item_menu=1, rerolls=4})
end
unlock_chest()
fire("ui:open", "EscapeGameMenu")
fire("ui:close", "EscapeGameMenu")
assert(chest_menu().keyed_chest_inferred)
assert(row({item_menu=1, rerolls=2}).keyed_chest_inferred)
fire("ui:close", "SelectionMenu")
assert(not chest_menu().keyed_chest_inferred)
for _, interrupt in ipairs({"event_start", "gameplay:ACTIVITY_START", "health_fountain",
    "gameplay:GAME_END_NEXT_CHAPTER", "gameplay:LOCAL_INTERACTION_SUCCESS"}) do
    unlock_chest()
    fire(interrupt)
    assert(not chest_menu().keyed_chest_inferred)
end
local clock = os.time
local start = clock()
unlock_chest()
os.time = function() return start + 35 end
assert(not chest_menu().keyed_chest_inferred)
os.time = clock

-- A simultaneous room event or key spend cannot identify the local reward.
s.reset()
fire("key_used")
fire("gameplay:GAIN_INGREDIENT")
fire("gameplay:LOCAL_INTERACTION_SUCCESS")
s.interaction("LocalChest")
fire("ui:open","SelectionMenu",{flow="chest"})
fire("event_start",nil,{type="refugee",event_name="Unrelated"})
local shared = row({party_run=true,item_menu=1,hero_count=1})
assert(shared.interaction_source=="LocalChest" and not shared.selection_context)
assert(not shared.keyed_chest_inferred)
