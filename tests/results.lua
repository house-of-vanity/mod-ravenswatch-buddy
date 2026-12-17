package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local results = require "results"
local flags = {}
local game = {cached=function(k) return flags[k] end}
local function status(t) return results.status(game,t or 1) end

-- A sequence alone can also be the end of a chapter.
results.signal("victory")
assert(not status())
results.reset()
results.ui("ui:open","ScorePage")
assert(not status())
results.finish({})
assert(status()=="finished")
results.ui("ui:open","ResultStatsPage")
assert(not status())

for _, outcome in ipairs({"victory","defeat"}) do
    results.reset()
    results.signal(outcome)
    results.ui("ui:open","ScorePage")
    results.finish({})
    assert(status()==outcome)
    results.ui("ui:close","ScorePage")
    assert(not status())
end

results.reset()
results.signal("victory")
results.signal("defeat")
results.finish({})
results.ui("ui:open","ScorePage")
assert(status()=="finished")
results.finish({reason="menu"})
assert(not status())
flags.is_in_main_menu=1
assert(status(10)=="ready" and status(14)=="ready" and not status(15))
flags.is_in_loading_screen=1
assert(not status(16))
flags.is_in_loading_screen,flags.is_in_main_menu=0,0
assert(not status(17))

for _, result in ipairs({"victory", "defeat"}) do
    results.reset()
    results.terminal(result)
    results.finish({reason="menu"})
    flags.is_in_main_menu=1
    local ready, outcome = status(20)
    assert(ready=="ready" and outcome==result)
    results.reset()
    results.signal(result)
    ready, outcome = status(22)
    assert(ready=="ready" and not outcome)
end
