local party = require "party"
local protocol = require "protocol"
local R = require "rsmm"
local inventory_owner = require "inventory_owner"
local observers = require "observers"
local collector = require "collector"
local results = require "results"
local combat = require "combat"
local inventory = require "inventory"
local inventory_probe = require "inventory_probe"
local encounters = require "encounters"
local offers = require "offers"
local rolls = require "rolls"
local screens = require "screens"
local placements = require "placements"
local interactions = require "interactions"
local evidence = require "menu_evidence"
local config = {}
if R.config and R.config.get then
    local function watch(key)
        local ok, value = pcall(R.config.get, key)
        if ok then config[key] = value end
        if R.config.on_change then
            R.config.on_change(key, function(next_value) config[key] = next_value end)
        end
    end
    watch("backup_saves")
    watch("keep_runs")
    watch("keep_saves")
end

local function attach_config(row)
    row.backup_enabled = config.backup_saves == true
    row.keep_runs = tonumber(config.keep_runs) or 0
    row.keep_saves = tonumber(config.keep_saves) or 0
end
local captured, roster, last_count
local wukong_probe = require "wukong_probe"
local by_controller = {}

-- A tier assignment can be a roll or an upgrade. Only associate it with the current menu.
observers.observe("tier", "SkillController_SetTier", "vpi",
    function(_, controller, tier)
        local candidate = by_controller[controller]
        if not candidate or not captured or not inventory_owner.matches(captured) then return end
        if candidate.held then
            if tier ~= candidate.tier then last_count = nil end
            return
        end
        local name = candidate.name
        local ultimate = name and name:gsub("[%s_]", ""):match("^SkillControllerUltimatePower[12]$")
        if name and tier and tier >= 0 and (tier <= 3 or (tier == 4 and ultimate)) then
            screens.tier(name, tier, candidate.category)
            R.log("[buddy] tier observation", name, tier)
        end
    end)

R.health.checkpoint("per_mod:RavenswatchOverlay")
R.overlay.clear()
placements.start()

-- Preserve bursts between snapshots without guessing offer boundaries.
local recent, held, tiers = {}, nil, nil
local melodies = require "melodies"
local hourglass = require "hourglass"
local serial, pickup_requests = 0, 0
local life = {}
local life_events = {
    hero_death = "hero_deaths",
    revive_token = "token_revives",
    ["gameplay:HERO_REVIVE"] = "hero_revives",
    altar_revive = "altar_revives",
}
local function reset(started)
    recent, held, last_count, tiers = {}, nil, nil, nil
    captured, by_controller, roster = nil, {}, nil
    screens.reset()
    interactions.reset()
    melodies.reset()
    hourglass.reset()
    pickup_requests = 0
    life = {}
    offers.clear()
    inventory_owner.reset()
    inventory.reset(started)
end
R.on("run:start", function() results.reset(); reset(true) end)
R.on("run:end", function(ev) results.finish(ev); party.reset(); reset(false) end)
R.on("gameplay:MAP_GENERATION_DONE", function()
    party.clear()
    inventory_owner.reset()
    captured, by_controller, roster, last_count = nil, {}, nil, nil
    held, tiers = nil, nil
    results.reset()
end)
R.on("gameplay:GAME_END_FAILED", function() results.terminal("defeat") end)
R.on("gameplay:GAME_END_SUCCESS_SKIP_NEXT", function() results.terminal("victory") end)

local function sample_screen(current, opening_ptr)
    if not current then return end
    if opening_ptr then evidence.sample(current, opening_ptr)
    else pcall(evidence.refresh, current) end
    local ok, result = pcall(function()
        return offers.sample(current.class, current.serial, collector.rerolls(), opening_ptr)
    end)
    if not ok then
        offers.clear()
        if not current.probe_error then R.log("[buddy] probe failed", tostring(result)) end
        current.probe_error = true
    else
        current.probe_error = nil
    end
    local status = not ok and "error" or (result and "sampled" or "waiting")
    if result == "menu_missing" or result == "menu_flag_off" or result == "no_drop_link"
        or result == "catalog_unavailable" or result == "unavailable" then status = result end
    if current.probe_status ~= status then
        R.log("[buddy] probe status", current.serial, status)
        current.probe_status = status
    end
end

local function observe(event, fields)
    R.on(event, function(ev)
        local counter = life_events[event]
        if counter then life[counter] = (life[counter] or 0) + 1 end
        results.ui(event, ev.class)
        melodies.observe(event, ev)
        hourglass.observe(event)
        if event == "event_end" then inventory.refugee(ev) end
        local removal = event:match("^gameplay:REMOVE_.*OBJECT")
        if removal then inventory.invalidate() end
        if event == "gameplay:POWER_UP_COLLECT_REQUEST" then
            pickup_requests = pickup_requests + 1
            if not inventory.identify(ev.card) then return end
        end
        serial = serial + 1
        local before = screens.current()
        screens.event(event, ev, serial)
        local current = screens.current()
        if current ~= before then offers.clear() end
        if event == "ui:open" and current and current.serial == serial then
            sample_screen(current, ev.ptr)
        elseif event == "ui:close" and current and current ~= before then
            -- A paused parent may not receive another scheduled sample.
            sample_screen(current)
        end
        local owner = current
        if event == "ui:close" then owner = before end
        local entry = { event = event, seq = ev.seq, serial = serial, time = os.time(),
            screen_serial = owner and owner.serial, screen_class = owner and owner.class }
        -- The last grant dispatcher is a clue, not proof that this hero lost an item.
        if removal and R.give and R.give.hero then
            local ok, target = pcall(R.give.hero)
            local source = tonumber(ev.dispatcher)
            if ok and type(target) == "number" and target > 0 and source and source > 0 then
                entry.removal_dispatcher_match = source == target
            end
        end
        placements.observe(entry, ev)
        if event == "sandman_buy" or (current and current.class == "MagicMirrorMenu"
            and (event == "object_selected" or event:find("DUPLICATE_RANDOM_"))) then
            offers.clear()
            if current then current.checked = nil end
        end
        if event == "skill_selected" or event == "gameplay:UPDATE_OBJECT_UI" then
            inventory_owner.returned()
        end
        if event:find("SKILL") or event == "skill_selected" or event == "sandman_buy" then
            last_count = nil
        end
        local parts = { serial, event }
        for _, key in ipairs(fields) do
            if key == "card" then
                entry.catalog_id = inventory.identify(ev.card)
                parts[#parts + 1] = "catalog_id=" .. entry.catalog_id
            else
                entry[key] = ev[key]
                parts[#parts + 1] = key .. "=" .. tostring(ev[key])
            end
        end
        R.log("[buddy]", table.concat(parts, " "))
        recent[#recent + 1] = entry
        if #recent > protocol.limit then table.remove(recent, 1) end
    end)
end

local skill = { "skill_name", "skill_tier", "skill_rarity", "skill_count" }
local object = { "object_name", "object_quality" }
observe("skill_proposed", skill)
observe("skill_selected", skill)
observe("object_proposed", object)
observe("object_selected", object)
observe("sandman_buy", { "article_name", "article_price", "article_rarity" })
observe("event_start", { "event_name", "type" })
observe("event_end", { "event_name", "type", "reward", "failed", "status" })
observe("level_up_book", { "hero_name", "level_reached" })
observe("levelup_run", { "level_up_reach" })
observe("open_chest", { "locked" })
observe("hero_death", { "enemy_name" })
observe("revive_token", {})
observe("gameplay:HERO_REVIVE", {})
for _, key in ipairs({ "altar_revive", "blood_fountain", "health_fountain", "key_used" }) do
    observe(key, {})
end
observe("hourglass", { "dream_shard", "object_count" })
observe("ui:open", { "kind", "class", "flow" })
observe("ui:close", { "kind", "class" })
observe("gameplay:POWER_UP_COLLECT_REQUEST", { "card" })
observe("gameplay:GIVE_MAGICAL_OBJECT", { "mo_guid_lo", "mo_guid_hi" })
for _, event in ipairs({
    "CROWS_MAP_REVEAL", "MINIMAP_PING",
    "ACTIVITY_START", "ACTIVITY_SUCCESS", "ACTIVITY_FAILED",
    "SOLO_ACTIVITY_START", "SOLO_ACTIVITY_SUCCESS", "SOLO_ACTIVITY_FAILED",
    "TELEPORT_SUBMAP_ENTER", "TELEPORT_SUBMAP_EXIT", "BOSS_DEFEATED",
    "STORY_QUEST_FINISHED", "LOCAL_INTERACTION_SUCCESS", "REMOVE_MELODY",
    "OPEN_CHEST", "CHOOSE_MELODY", "ALTAR_OF_HEROES_PAID",
    "GAIN_REROLL", "GAIN_INGREDIENT", "RESET_SKILLS", "UPGRADE_RANDOM_SKILL",
    "UPGRADE_SPECIFIC_SKILL", "UPGRADE_LOWER_SKILL", "UPGRADE_LOWER_SKILL_TO_LEGENDARY",
    "ADD_RANDOM_ULTI_SKILL", "GENERATE_REWARDS", "GRIMOIRE_QUEST_FINISHED",
    "WISHING_WELL_FILLED", "USE_BLOOD_FOUNTAIN", "USE_HEAL_FOUNTAIN",
    "UPDATE_OBJECT_UI", "REMOVE_MAGICAL_OBJECT_FROM_ID", "GAME_END_NEXT_CHAPTER",
}) do
    observe("gameplay:" .. event, {})
end
for _, event in ipairs(R.events.known("gameplay")) do
    if event == "BABAYAGA_HOUSE_DEFEATED" or event:match("^REMOVE_RANDOM_.*_OBJECT$") or event:match("^REMOVE_ALL_.*_OBJECT$")
        or event:match("^DUPLICATE_RANDOM_.*_OBJECT$") then
        observe("gameplay:" .. event, {})
    end
end
R.log("[buddy] choice listeners ready")

local function has_form(names)
    if not names then return false end
    local ids = "|" .. names:gsub("[%s_]", "") .. "|"
    return ids:find("|SkillControllerUltimatePower2|", 1, true) ~= nil
end

local function confirm(hero)
    local wukong = false
    if has_form(held) and R.hero and R.hero.entity then
        local ok, name = pcall(R.hero.entity)
        if not ok or type(name) ~= "string" or name == "" then
            wukong = nil
        else
            local base = name:match("([^/\\]+)$")
            base = base and base:gsub("%.entity%.ot$", "")
            wukong = base == "Hero_SunWukong" or base and base:match("^Hero_SunWukong_[%w_]+$") ~= nil
        end
    end
    inventory_owner.confirm(hero, wukong)
end

local function refresh_form()
    local skills = wukong_probe.refresh(captured, by_controller)
    if not skills then return end
    local names, levels = {}, {}
    for _, skill in ipairs(skills) do
        names[#names + 1] = skill.name
        levels[#levels + 1] = skill.name .. "=" .. skill.tier
    end
    table.sort(names)
    table.sort(levels)
    local next_held = table.concat(names, " | ")
    if not has_form(next_held) then return end
    for _, t in pairs(by_controller) do t.held = false end
    for _, skill in ipairs(skills) do
        local t = by_controller[skill.ptr]
        t.held, t.tier = true, skill.tier
    end
    held, tiers, last_count = next_held, table.concat(levels, " | "), #skills
    return captured
end

local function refresh_held()
    if not R.run.playing() or not R.talent.owned or not R.talent.controllers then return end
    local hero = party.hero()
    -- Keep the confirmed controller lookup through a temporary solo actor swap.
    -- A temporary form may remain the SDK hero after the player switches back.
    if not hero then return end
    if inventory_owner.current(hero) ~= hero then
        if inventory_owner.form(captured) ~= nil then refresh_form() end
        return
    end
    if hero ~= captured then
        captured, held, tiers, last_count, by_controller, roster = hero, nil, nil, nil, {}, nil
    end
    local count = R.talent.owned()
    if not count then return end
    if count == last_count and roster then
        confirm(hero)
        return
    end
    local names, levels, lookup, controllers = {}, {}, {}, {}
    for _, talent in ipairs(R.talent.controllers()) do
        if type(talent.name) == "string" and (talent.name:match("^Skill%s*Controller[%w ]+$")
            or talent.name:match("^Skill_[%w_]+$")) then
            controllers[#controllers + 1] = talent.name
        end
        if talent.ptr and talent.ptr ~= 0 then lookup[talent.ptr] = talent end
        if talent.held and talent.name then
            names[#names + 1] = talent.name
            levels[#levels + 1] = talent.name .. "=" .. tostring(talent.tier)
        end
    end
    if #controllers >= 8 then
        table.sort(controllers)
        roster = table.concat(controllers, "|")
    else
        roster = nil
    end
    by_controller = lookup
    last_count = #names == count and count or nil
    local previous = tiers
    table.sort(names)
    table.sort(levels)
    tiers = table.concat(levels, " | ")
    held = table.concat(names, " | ")
    if roster then confirm(hero) end
    if previous ~= tiers then R.log("[buddy] held", count, held) end
end

R.schedule.every_main(0.5, collector.refresh_records)
R.schedule.every_main(0.5, function()
    encounters.refresh()
    results.refresh(R.ui, os.time())
    sample_screen(screens.current())
    placements.refresh()
end)
R.schedule.every_main(2, refresh_held)
R.schedule.every_main(1, function()
    inventory.refresh()
    -- Only reuse the owner after a fresh double-checked Wukong roster scan.
    local verified
    if inventory_owner.form(captured) == false then verified = refresh_form() end
    inventory_probe.refresh(inventory.resource, verified)
end)
local publish_interval = 0.5
R.schedule.every(publish_interval, function()
    placements.flush()
    local status, outcome
    if R.game then status, outcome = results.status(R.game, os.time()) end
    if status then
        local row = {buddy_status=status, run_outcome=outcome}
        if status == "victory" or status == "defeat" then
            combat.result(row)
            encounters.attach(row, true)
        end
        attach_config(row)
        R.overlay.publish{ rows = {protocol.stamp(row)}, meta = observers.meta() }
        return
    end
    local snapshot = collector.sample()
    if snapshot then
        attach_config(snapshot)
        encounters.attach(snapshot)
        for _, name in pairs(life_events) do snapshot[name] = life[name] or 0 end
        snapshot.pickup_requests = pickup_requests
        inventory.attach(snapshot, recent)
        local form = inventory_owner.form(captured)
        if captured and (captured == party.hero() or form ~= nil) then
            snapshot.wukong_form = form
            snapshot.hero_controllers = roster
            snapshot.held_talents = held
            snapshot.talent_tiers = tiers
            snapshot.talent_count = last_count
        end
        placements.attach(snapshot)
        screens.attach(snapshot)
        melodies.attach(snapshot, publish_interval)
        local menu = screens.current()
        if menu then
            offers.attach(snapshot, menu)
            rolls.attach(snapshot, menu)
        end
        R.overlay.publish{ rows = { protocol.stamp(snapshot, recent) }, meta = observers.meta() }
    else
        R.overlay.clear()
    end
end)
