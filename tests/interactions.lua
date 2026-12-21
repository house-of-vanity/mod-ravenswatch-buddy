package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local hooks, now, player, path = {}, 10, 0x1100, "assets/Fountain's Spring.entity.ot"
os.time = function() return now end
package.loaded.rsmm = {
    log=function() end, give={hero=function() return player end},
    interact={name=function(p) assert(p == 0x2000); return path end},
    on=function(event, cb) hooks[event] = cb end,
}
local s = require "screens"
local i = require "interactions"
local function ask(actor)
    s.reset()
    i.observe{phase="validate", dispatcher=0x1100}
    i.observe{phase="request", dispatcher=0x2100, entity=0x2000, interactor=actor, pos={1,2,3}}
end
local function open(dispatcher)
    i.observe{phase="local_success", dispatcher=dispatcher}
    s.event("ui:open", {class="SelectionMenu"}, 2)
    local row = {}
    s.attach(row)
    for _, v in pairs(row) do assert(type(v) ~= "table" and v ~= 0x2000 and v ~= 0x1100) end
    return row
end
ask(0x1000)
local row = open(player)
assert(row.interaction_source == "Fountain_s_Spring" and row.interaction_match == "actor")
assert(row.interaction_target_resolved and row.interaction_actor_validated and row.interaction_position_resolved)
ask(nil)
assert(open(0x2100).interaction_match == "target")
ask(0x3000)
assert(not open(player).interaction_source)
ask(0x1000)
assert(not open(0x5000).interaction_source)
ask(0x1000)
now = 13
assert(not open(player).interaction_source)
for _, phase in ipairs({"reject","canceled","failed"}) do
    ask(0x1000)
    i.observe{phase=phase}
    assert(not open(player).interaction_source)
end
ask(0x1000)
hooks["gameplay:MAP_GENERATION_DONE"]()
assert(not open(player).interaction_source)
ask(0x1000)
i.observe{phase="request",dispatcher=player,entity=0x1000,interactor=0x1000}
assert(not open(player).interaction_source)
for _, invalid in ipairs({"Hero_Merlin","secret\nvalue",""}) do
    path = invalid
    ask(0x1000)
    assert(not open(player).interaction_source)
end

-- No request phase. Loose name matches and party targets remain untrusted.
local sdk = package.loaded.rsmm
local players, typed = 1, false
sdk.game = {cached=function() return players end}
path = "Refugee_Scenario_Old_Man_2"
sdk.interact.name = function(p)
    assert(p == 0x2000)
    return path, 0x28, {{text=path, via=typed and "EntitySettings" or nil}}
end
local function direct(ev)
    s.reset()
    i.reset()
    i.observe(ev)
    s.event("ui:open", {class="SelectionMenu"}, 2)
    local result = {}
    s.attach(result)
    return result.interaction_source
end
local ev = {phase="success",entity=0x2000}
assert(not direct(ev))
typed = true
assert(direct(ev) == path)
assert(not direct({phase="success",entity=0x2000,interactor=0x2000}))
assert(not direct({phase="success",dispatcher=0x2000}))
players = 2
assert(not direct(ev))

-- Two players can interact at once. A target alone does not identify the actor.
local ctrl = 700
sdk.entity = {hero=function(opts)
    assert(opts and opts.local_only)
    return ctrl
end}
sdk.interact.name = function(p)
    local resource = p == 0x2000 and "LocalChest" or "OtherChest"
    return resource
end
local function teammate()
    i.observe{phase="validate", dispatcher=0x3100, interactor=0x3000}
    i.observe{phase="request", dispatcher=0x4100, entity=0x4000, interactor=0x3000}
end
ask(0x1000)
teammate()
i.observe{phase="local_success", dispatcher=0x4100, entity=0x4000, interactor=0x3000}
i.observe{phase="success", dispatcher=0x4100, entity=0x4000, interactor=0x3000}
assert(open(player).interaction_source == "LocalChest")
ask(0x1000)
teammate()
i.observe{phase="canceled",dispatcher=0x4100,interactor=0x3000}
assert(open(player).interaction_source == "LocalChest")
ask(0x3000)
assert(not open(0x2100).interaction_source)
ask(0x1000)
ctrl = 800
assert(not open(player).interaction_source)
ask(0x1000)
i.observe{phase="local_success", dispatcher=0x2100, entity=0x2000, interactor=0x1000}
s.event("ui:open", {class="SelectionMenu"}, 3)
local local_menu = {}
s.attach(local_menu)
assert(local_menu.interaction_source=="LocalChest" and local_menu.interaction_match=="target")

for _, dispatcher in ipairs({0x2100, player}) do
    ask(0x1000)
    i.observe{phase="success", dispatcher=dispatcher, entity=0x2000, interactor=0x1000}
    teammate()
    assert(open(player).interaction_source == "LocalChest")
end
ask(0x1000)
i.observe{phase="success", dispatcher=0x2100}
now = now + 3
assert(not open(player).interaction_source)
