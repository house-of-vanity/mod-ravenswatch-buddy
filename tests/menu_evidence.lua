package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local calls = 0
local R = {debug={}, ui={open=function() return {{ptr=12, class="SelectionMenu"}} end}}
package.loaded.rsmm = R
local evidence = require "menu_evidence"
local menu = {class="SelectionMenu"}
evidence.sample(menu, 10)
assert(menu.references == "unavailable")
R.debug.strings = function(ptr, opts)
    calls = calls + 1
    assert(opts.log == false)
    if ptr == 10 then return {} end
    return {{off=8,text="private"}, {off=16,text="Refugee_Scenario_Man_2"},
        {off=24,text="Damage_Attack.entity.ot"}, {off=32,text="Refugee_Scenario_Man_999"}}
end
evidence.sample(menu, 10)
assert(menu.references == "no_known_ids")
evidence.refresh(menu)
evidence.refresh(menu)
assert(calls == 2 and menu.references == "16=Refugee_Scenario_Man_2;24=Damage_Attack")
R.debug.strings = function() error("unsupported") end
evidence.sample(menu, 12)
assert(menu.references == "inspection_error")
