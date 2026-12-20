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
    for _, v in pairs(row) do assert(v ~= me and v ~= friend) end
    return row
end
assert(not party.hero() and not owner.matches(42))
R.entity.hero = function() return 7 end
assert(owner.matches(7) and not owner.matches(42))
local row = read()
assert(row.roster_status=="matched" and row.lobby_self=="Juliet"
    and row.lobby_allies=="Romeo" and row.party_1_pick=="Romeo")
party.include_recorder(row)
assert(row.recorder_name == me)
for k, v in pairs(row) do assert(v ~= friend and (v ~= me or k == "recorder_name")) end
assert(not read().recorder_name)
board[1], board[2] = board[2], board[1]
assert(read().party_1_pick=="Romeo")
board[2].label_guess = true
assert(not read().party_1_pick)
board[2].label_guess, board[2].pending = false, true
assert(not read().party_1_pick)
board[2].pending = false
scene.is_connected_to_session = 0
assert(not read(false).party_1_pick)
scene.is_connected_to_session = 1
scene.current_chapter = 1
assert(not read(false).lobby_allies)
members[1].name = me
row = read()
assert(row.roster_status=="ambiguous")
party.include_recorder(row)
assert(not row.recorder_name)
members[1].name = friend
members[3] = {name="Another", hero_id=0}
members[4] = {name="Last", hero_id=3}
assert(not read().lobby_allies)
scene.hero_count, scene.game_session_size = 4, 4
board[3] = {slot=3, player="Last", is_local=false}
row = read()
assert(row.party_2_pick=="The Snow Queen" and row.lobby_allies=="Romeo|Scarlet|The Snow Queen")
board[3].slot = 2
assert(not read().party_1_pick)
R.damage.board = function() error("unavailable") end
assert(not read().party_1_pick)
R.damage = nil
assert(read().roster_status=="lobby")
R.lobby = nil
assert(read().roster_status=="unavailable")
scene.hero_count, scene.game_session_size = 1, 1
row = read()
party.include_recorder(row)
assert(not row.roster_status and not row.recorder_name)
party.report(2)
assert(read().roster_status=="uncertain")
party.reset()
assert(not party.size())
