local M = {}
local chapter, boss, remaining, used, activated

function M.reset()
    chapter, boss, remaining, used, activated = nil, nil, nil, nil, nil
end

function M.observe(event)
    if event == "hourglass" then
        -- Bind on publication, even if the player beat the first sample.
        activated = true
    elseif event == "gameplay:BOSS_DEFEATED" then
        boss, remaining = chapter, nil
    end
end

function M.attach(row, untimed)
    local ch = row.chapter
    if not ch then return end
    if activated then
        used, activated = ch, nil
    end
    chapter = ch
    local timer = row.current_hourglass_time
    -- If the previous map ratio is unavailable, use the first post-boss sample.
    if boss == ch and remaining == nil then
        remaining = not untimed and row.is_in_overtime == 0 and type(timer) == "number"
            and timer > 0 and timer < math.huge and timer or 0
    end
    if untimed or ch == 0 or row.is_in_safe_zone ~= 1 or row.is_in_boss_fighting == 1 then return end
    row.hourglass_used = used == ch
    if boss == ch - 1 and remaining and remaining > 0 then
        row.previous_hourglass_time = remaining
    end
end

return M
