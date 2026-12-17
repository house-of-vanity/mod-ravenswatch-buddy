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
results.ui("ui:close","ScorePage")
assert(status()=="finished")
results.ui("ui:close","ResultStatsPage")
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
results.ui("ui:open","MainMenu")
results.finish({reason="menu"})
assert(not status())
flags.is_in_main_menu=1
assert(status(10)=="ready" and status(24)=="ready" and not status(25))
flags.is_in_loading_screen=1
assert(not status(26))
flags.is_in_loading_screen,flags.is_in_main_menu=0,0
assert(not status(27))

for _, result in ipairs({"victory", "defeat"}) do
    results.reset()
    results.terminal(result)
    results.finish({reason="menu"})
    flags.is_in_main_menu=1
    assert(status(20)==result and status(34)==result and not status(35))
    results.ui("ui:open","MainMenu")
    local ready, outcome = status(36)
    assert(ready=="ready" and outcome==result)
    results.reset()
    results.signal(result)
    ready, outcome = status(22)
    assert(ready=="ready" and not outcome)
end

-- The engine can signal menu before opening the score page.
results.reset()
results.terminal("defeat")
results.finish({reason="menu"})
results.ui("ui:open","ScorePage")
assert(status(100)=="defeat")
local ui = {open=function() return {{class="MainMenu"}, {class="ScorePage"}} end}
for t=101,150 do
    results.refresh(ui,t)
    assert(status(t)=="defeat")
end
results.ui("ui:close","ScorePage")
results.ui("ui:open","ResultStatsPage")
assert(status(151)=="defeat")
results.ui("ui:open","MainMenu")
assert(status(152)=="ready" and not status(167))

results.reset()
results.terminal("victory")
assert(status(200)=="victory")
results.refresh({open=function() error("unavailable") end},210)
results.refresh({open=function() return {} end},212)
assert(status(214)=="victory" and not status(215))
results.reset()
flags.is_in_main_menu=0
assert(not status(216))

-- Recover missed page events from the live list.
results.reset()
flags.is_in_main_menu=1
results.terminal("victory")
results.refresh(ui,300)
assert(status(301)=="victory")
results.refresh({open=function() return {{class="MainMenu"}} end},302)
assert(status(302)=="ready")

-- The book switches from score and recap to PlayPage without reopening MainMenu.
results.reset()
results.terminal("defeat")
results.ui("ui:open","ScorePage")
results.finish({reason="menu"})
for t=0,322 do
    results.refresh(ui,t)
    assert(status(t)=="defeat")
end
results.ui("ui:open","RecapPage")
results.ui("ui:close","ScorePage")
assert(status(323)=="defeat")
results.ui("ui:close","RecapPage")
assert(status(600)=="defeat")
results.ui("ui:open","PlayPage")
assert(status(601)=="ready" and not status(616))

-- PlayPage also clears a result if the page close event was missed.
results.reset()
results.terminal("victory")
results.ui("ui:open","ScorePage")
results.ui("ui:open","PlayPage")
assert(status(340)=="ready")

-- Unknown progression pages may outlive the results book.
for _, outcome in ipairs({"victory", "defeat"}) do
    results.reset()
    results.terminal(outcome)
    results.ui("ui:open","ScorePage")
    results.finish({reason="menu"})
    results.ui("ui:open","ResultStatsPage")
    results.ui("ui:close","ResultStatsPage")
    assert(status(1)==outcome)
    results.ui("ui:open","RecapPage")
    results.ui("ui:close","ScorePage")
    results.ui("ui:close","RecapPage")
    results.ui("ui:open","SyntheticProgressionPage")
    results.refresh({open=function() return {{class="MainMenu"}} end},60)
    assert(status(60)==outcome)
    results.ui("ui:close","SyntheticProgressionPage")
    results.ui("ui:open","PlayPage")
    assert(status(61)=="ready" and not status(76))
end

-- A chapter victory sequence alone must not end the run on the way to the epilogue.
flags.is_in_main_menu=0
results.reset()
results.signal("victory")
results.finish({reason="menu"})
assert(not status())
results.reset() -- MAP_GENERATION_DONE
assert(not status())
results.terminal("defeat")
results.ui("ui:open","ScorePage")
assert(status()=="defeat")

-- The results book confirms a sequence even if run:end arrived first.
results.reset()
results.signal("victory")
results.finish({reason="menu"})
results.ui("ui:open","ScorePage")
flags.is_in_main_menu=1
assert(status()=="victory")
