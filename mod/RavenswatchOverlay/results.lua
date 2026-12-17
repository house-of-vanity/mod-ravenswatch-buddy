local M = {}
local outcome, ended, score, ready_until, was_menu, terminal

function M.reset()
    terminal = nil
    outcome, ended, score, ready_until, was_menu = nil, false, false, nil, false
end

function M.signal(value)
    if not ended then
        if outcome and outcome ~= value then outcome = "finished" else outcome = value end
    end
end

-- Keep explicit end events through a skipped score page.
function M.terminal(value)
    if terminal and terminal ~= value then terminal = "finished" else terminal = value end
    M.signal(value)
end

local function menu_reset()
    local result = terminal
    M.reset()
    terminal = result
end

function M.finish(ev)
    if ev and ev.reason == "menu" then menu_reset(); return end
    ended = true
end

function M.ui(event, class)
    if event == "ui:open" then
        if class == "ScorePage" then score = true
        elseif class == "ResultStatsPage" or class == "LoadingScreen" then score = false end
    elseif event == "ui:close" and class == "ScorePage" then
        score = false
    end
end

function M.status(game, now)
    if game.cached("is_in_loading_screen") == 1 then
        ready_until = nil
        return
    end
    if game.cached("is_in_main_menu") == 1 then
        if not was_menu then
            menu_reset()
            was_menu, ready_until = true, now + 5
        end
        if ready_until and now < ready_until then return "ready", terminal end
        return
    end
    was_menu, ready_until = false, nil
    if ended and score then return outcome or "finished" end
end

M.reset()
return M
