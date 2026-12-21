package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local hero, owner, entity, skill = 100000, 100000, 200000, 300000
local scene = {hero_count=1, game_session_size=1, current_chapter=1,
    is_in_loading_screen=0, is_in_main_menu=0}
local mem = {[owner+8]=entity, [owner+0x1020]=skill, [skill+8]=entity,
    [skill+0x78]=owner, [skill+0x68]=400000, [400000]=4}
local R = {
    game={cached=function(key) return scene[key] end},
    run={playing=function() return true end},
    entity={hero=function() return hero end, _is_local=function(p) return p==owner end,
        _is_hero_object=function(p) return p==owner end},
    hp={max=function() return 289 end},
    interact={name=function() return "Hero_SunWukong_Dragon.entity.ot" end},
    ptr={plausible=function(n) return n>0 end, has_vtable=function(p) return p==skill end},
    damage={_pread=function(p) return mem[p] or 0 end, _pflush=function() end},
}
package.loaded.rsmm = R
package.loaded.probe_guard = {ready=function() return true end}
local inventory = require "inventory_owner"
local probe = require "wukong_probe"
local function attack(slot, local_hit)
    inventory.hit({source="hero-stats",kind="dealt",slot=slot,is_local=local_hit,damage_kind="attack"})
end
attack(1,true)
inventory.confirm(owner,true)
hero=200001
assert(inventory.current(hero)==owner and inventory.form(owner))
assert(inventory.matches(owner) and not inventory.matches(hero))
attack(2,true)
attack(1,false)
assert(inventory.form(owner))
attack(1,true)
assert(inventory.form(owner)==false and inventory.current(hero)==owner)
assert(inventory.form(owner)==false)
attack(2,true)
assert(inventory.form(owner))
inventory.returned()
assert(inventory.form(owner)==false)
-- One local player, no separate damage slot, transient counts at return.
scene.is_connected_to_session=0
for _, count in ipairs({0,2}) do
    hero=owner
    inventory.confirm(owner,true)
    hero=200001
    assert(inventory.current(hero)==owner and inventory.form(owner))
    scene.hero_count=count
    assert(not inventory.matches(owner) and not inventory.matches(hero))
    inventory.returned()
    inventory.confirm(hero,false)
    scene.hero_count=1
    assert(inventory.matches(owner) and not inventory.matches(hero))
    assert(inventory.form(owner)==false)
end
local known = {[skill]={name="Skill Controller Ultimate Power 2"}}
assert(probe.refresh(owner,known)[1].tier==4)
mem[skill+0x78]=hero
assert(not probe.refresh(owner,known))
mem[skill+0x78]=owner
mem[owner+0x1040]=skill
assert(not probe.refresh(owner,known))
mem[owner+0x1040]=0
local calls=0
R.damage._pflush=function() calls=calls+1; mem[400000]=calls end
assert(not probe.refresh(owner,known))
scene.game_session_size=2
assert(inventory.current(hero)==hero and not inventory.matches(owner))
scene.game_session_size=1
hero=owner
inventory.confirm(owner,true)
scene.current_chapter=2
hero=200002
assert(inventory.current(hero)==hero and inventory.form(owner)==nil)

-- Missing evidence cannot transfer ownership or override a known negative.
hero=owner
inventory.confirm(owner,true)
inventory.confirm(owner,false)
inventory.confirm(owner,nil)
hero=200003
assert(inventory.current(hero)==hero and not inventory.matches(owner))
hero=owner
inventory.confirm(owner,true)
hero=200004
inventory.confirm(hero,nil)
hero=200005
assert(inventory.current(hero)==hero and not inventory.matches(200004))
