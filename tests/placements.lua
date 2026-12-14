package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local logs, callback = {}, nil
local R = {log=function(...) logs[#logs+1] = table.concat({...}, " ") end}
package.loaded.rsmm = R
local m = require "placements"
local function status()
    local row = {}
    m.attach(row)
    return row.map_observer, row.map_generation
end
m.start()
assert(status() == "unavailable")
local tiles = {{name="Altar", entity=123456, pos={0, 0, -22}}, {name="Camp"}}
R.poi = {
    on_generated=function(cb) callback=cb; return true end,
    placed=function() return tiles, 3 end,
}
m.start()
assert(status() == "armed")
callback(42)
tiles[1].pos[3] = 77
assert(#logs == 2)
m.flush()
m.flush()
assert(#logs == 5 and logs[3]:find("named 2 misses 3"))
assert(logs[4]:find("spawned 0.00,0.00,-22.00 Altar",1,true))
assert(logs[5]:find("chosen ? Camp",1,true))
R.poi.placed = function() error("unavailable") end
callback(43)
assert(status() == "read_failed")
m.flush()
assert(#logs == 5)

local function reveal(handle)
    local e = {event="gameplay:CROWS_MAP_REVEAL"}
    m.observe(e, {dispatcher=handle})
    assert(e.dispatcher == nil and e.generation == 2)
    return e
end
assert(reveal("0x00Ab").dispatcher_label == 1)
assert(reveal("0xAB").dispatcher_label == 1)
assert(reveal("0xba").dispatcher_label == 2)
assert(not reveal("0x0").dispatcher_label)
assert(reveal(nil).reveal_index == 5)
local ping = {event="gameplay:MINIMAP_PING"}
m.observe(ping, {dispatcher="0xba"})
assert(ping.dispatcher_label == 2 and not ping.reveal_index)
local row = {}
m.attach(row)
assert(row.map_reveal_events == 5 and not row.map_named_tiles)
R.poi.placed = function() return tiles, 1 end
callback(44)
m.attach(row)
assert(row.map_named_tiles == 2 and row.map_misses == 1 and row.map_reveal_events == 0)
