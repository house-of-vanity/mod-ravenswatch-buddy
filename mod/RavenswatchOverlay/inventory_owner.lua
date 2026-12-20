local party = require "party"
-- Compare callback owners with the last local controller that supplied a
-- talent roster. Never dereference a remembered address or publish it.
local R = require "rsmm"
local M = {}
local owner, chapter, checks
local local_only = {local_only = true}

function M.reset()
    owner, chapter, checks = nil, nil, nil
end

local function solo_chapter()
    local cached = R.game and R.game.cached
    if party.size() or not cached or (R.game.keys and not R.game.keys.game_session_size)
        or not R.run.playing() or cached("hero_count") ~= 1
        or cached("game_session_size") ~= 1 or cached("is_in_loading_screen") ~= 0
        or cached("is_in_main_menu") ~= 0 then return end
    return cached("current_chapter")
end

function M.confirm(controller)
    local ch = solo_chapter()
    if ch and controller and controller ~= 0 and R.entity.hero(local_only) == controller then
        if owner ~= controller or chapter ~= ch then checks = {} end
        owner, chapter = controller, ch
    else
        M.reset()
    end
end

function M.current(current)
    if owner then
        if solo_chapter() ~= chapter then M.reset()
        elseif not current then return owner, checks
        elseif current ~= owner then
            -- A projectile can temporarily replace the SDK's hero. A different
            -- controller with a working health mirror must establish its own roster.
            local max = R.hp and R.hp.max and R.hp.max()
            if not max or max <= 0 then return owner, checks end
            M.reset()
        end
    end
    return current, checks
end

function M.matches(controller)
    return controller and controller ~= 0 and controller == M.current(party.hero())
end

return M
