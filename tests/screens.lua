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
assert(row().selection_blocked)
fire("ui:close", "InventoryMenu")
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
