package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local R = {}
package.loaded.rsmm = R
local function load_markers()
    package.loaded.marker_trace = nil
    return require "marker_trace"
end
local function snapshot(m)
    local row = {}
    m.attach(row)
    return row
end

-- SDK 69 has neither named entity parts nor additive watches.
local m = load_markers()
m.generated({{entity=100}}, 1)
m.target(100, 1, 1)
assert(next(snapshot(m)) == nil)
m.reset()

local parts, classes, watched, events, calls = {}, {}, {}, {}, 0
local function component(owner, ptr, name, class)
    parts[owner] = parts[owner] or {}
    table.insert(parts[owner], {name=name, ptr=ptr})
    classes[ptr] = class
end
R.entity = {_parts=function(p)
    calls = calls + 1
    if p == 555 then error("unavailable") end
    return parts[p]
end}
R.ptr = {plausible=function(p) return type(p) == "number" and p > 0 end}
R.rtti = {name=function(p) return classes[p] end}
R.trace = {
    available=function() return true end,
    add=function(list)
        assert(#list == 1)
        local p = list[1]
        if watched[p.ptr] then return 0 end
        watched[p.ptr] = p.name
        return 1
    end,
    events=function() return events end,
    remove=function(ptrs)
        for _, p in ipairs(ptrs) do watched[p] = nil end
    end,
}
local function emit(name, on)
    events[#events+1] = {seq=#events+1, on=on, name=name}
end
local marker, state = "oCDtEntityCpntMinimapMarker", "oCEntityCpntState"
component(1, 10, "State Minimap Marker Displayed", state)
component(1, 11, "Minimap Big Marker", "Not" .. marker)
component(2, 20, "Minimap Big Marker", marker)
component(2, 21, "Minimap Small Marker", marker)
component(2, 22, "State Teleporter Activated", state)
component(2, 23, "State Hero Presence Detected", "other")
component(2, 24, "Can Reveal Marker Condition", state)
component(3, 30, "Hero Presence Big Minimap Marker", "oe::dt::" .. marker)
component(3, 31, "Hero Presence Small Minimap Marker", marker)
component(3, 32, "State Minimap Marker Displayed", state)
component(3, 33, "State Hero Presence Detected", state)
component(4, 40, "Minimap Big Marker", marker)
component(4, 41, "Minimap Big Marker", marker)
watched[22] = "someone else"
emit("buddy.1.tile3.big", true)
m = load_markers()
m.generated({{entity=555}, {entity=1}, {entity=2}, {entity=4}}, 1)
assert(not watched[10] and not watched[11] and not watched[40] and not watched[41])
assert(not watched[23] and not watched[24] and watched[22] == "someone else")
assert(snapshot(m).marker_watches == 2 and snapshot(m).marker_changes == 0)
m.target(3, 3, 2)
m.target(3, "0x1234", 1)
assert(not watched[30])
m.target(3, 3, 1)
m.target(3, 3, 1)
assert(snapshot(m).marker_targets_sampled == 1)
emit(watched[20], true)
emit(watched[22], false)
emit("0xdeadbeef", true)
emit(watched[21], false)
emit(watched[33], true)
emit(watched[32], false)
local row = snapshot(m)
assert(row.marker_watches == 6 and row.marker_changes == 4)
assert(row.marker_transitions == "tile3.big+|tile3.small-|target3.detected+|target3.display-")
assert(not snapshot(m).marker_transitions)
for _ = 1, 100 do emit(watched[31], false) end
row = snapshot(m)
assert(row.marker_trace_gap and row.marker_changes == 68)
m.reset()
assert(watched[22] == "someone else" and not watched[20] and not watched[30])
assert(next(snapshot(m)) == nil)

-- An external trace restart may reuse pointers. Never remove its watches.
m.generated({{entity=3}}, 2)
events, watched = {}, {[30]="other trace"}
m.reset()
assert(watched[30] == "other trace")

-- Bound generation and interaction inspection even when no owners match.
local many = {}
for i = 1, 512 do many[i] = {entity=i} end
calls = 0
m.generated(many, 3)
for i = 1, 512 do m.target(1000+i, i, 3) end
assert(calls == 24)
m.reset()
R.trace.available = function() error("unavailable") end
m = load_markers()
m.generated(many, 4)
assert(calls == 24 and next(snapshot(m)) == nil)
