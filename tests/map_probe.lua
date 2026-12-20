package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local ready, mem, classes, parts = true, {}, {}, {}
local entity, dispatcher, array = 0x100000, 0x100200, 0x110000
local function plausible(p) return type(p) == "number" and p >= 65536 and p % 8 == 0 end
local function read(p, w)
    assert(w == 8 or w == 4 or w == 1)
    return mem[p]
end
local function put_float(p, f) mem[p] = string.unpack("<I4", string.pack("<f", f)) end
local function component(i, name, class)
    local p = 0x200000 + 0x1000*i
    local settings, text = p + 0x400, p + 0x800
    mem[array + (i-1)*8], parts[i], classes[p] = p, {ptr=p}, class
    mem[p], mem[p+8], mem[p+0x10], mem[p+0x64] = 0x130000, entity, settings, 0x10
    mem[settings + 0xe8] = text
    for j = 0, #name, 4 do
        mem[text+j] = string.unpack("<I4", name:sub(j+1,j+4) .. "\0\0\0\0")
    end
    mem[entity+0x198] = #parts
    return p
end
classes[entity] = "oCEntity"
mem[entity], mem[entity+0x28], mem[entity+0x190] = 0x150000, 0x160000, array
put_float(entity+0x2e0, 7.25)
put_float(entity+0x2e4, 0)
put_float(entity+0x2e8, -39)
local path = "Objects/Baba_Yaga_Eye.entity.ot"
local via = "oCEntitySettings"
local R = {
    ptr={plausible=plausible}, rtti={name=function(p) return classes[p] end},
    interact={name=function(p) assert(p == entity); return path, 0x28, {{via=via, text=path}} end},
    damage={_pread=read, _pflush=function() end},
    entity={components=function(p) assert(p == entity); return parts end},
}
package.loaded.rsmm = R
package.loaded.probe_guard = {ready=function() return ready, "inactive" end}
local m = require "map_probe"
local marker, state = "oCDtEntityCpntMinimapMarker", "oCEntityCpntState"
local big = component(1, "Hero Presence Big Minimap Marker", marker)
local small = component(2, "Hero Presence Small Minimap Marker", "ns::" .. marker)
local display = component(3, "State Minimap Marker Displayed", state)
component(4, "State Hero Presence Detected", "other")
component(5, "Minimap Big Marker Texture Value", state)
local function row()
    local r = {}
    m.attach(r)
    return r
end
local function ask() return m.target(dispatcher, 1, entity) end
local function emit(kind, id, _, _, info)
    assert(id == 1 or id == 2)
    if kind == "lost" then assert(not info); return end
    assert(kind == "state" and info.name == "Baba_Yaga_Eye")
    assert(info.bits == "big+,small-,display+")
end

assert(m.target(dispatcher, 1).status == "uncalibrated")
ready = false
assert(ask().status == "inactive")
ready = true
assert(m.target(1, 1, entity).status == "dispatcher")
assert(m.target(dispatcher, 1, entity+8).status == "target")
local result = ask()
assert(result.name == "Baba_Yaga_Eye" and result.bits == "big-,small-,display-")
assert(result.position == "7.25,0.00,-39.00")
assert(row().map_probe_owners == 1 and row().map_probe_scans == 1)
assert(m.target("0x100200", 1).status == "tracking" and row().map_probe_scans == 1)
m.refresh(error)
mem[big+0x64], mem[display+0x64] = 0x18, 8
m.refresh(emit)
assert(row().map_probe_states == "1:big+,small-,display+" and row().map_probe_changes == 1)
m.refresh(error)
mem[small+8] = entity + 8
m.refresh(emit)
assert(not row().map_probe_states and row().map_probe_lost == 1)
mem[small+8] = entity
assert(m.target("0x100200", 2).bits == "big+,small-,display+")
mem[array] = small
m.refresh(emit)
assert(row().map_probe_lost == 2)
mem[array] = big
assert(m.target(dispatcher+8, 1, entity).status == "conflict")
assert(ask().status == "conflict")
m.reset()
assert(row().map_probe_scans == 0 and not row().map_probe_states)
assert(m.target(dispatcher, 1).status == "uncalibrated")

-- Missing, malformed and ambiguous evidence must never imply a hidden icon.
via = nil
put_float(entity+0x2e0, 0/0)
classes[small], classes[big] = "other", "other"
result = ask()
assert(result.status == "no_marker" and not result.bits and not result.name and not result.position)
classes[small], classes[big] = marker, marker
component(6, "Minimap Big Marker", marker)
assert(ask().status == "ambiguous")
R.entity.components = function() error("unavailable") end
assert(ask().status == "unreadable")
for i=1,100 do ask() end
assert(row().map_probe_scans == 96 and ask().status == "limit")

-- Exercise the observer through the same map callbacks used in a real run.
m.reset()
parts[6], mem[entity+0x198], via = nil, 5, "oCEntitySettings"
R.entity.components = function(p) assert(p == entity); return parts end
local generated, request, hooks = nil, nil, {}
R.on = function(k, cb) hooks[k] = cb end
R.poi = {
    placed=function() return {{name="Tower", entity=1, pos={1,2,3}}}, 0 end,
    on_generated=function(cb) generated=cb; return true end,
}
R.interact.on = function(_, cb) request=cb end
R.log = function() end
local map = require "placements"
map.start()
generated(123)
local function capture()
    local snapshot = {}
    map.attach(snapshot)
    return snapshot
end
map.observe({event="gameplay:CROWS_MAP_REVEAL"}, {dispatcher="0x100200", seq=1})
request{entity=entity, dispatcher=dispatcher, seq=2, pos={1,2,3}}
map.observe({event="gameplay:LOCAL_INTERACTION_SUCCESS"}, {dispatcher="0x100200",seq=3})
local s = capture()
assert(s.map_prior_reveal_matches == 1 and s.map_probe_owners == 1)
assert(s.map_signals:find("reveal:1:1:1:uncalibrated", 1, true))
assert(s.map_signals:find("request:1:2:1:tracking:Baba_Yaga_Eye", 1, true))
assert(s.map_signals:find("visit:1:3:1:tracking:Baba_Yaga_Eye", 1, true))
mem[small+0x64] = 8
map.refresh()
s = capture()
assert(s.map_probe_changes == 1 and s.map_probe_states == "1:big+,small+,display+")
assert(s.map_signals:find("state:1:", 1, true))
ready = false
map.refresh()
s = capture()
assert(s.map_probe_lost == 1 and s.map_probe == "inactive" and not s.map_probe_states)
assert(s.map_signals:find("lost:1:", 1, true))
hooks["gameplay:GAME_END_NEXT_CHAPTER"]()
generated(124)
assert(not capture().map_signals and capture().map_probe_owners == 0)
