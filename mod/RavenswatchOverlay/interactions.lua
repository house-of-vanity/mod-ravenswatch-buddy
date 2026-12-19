local R = require "rsmm"
local screens = require "screens"
local M = {}
local pending, validation

function M.reset()
    pending, validation = nil, nil
    screens.interaction(nil, true)
end

local function resource(entity, strict)
    -- Passing the event itself lets the SDK fall back to the actor.
    local ok, path, off, hits = pcall(R.interact.name, entity)
    if not ok or type(path) ~= "string" then return end
    local name = path:match("([^/\\]+)$")
    name = name and name:gsub("%.entity%.ot$", "")
    if not name or #name > 120 or not name:match("^[%w_ '%.%-]+$") then return end
    local id = name:gsub("[' ]+", "_")
    if id:lower():match("^hero_") then return end
    if strict or id:match("^Refugee_Scenario_") then
        local hit = type(hits) == "table" and hits[1]
        if not (hit and hit.via and hit.text == path and off == 0x28) then return end
    end
    return id
end

local function recent(sample, now)
    return sample and now >= sample.time and now - sample.time <= 2
end

local function request(ev, now)
    local validated = validation
    M.reset()
    local target, actor, dispatcher = ev.entity, ev.interactor, ev.dispatcher
    if not target or target == 0 or target == actor then return end
    if not dispatcher then return resource(target) end
    local player = R.give and R.give.hero and R.give.hero()
    local offset = dispatcher - target
    -- A local outcome can be dispatched on the hero rather than the target.
    -- Require independent validation of both ends before bridging dispatchers.
    local local_actor = player and actor and player - actor == offset
        and offset > 0 and offset <= 0x4000 and offset % 8 == 0
        and recent(validated, now) and validated.dispatcher == player
    pending = {time=now, target=target, dispatcher=dispatcher, actor=actor,
        player=local_actor and player or nil, name=resource(target), position=ev.pos ~= nil}
    return pending.name
end

local function outcome(ev, now)
    local p = pending
    if not p then return end
    if not recent(p, now) or (ev.entity and ev.entity ~= p.target)
        or (ev.interactor and ev.interactor ~= p.actor) then
        M.reset()
        return
    end
    if ev.dispatcher == p.dispatcher then return p.name, "target" end
    if ev.phase == "local_success" and p.player and ev.dispatcher == p.player
        and R.give.hero() == p.player then return p.name, "actor" end
    M.reset()
end

function M.observe(ev)
    local phase, now = ev.phase, os.time()
    if phase == "validate" then
        validation = {dispatcher=ev.dispatcher, time=now}
        return
    end
    if phase == "failed" or phase == "canceled" or phase == "reject" then
        M.reset()
        return
    end
    local source, match
    if phase == "request" then
        source = request(ev, now)
    elseif phase == "local_success" or phase == "success" then
        local requested = pending ~= nil
        source, match = outcome(ev, now)
        -- Some selection menus have only a success phase. Use a typed
        -- target if provided, never an actor, nearby string or dispatcher.
        local direct
        if not requested and ev.entity and ev.entity ~= 0 and ev.entity ~= ev.interactor
            and R.game and R.game.cached and R.game.cached("game_session_size") == 1
            and R.game.cached("hero_count") == 1 then
            direct = resource(ev.entity, true)
            if direct and direct:match("^Refugee_Scenario_") then
                source, match = direct, "target"
            end
        end
        if phase == "local_success" or (direct and source) then
            screens.interaction(source)
        end
    else return end
    R.log("[buddy] interaction", phase, ev.seq or 0, source or "unresolved", match or "-")
    screens.trace_interaction(phase, source, match, pending)
    if phase == "success" then pending = nil end
end

if R.interact and R.interact.on and R.interact.name then R.interact.on("*", M.observe) end
R.on("gameplay:MAP_GENERATION_DONE", M.reset)
R.on("gameplay:GAME_END_NEXT_CHAPTER", M.reset)
R.on("ui:open", function(ev)
    if ev.kind == "loading" or ev.class == "MainMenu" then M.reset() end
end)
return M
