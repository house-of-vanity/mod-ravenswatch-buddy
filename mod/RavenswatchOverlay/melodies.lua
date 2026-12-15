local M = {}
local completed, pending, uncertain, notice
function M.reset()
    completed, pending, uncertain, notice = {}, nil, nil, nil
end
M.reset()

function M.observe(event, ev)
    if event == "gameplay:REMOVE_MELODY" then
        -- The generic removal event does not identify which effect was lost.
        completed, pending, uncertain, notice = {}, nil, true, nil
    elseif event == "gameplay:CHOOSE_MELODY" then
        uncertain = true
    elseif ev.type == "melody" then
        local name = ev.event_name
        if type(name) ~= "string" or not name:match("^[%w_&]+_Melody$") then
            if event == "event_end" then uncertain = true end
            return
        end
        if event == "event_start" then
            pending = name
        elseif event == "event_end" then
            if pending == name then pending = nil end
            if ev.status == "success" then
                if not completed[name] then
                    notice = { name = name, remaining = 5 }
                    completed[name] = true
                end
            elseif ev.status ~= "failed" then
                uncertain = true
            end
        end
    end
end

function M.attach(row, interval)
    row.melody_seen = uncertain
    row.pending_melody = pending
    -- Count only gameplay samples where the HUD can show the notice.
    if notice and not row.selection_blocked and not row.selection_screen
        and row.shop ~= 1 and row.skill_menu ~= 1 and row.item_menu ~= 1 then
        row.melody_notice = notice.name
        notice.remaining = notice.remaining - interval
        if notice.remaining <= 0 then notice = nil end
    end
    local names = {}
    for name in pairs(completed) do names[#names + 1] = name end
    if #names > 0 then
        table.sort(names)
        row.completed_melodies = table.concat(names, "|")
    end
end

return M
