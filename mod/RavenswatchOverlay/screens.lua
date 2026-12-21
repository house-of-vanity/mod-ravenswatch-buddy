-- Keep nested menus separate. A confirmed interaction belongs to its own screen.
local M = {}
local stack, pending, interaction = {}, nil, nil
local saved, trace, unlock
local purchases = {}
local shop_spent, multiplayer = 0, false
local choices = { SelectionMenu = true, SandmanMenu = true, MagicMirrorMenu = true }
local blockers = { InventoryMenu = true, EscapeGameMenu = true, SocialOptionsMenu = true }
local hints = {
    ["gameplay:GRIMOIRE_QUEST_FINISHED"] = "grimoire",
    ["gameplay:WISHING_WELL_FILLED"] = "wishing_well",
    ["gameplay:STORY_QUEST_FINISHED"] = "story_quest",
}

function M.reset()
    saved, trace, purchases, unlock = nil, nil, {}, nil
    shop_spent, multiplayer = 0, false
    stack, pending, interaction = {}, nil, nil
end

function M.trace_interaction(phase, source, match, pending)
    if phase == "request" or not trace or os.time() - trace.time > 2 then
        trace = {time=os.time()}
    end
    if phase == "request" then
        trace.target = pending ~= nil
        trace.position = pending and pending.position
        trace.actor = pending and pending.player ~= nil
    elseif phase == "local_success" then
        trace.match = match
    end
    trace[phase] = source or "unresolved"
end

function M.interaction(name, canceled)
    if canceled then trace = nil end
    interaction = name and {name = name, time = os.time()} or nil
end

function M.current()
    local top = stack[#stack]
    if top and choices[top.class] then return top end
end

-- open_chest arrives after selection and can report locked=0 after using a key.
-- Accept only an uninterrupted unlock, ingredient, interaction, menu sequence.
local function keyed_menu(event, ev, now)
    if event == "key_used" then
        unlock = {time=now, phase="ingredient"}
    elseif unlock then
        if now - unlock.time > 30 or now < unlock.time then
            unlock = nil
        elseif unlock.phase == "ingredient" and event == "gameplay:GAIN_INGREDIENT" and now - unlock.time <= 1 then
            unlock.phase = "interaction"
        elseif unlock.phase == "interaction" and event == "gameplay:LOCAL_INTERACTION_SUCCESS" then
            unlock.phase, unlock.time = "menu", now
        elseif unlock.phase == "interaction" and ev.class == "EscapeGameMenu"
            and (event == "ui:open" or event == "ui:close") then
            return
        else
            local match = unlock.phase == "menu" and now - unlock.time <= 1
                and event == "ui:open" and ev.class == "SelectionMenu"
            unlock = nil
            return match
        end
    end
end

function M.event(event, ev, serial)
    local current = M.current()
    local now = os.time()
    local keyed = keyed_menu(event, ev, now)
    if event == "gameplay:GAME_END_NEXT_CHAPTER" or
        (event == "ui:open" and (ev.kind == "loading" or ev.class == "MainMenu")) then
        M.reset()
    elseif event == "gameplay:GAIN_REROLL" and saved then
        saved.gained_stars = true
        if current then current.star_reveals = 0 end
    elseif event == "gameplay:CROWS_MAP_REVEAL" and current and current.star_reveals then
        current.star_reveals = current.star_reveals + 1
    elseif event == "skill_selected" and multiplayer and current and current.class == "SelectionMenu" then
        -- A teammate can pick while our verified cards are still on screen.
        -- Never reuse that hand on another menu without a new observation.
        if saved then saved.bound = current.serial end
    elseif event == "skill_selected" or event == "gameplay:RESET_SKILLS"
        or event == "gameplay:ADD_RANDOM_ULTI_SKILL" then
        saved = nil
        for _, menu in ipairs(stack) do
            menu.cards, menu.batch, menu.roll = nil, nil, nil
        end
    elseif event == "ui:open" or event == "ui:close" then
        local class = ev.class
        if not (choices[class] or blockers[class] or ev.kind == "modal") then return end
        if current and event == "ui:open" then current.roll = nil end
        for i = #stack, 1, -1 do
            if stack[i].class == class then table.remove(stack, i); break end
        end
        if event == "ui:open" then
            local context
            if class == "SelectionMenu" and pending and now - pending.time <= 4 then
                context = pending.name
            end
            local source = interaction and now - interaction.time <= 2 and interaction.name or nil
            local phases = trace and now - trace.time <= 2 and trace or nil
            pending, interaction, trace = nil, nil, nil
            stack[#stack + 1] = { class = class, serial = serial, keyed = keyed, context = context, flow = ev.flow, source = source, trace = phases }
        end
    elseif current and event == "sandman_buy" and current.class == "SandmanMenu" then
        local article = ev.article_name
        if type(article) == "string" and article:match("^[%w_]+$") and not article:match("^SkillController") then
            purchases[article] = true
        end
        current.purchases = (current.purchases or 0) + 1
        current.last_purchase, current.last_price = ev.article_name, ev.article_price
        -- Count reported prices only. Shard losses can also be theft or death.
        local price = math.tointeger(ev.article_price)
        if shop_spent and type(article) == "string" and article ~= "" and price and price > 0 and price <= 10000 then
            shop_spent = shop_spent + price
        end
    elseif event == "event_start" or event == "event_end" then
        if current then
            if ev.type == "refugee" or ev.type == "melody" then
                current.context = ev.event_name
                -- Hua spends one Star, then reveals three points before success.
                if saved and saved.gained_stars and event == "event_end" and ev.type == "refugee"
                    and ev.event_name == "Refugee_Scenario_Old_Woman_4" and ev.status == "success"
                    and current.star_reveals == 3 then
                    saved.hua_spend = true
                end
            end
        elseif (ev.type ~= "refugee" or event == "event_start") and ev.status ~= "failed" then
            pending = {name = ev.event_name, time = now}
        end
    elseif hints[event] then
        if current and current.class == "SelectionMenu" then
            current.context = current.context or hints[event]
        elseif not current then
            pending = {name = hints[event], time = now}
        end
    end
end

-- Tier assignments reveal candidates but not display order or unlock status.
function M.tier(name, tier, category)
    local s = M.current()
    if not s or s.class ~= "SelectionMenu" then return end
    saved = nil
    s.batch = s.batch or {}
    if #s.batch < 7 then
        s.batch[#s.batch + 1] = {name = name, tier = tier, category = category}
    end
end

local function classify(batch, count)
    if #batch > 6 then return end
    local seen, ultimate = {}, true
    for _, card in ipairs(batch) do
        if seen[card.name] then return end
        seen[card.name] = true
        local name = card.name:gsub(" ", "")
        ultimate = ultimate and name:match("^SkillControllerUltimatePower%d+$") ~= nil
    end
    if ultimate then return "ultimate" end
    if count == 0 then return "starting" end
    if #batch == 2 or (count and count > 0 and #batch > 2) then return "level_up" end
    return "unverified"
end

function M.attach(row)
    -- Purchase events have no buyer ID. Do not recover a mixed total after a disconnect.
    if row.party_run or (row.hero_count or 0) > 1 or (row.game_session_size or 0) > 1 or (row.reported_players or 0) > 1 then
        shop_spent, multiplayer = nil, true
    elseif row.hero_count == 1 and shop_spent and shop_spent > 0 then
        row.observed_shop_spent = shop_spent
    end
    if saved and ((row.talent_count and saved.count ~= row.talent_count)
        or (row.held_talents and saved.held ~= row.held_talents)
        or (row.hero_name and saved.hero ~= row.hero_name)) then
        saved = nil
        for _, menu in ipairs(stack) do menu.cards = nil end
    end
    -- A Star reward may close its menu before the next sample.
    if saved and saved.gained_stars and row.rerolls then
        local change = row.rerolls - saved.rolls
        if change > 0 or (change == -1 and saved.hua_spend and not multiplayer) then
            saved.rolls = row.rerolls
        end
        saved.hua_spend = nil
        if change ~= 0 or row.skill_menu == 1 then saved.gained_stars = nil end
    end
    local s = M.current()
    if not s then
        if #stack > 0 then
            row.selection_blocked = true
            -- RSMM calls the full-screen map InventoryMenu.
            if stack[#stack].class == "InventoryMenu" then row.map_open = true end
        end
        return
    end
    row.interaction_source = s.source
    row.menu_references = s.references
    if s.trace then
        row.interaction_target_resolved = s.trace.target
        row.interaction_position_resolved = s.trace.position
        row.interaction_actor_validated = s.trace.actor
        row.interaction_match = s.trace.match
        row.interaction_request = s.trace.request
        row.interaction_success = s.trace.success
        row.interaction_local = s.trace.local_success
    end
    row.stock_probe_error = s.probe_error
    row.stock_probe_status = s.probe_status or "not_sampled"
    row.selection_screen, row.selection_serial = s.class, s.serial
    row.selection_flow = s.flow
    if not multiplayer then row.selection_context = s.context end
    row.selection_kind = s.class == "MagicMirrorMenu" and "mirror"
        or s.class == "SandmanMenu" and "shop"
        or (s.flow == "talent" or row.skill_menu == 1) and "talent"
        or (s.flow == "chest" or row.item_menu == 1) and "item_or_reward" or "other"
    if not multiplayer and s.keyed and row.selection_kind == "item_or_reward" and row.item_menu == 1 then
        row.keyed_chest_inferred = true
    end
    if s.class == "SandmanMenu" and multiplayer then
        row.shop_revision = s.purchases or 0
    elseif s.class == "SandmanMenu" then
        local bought = {}
        for id in pairs(purchases) do bought[#bought+1] = id end
        table.sort(bought)
        if #bought > 0 then row.shop_bought_ids = table.concat(bought, "|") end
        row.shop_purchases = s.purchases or 0
        row.shop_last_article, row.shop_last_price = s.last_purchase, s.last_price
    end
    -- Stars are shared. Only attribute a spend to an item menu observed
    -- both before and after the counter change.
    if saved and row.selection_kind == "item_or_reward" and row.item_menu == 1
        and row.skill_menu ~= 1 and row.rerolls then
        if s.item_rolls == saved.rolls and row.rerolls < saved.rolls then
            saved.rolls = row.rerolls
        end
        s.item_rolls = row.rerolls
    end
    if s.batch then
        s.cards, s.rolls, s.stage = s.batch, row.rerolls, classify(s.batch, row.talent_count)
        s.batch, s.cached = nil, false
        if row.selection_kind == "talent" and s.stage and s.stage ~= "unverified"
            and row.talent_count and row.rerolls then
            saved = {cards=s.cards, stage=s.stage, rolls=s.rolls, count=row.talent_count,
                held=row.held_talents, hero=row.hero_name}
        end
    elseif row.selection_kind == "talent" and saved then
        -- Reopening the same unspent level does not assign tiers again.
        if saved.rolls ~= row.rerolls or (saved.bound and saved.bound ~= s.serial) then
            saved = nil
        elseif row.skill_menu == 1 and row.item_menu ~= 1 and row.talent_count == saved.count
            and row.held_talents == saved.held and row.hero_name == saved.hero then
            if not s.cards then s.cached = true end
            s.cards, s.rolls, s.stage = saved.cards, saved.rolls, saved.stage
        end
    end
    if row.selection_kind ~= "talent" or s.rolls ~= row.rerolls then s.cards = nil end
    if not s.cards or not s.stage then return end
    row.candidates_cached = s.cached or nil
    row.talent_stage, row.candidate_count = s.stage, #s.cards
    for i, card in ipairs(s.cards) do
        row["candidate_" .. i] = card.name
        row["candidate_tier_" .. i] = card.tier
        row["candidate_category_" .. i] = card.category
    end
    if s.stage == "level_up" or s.stage == "ultimate" then
        row.offer_source, row.offer_count = "tier_inference", #s.cards
        for i, card in ipairs(s.cards) do
            row["offer_" .. i], row["offer_tier_" .. i] = card.name, card.tier
        end
    end
end

return M
