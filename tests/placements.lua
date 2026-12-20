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
local handlers, request = {}
R.on = function(k,cb) handlers[k] = cb end
R.interact = {on=function(k,cb) assert(k == "request"); request=cb end}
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

local function read()
    local sample = {}
    m.attach(sample)
    return sample
end
local function event(name)
    local e = {event="gameplay:" .. name}
    m.observe(e, {dispatcher="0x0010"})
    return e
end
event("CROWS_MAP_REVEAL")
request{entity=12, dispatcher=16, pos={0.3,0,77}}
assert(read().map_request_near_tile == 1 and read().map_request_label == 1)
assert(event("LOCAL_INTERACTION_SUCCESS").prior_reveal_index == 1)
assert(read().map_prior_reveal_matches == 1)
handlers["gameplay:REVEAL_TELEPORTER"]{dispatcher="0x10"}
assert(read().map_teleporter_reveal_label == 1 and not read().map_teleporter_activation)
handlers["gameplay:BEHAVIOUR_TELEPORTER_ACTIVATION"]{dispatcher="0x20"}
assert(read().map_teleporter_activation == 1 and read().map_teleporter_activation_label == 2)
tiles[2] = {entity=888, pos={0.2,0,77}}
callback(45)
request{entity=13, dispatcher=16, pos={0.3,0,77}}
assert(not read().map_request_near_tile and not read().map_teleporter_activation)
assert(not event("LOCAL_INTERACTION_SUCCESS").prior_reveal_index)
handlers["menu:enter"]()
assert(not read().map_named_tiles and not read().map_request_label)

-- Initial reveals survive menu bursts even before a player snapshot exists.
callback(46)
for i = 1, 4 do
    m.observe({event="gameplay:CROWS_MAP_REVEAL"}, {dispatcher=i*16, seq=60+i})
end
for i = 1, 20 do m.observe({event="ui:open"}, {}) end
local batch = read()
assert(batch.map_signal_count == 4 and batch.map_signal_drops == 0)
assert(batch.map_signals:find("1:reveal:1:61:1:", 1, true))
assert(batch.map_signals:find("4:reveal:4:64:4:", 1, true))
assert(not batch.map_signals:find("0x", 1, true))
assert(read().map_signals == batch.map_signals and read().map_signals == batch.map_signals)
assert(not read().map_signals)
m.observe({event="gameplay:LOCAL_INTERACTION_SUCCESS"}, {dispatcher="0x0020", seq=100})
local visit = read()
assert(visit.map_signals:find("5:visit:2:100:2:", 1, true) and not visit.map_signals:find("reveal"))
for i=1,40 do event("CROWS_MAP_REVEAL") end
local burst = read()
assert(burst.map_signal_drops == 9 and burst.map_signal_count == 45)
assert(not burst.map_signals:find("visit"))
handlers["gameplay:GAME_END_NEXT_CHAPTER"]()
callback(47)
assert(not read().map_signals and read().map_signal_count == 0)
assert(not event("LOCAL_INTERACTION_SUCCESS").prior_reveal_index)
