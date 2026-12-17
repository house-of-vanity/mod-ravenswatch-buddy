local M = {}
local timeout = 15
local outcome, ended, terminal, ready_until, was_menu
local pages, score_until, returned, confirmed

function M.reset()
    outcome, ended, terminal, ready_until, was_menu = nil, false, nil, nil, false
    pages, score_until, returned, confirmed = {}, nil, false, false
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

function M.finish(ev)
    if ev and ev.reason == "menu" then
        -- A sequence is conclusive only if the results book also appears.
        ended = outcome ~= nil
        return
    end
    ended = true
end

local function result_page(class)
    return class == "ScorePage" or class == "ResultStatsPage" or class == "RecapPage"
end

local function menu_page(class)
    return class == "MainMenu" or class == "PlayPage"
end

function M.ui(event, class)
    if event == "ui:open" then
        if result_page(class) then
            confirmed = true
            pages[class], score_until, returned, was_menu = true, nil, false, false
        elseif menu_page(class) or class == "LoadingScreen" then
            pages, score_until, returned, confirmed = {}, nil, true, false
        end
    elseif event == "ui:close" and result_page(class) then
        pages[class] = nil
        if not next(pages) and not terminal then confirmed = false end
    end
end

-- Poll only when the page-open event was missed. MainMenu can sit behind ScorePage.
function M.refresh(ui, now)
    if confirmed or not terminal or returned then return end
    if not ui or not ui.open then return end
    local ok, open = pcall(ui.open)
    if not ok or type(open) ~= "table" then return end
    local menu = false
    for _, page in ipairs(open) do
        if result_page(page.class) then
            pages[page.class], score_until, was_menu = true, now + timeout, false
            return
        end
        if menu_page(page.class) then menu = true end
    end
    if menu then M.ui("ui:open", "MainMenu") end
end

function M.status(game, now)
    if game.cached("is_in_loading_screen") == 1 then
        ready_until = nil
        return
    end
    local menu = game.cached("is_in_main_menu") == 1
    if confirmed and (ended or terminal) then return terminal or outcome or "finished" end
    if terminal and not returned and (menu or next(pages)) then
        score_until = score_until or now + timeout
        if now < score_until then return terminal or outcome or "finished" end
        return
    end
    if menu then
        if not was_menu then
            was_menu, ready_until = true, now + timeout
        end
        if ready_until and now < ready_until then return "ready", terminal end
        return
    end
    was_menu, ready_until = false, nil
end

M.reset()
return M
