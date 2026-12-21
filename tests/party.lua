package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local scene = {hero_count=2, game_session_size=2, current_chapter=0, is_connected_to_session=1}
local me, friend = "Private name", "Hidden ally"
local members = {{name=friend, hero_id=9}, {name=me, hero_id=10}}
local board = {{slot=2, player=friend, is_local=false}, {slot=1, player=me, is_local=true}}
local R = {
    game={cached=function(k) return scene[k] end},
    run={playing=function() return true end},
    player={name=function() return me end},
    entity={hero=function(opts) if not opts then return 42 end end},
    damage={board=function() return board end},
    lobby={members=function() return members end,
        hero_name=function(n) return ({[9]="Romeo",[10]="Juliet",[0]="Red",[3]="Snow_Queen"})[n] end}
}
package.loaded.rsmm = R
local party = require "party"
local owner = require "inventory_owner"
local function read(refresh)
    if refresh ~= false then party.refresh() end
    local row = {party_1_slot=2, party_2_slot=3, chapter=scene.current_chapter}
    party.attach(row)
    return row
end
assert(not party.hero() and not owner.matches(42))
R.entity.hero = function() return 7 end
assert(owner.matches(7) and not owner.matches(42))
local row = read()
assert(row.roster_status=="matched" and row.lobby_self=="Juliet"
    and row.lobby_allies=="Romeo" and row.party_1_pick=="Romeo")
assert(row.recorder_name == me and row.lobby_ally_1_name == friend)
assert(row.lobby_ally_1_pick == "Romeo" and row.lobby_ally_1_slot == 2)
R.entity.hero = function() return 8 end
assert(read(false).roster_status == "uncertain")
assert(read().party_1_pick == "Romeo")
R.entity.hero = function() return 7 end
members[1], members[2] = members[2], members[1]
assert(read().lobby_ally_1_name == friend)
members[1], members[2] = members[2], members[1]
board[1], board[2] = board[2], board[1]
assert(read().party_1_pick=="Romeo")
board[1].slot = 2
assert(read().roster_status == "ambiguous")
board[1].slot, board[1].player = 1, friend
assert(read().roster_status == "ambiguous")
board[1].player = me
board[2].label_guess = true
row = read()
assert(not row.party_1_pick and not row.lobby_ally_1_slot and row.lobby_ally_1_name == friend)
board[2].label_guess, board[2].pending = false, true
assert(not read().party_1_pick)
board[2].pending = false
scene.is_connected_to_session = 0
row = read(false)
assert(not row.party_1_pick and not row.recorder_name and not row.lobby_ally_1_name)
scene.is_connected_to_session = 1
scene.current_chapter = 1
assert(not read(false).lobby_allies)
members[1].name = me
row = read()
assert(row.roster_status=="ambiguous")
assert(not row.recorder_name and not row.lobby_ally_1_name)
for _, invalid in ipairs({"", "  ", "stray\nline", string.rep("a",129), "\255"}) do
    members[1].name = invalid
    assert(not read().lobby_ally_1_name)
end
members[1].name, members[1].hero_id = "Álex | 赤", -1
row = read()
assert(row.lobby_ally_1_name=="Álex | 赤" and not row.lobby_ally_1_pick and not row.party_1_pick)
members[1].name, members[1].hero_id = friend, 9
members[3] = {name="Another", hero_id=0}
members[4] = {name="Last", hero_id=3}
assert(not read().lobby_allies)
scene.hero_count, scene.game_session_size = 4, 4
board[3] = {slot=3, player="Last", is_local=false}
row = read()
assert(row.party_2_pick=="The Snow Queen" and row.lobby_allies=="Romeo|Scarlet|The Snow Queen")
assert(row.lobby_ally_1_name=="Another" and not row.lobby_ally_1_slot)
assert(row.lobby_ally_2_name==friend and row.lobby_ally_2_slot==2)
assert(row.lobby_ally_3_name=="Last" and row.lobby_ally_3_slot==3)
board[3].slot = 2
row = read()
assert(not row.party_1_pick and not row.lobby_ally_2_slot and not row.lobby_ally_3_slot)
R.damage.board = function() error("unavailable") end
assert(not read().party_1_pick)
R.damage = nil
row = read()
assert(row.roster_status=="lobby" and row.lobby_ally_1_name=="Another" and not row.lobby_ally_1_slot)
R.lobby = nil
assert(read().roster_status=="unavailable")
scene.hero_count, scene.game_session_size = nil, nil
party.clear()
assert(read().roster_status == "uncertain")
scene.hero_count, scene.game_session_size = 1, 1
R.entity.hero = function(opts) if opts and opts.local_only then return 0 end return 42 end
row = read()
assert(row.party_run and row.roster_status == "uncertain" and not row.recorder_name)
assert(not party.hero() and not owner.matches(42))
party.reset()
assert(party.hero() == 42)
row = read()
assert(not row.roster_status and not row.recorder_name and not row.lobby_ally_1_name)
party.report(2)
assert(read().roster_status=="uncertain")
party.reset()
assert(not party.size())
