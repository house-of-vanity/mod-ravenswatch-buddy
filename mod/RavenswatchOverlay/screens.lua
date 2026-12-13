-- Keep nested menus separate. A confirmed interaction belongs to its own screen.
local M = {}
local stack, pending, interaction = {}, nil, nil
local choices = { SelectionMenu = true, SandmanMenu = true, MagicMirrorMenu = true }
local blockers = { InventoryMenu = true, EscapeGameMenu = true, SocialOptionsMenu = true }
local hints = {
    ["gameplay:GRIMOIRE_QUEST_FINISHED"] = "grimoire",
    ["gameplay:WISHING_WELL_FILLED"] = "wishing_well",
    ["gameplay:STORY_QUEST_FINISHED"] = "story_quest",
}

function M.reset()
    stack, pending, interaction = {}, nil, nil
end

function M.interaction(name)
    interaction = name and {name = name, time = os.time()} or nil
end

function M.current()
    local top = stack[#stack]
    if top and choices[top.class] then return top end
end

function M.event(event, ev, serial)
    local current = M.current()
    local now = os.time()
    if event == "gameplay:GAME_END_NEXT_CHAPTER" or
        (event == "ui:open" and (ev.kind == "loading" or ev.class == "MainMenu")) then
        M.reset()
    elseif event == "ui:open" or event == "ui:close" then
        local class = ev.class
        if not (choices[class] or blockers[class] or ev.kind == "modal") then return end
        for i = #stack, 1, -1 do
            if stack[i].class == class then table.remove(stack, i); break end
        end
        if event == "ui:open" then
            local context
            if class == "SelectionMenu" and pending and now - pending.time <= 4 then
                context = pending.name
            end
            local source = interaction and now - interaction.time <= 2 and interaction.name or nil
            pending, interaction = nil, nil
            stack[#stack + 1] = { class = class, serial = serial, context = context, flow = ev.flow, source = source }
        end
    elseif event == "event_start" or event == "event_end" then
        if current then
            if ev.type == "refugee" or ev.type == "melody" then
                current.context = ev.event_name
            end
        elseif ev.type ~= "refugee" and ev.status ~= "failed" then
            pending = {name = ev.event_name, time = now}
        end
    elseif hints[event] and not current then
        pending = {name = hints[event], time = now}
    end
end

-- Only one isolated pair between samples is eligible. Slot order is unknown.
function M.tier(name, tier)
    local s = M.current()
    if not s or s.class ~= "SelectionMenu" then return end
    s.batch = s.batch or {}
    if #s.batch < 5 then s.batch[#s.batch + 1] = {name = name, tier = tier} end
end

function M.attach(row)
    local s = M.current()
    if not s then
        if #stack > 0 then row.selection_blocked = true end
        return
    end
    row.interaction_source = s.source
    row.stock_probe_error = s.probe_error
    if s.class == "SelectionMenu" or s.class == "SandmanMenu" then
        row.stock_probe_status = s.probe_status or "not_sampled"
    end
    row.selection_screen, row.selection_serial = s.class, s.serial
    row.selection_context, row.selection_flow = s.context, s.flow
    row.selection_kind = s.class == "MagicMirrorMenu" and "mirror"
        or s.class == "SandmanMenu" and "shop"
        or (s.flow == "talent" or row.skill_menu == 1) and "talent"
        or (s.flow == "chest" or row.item_menu == 1) and "item_or_reward" or "other"
    if s.batch then
        local b = s.batch
        s.batch, s.pair, s.slots = nil, nil, nil
        if row.selection_kind == "talent" and #b == 2 and b[1].name ~= b[2].name then
            s.pair, s.rolls = b, row.rerolls
        elseif row.selection_kind == "talent" and #b == 4 then
            -- Starting slots can include locked talents.
            s.slots, s.rolls = b, row.rerolls
        end
    end
    if row.selection_kind ~= "talent" or s.rolls ~= row.rerolls then s.pair, s.slots = nil, nil end
    for i, card in ipairs(s.slots or {}) do
        row["candidate_" .. i] = card.name
    end
    if s.pair then
        row.offer_source, row.offer_count = "tier_inference", 2
        for i, card in ipairs(s.pair) do
            row["offer_" .. i], row["offer_tier_" .. i] = card.name, card.tier
        end
    end
end

return M
