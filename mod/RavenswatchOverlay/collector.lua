local party = require "party"
local R = require "rsmm"
local inventory_owner = require "inventory_owner"
local observers = require "observers"
local inventory_probe = require "inventory_probe"
local combat = require "combat"
local results = require "results"
local modifiers = require "modifiers"
local hourglass = require "hourglass"
local M = {}
local registrations = {}
local run_modifiers
local saw_menu = false

local inventory_available = observers.observe("registration", "MagicalObject_RegisterInstance", "vppu",
    function(_, hero, _, add_to_active)
        if not inventory_owner.matches(hero) then return end
        inventory_probe.clear()
        local totals = registrations[hero] or {calls=0, flagged=0, unknown=0}
        totals.calls = totals.calls + 1
        if type(add_to_active) ~= "number" then
            totals.unknown = totals.unknown + 1
        elseif add_to_active % 256 ~= 0 then
            totals.flagged = totals.flagged + 1
        end
        registrations[hero] = totals
    end)

R.on("run:start", function() registrations, run_modifiers = {}, nil end)
R.on("run:end", function() run_modifiers = nil end)
R.on("gameplay:GAME_END_FAILED", function() registrations = {} end)
R.on("gameplay:GAME_END_SUCCESS_SKIP_NEXT", function() registrations = {} end)

local game_values = {
    "is_in_main_menu",
    "is_in_loading_screen",
    "current_chapter",
    "game_difficulty",
    "is_skill_menu_open",
    "is_mos_menu_open",
    "is_in_sandman_shop",
    "revive_token",
    "game_chrono_started",
    "play_time",
    "is_in_pause",
    "gamemodifier_no_boss_timer",
    "remaining_time_before_boss_awakens",
}

local scene_values = {
    "hero_count", "deathdoor_hero_count", "perma_death_hero_count",
    "dream_shard_costs_modifier", "game_session_size", "is_session_host", "is_connected_to_session", "ally_death_door",
    "hero_death_door", "hero_permadeath", "current_map_id", "random_seed",
    "is_in_boss_fighting", "is_in_overtime", "is_in_safe_zone", "current_hourglass_time",
    "last_map_hourglass_time_ratio",
}

local function scene(row)
    for _, name in ipairs(scene_values) do
        if not R.game.keys or R.game.keys[name] then row[name] = R.game.cached(name) end
    end
    local n = math.tointeger(row.hero_count)
    if not n or n < 1 or n > 4 then n = nil end
    row.hero_count = n
    for _, key in ipairs({"deathdoor_hero_count", "perma_death_hero_count"}) do
        local count = math.tointeger(row[key])
        row[key] = n and count and count >= 0 and count <= n and count or nil
    end
end

-- Resolve the value records on the game thread. The loader's periodic
-- callback can then read their live values between gameplay events.
local tracked_stats = {
    "status_shield", "extra_mo_choice", "extra_skill_choice", "free_reroll",
    "reduce_all_dream_shard_prices", "reduce_sandman_dream_shard_prices",
    "shield_increase", "increase_damage_taken",
    "life_on_hit", "crit_chance", "crit_damage", "max_health", "cooldown_reduction",
}
for _, slot in ipairs({"basic", "primary", "secondary", "defensive", "trait", "ultimate", "dash"}) do
    for _, family in ipairs({"crit_chance", "attack_power", "cooldown_reduction", "life_on_hit"}) do
        tracked_stats[#tracked_stats + 1] = family .. "_" .. slot
    end
end
local stats, stats_hero = {}, nil
local counters = {"reroll_count", "current_dream_shards_count"}
function M.refresh_records()
    for _, name in ipairs(game_values) do R.game.get(name) end
    for _, name in ipairs(counters) do
        if R.game.keys and R.game.keys[name] then R.game.get(name) end
    end
    for _, name in ipairs(scene_values) do
        if not R.game.keys or R.game.keys[name] then R.game.get(name) end
    end
    if R.game.get("is_in_victory_sequence") == 1 then results.signal("victory") end
    if R.game.get("is_in_defeat_sequence") == 1 then results.signal("defeat") end
    stats = {}
    run_modifiers = nil
    party.refresh()
    stats_hero = R.run.playing() and party.hero()
    if stats_hero then
        run_modifiers = modifiers.read()
        for _, name in ipairs(tracked_stats) do
            if not R.stat.keys or R.stat.keys[name] then
                stats[name] = R.stat.get(name)
            end
        end
        -- SDK 69 labels this float as an integer. Retain the original for comparison.
        local shield = R.stat.keys and R.stat.keys.status_shield
        if type(shield) == "table" and shield.key == 0x173fcd75 then
            local amount
            if shield.kind == "f32" then amount = stats.status_shield
            elseif shield.kind == "int" and R.entity.value then amount = R.entity.value(shield.key) end
            if type(amount) == "number" and amount >= 0 and amount < math.huge then
                stats.shield_amount = amount
            end
        end
    end
end

-- A projectile can have a plausible-looking balance in the wrong HUD mirror.
-- Trust each scene counter only after a positive match on this solo roster.
local function balance(name, read, limit, detached, checks)
    if detached and not (checks and checks[name]) then return nil end
    local value
    if checks and R.game.keys and R.game.keys[name] then
        value = math.tointeger((R.game.cached(name)))
        if value and (value < 0 or value > limit) then value = nil end
    end
    if detached then return value end
    local direct = read()
    if type(direct) ~= "number" or not (direct >= 0 and direct <= limit) then direct = nil end
    if checks then
        if not value or not direct or value ~= math.floor(direct) then checks[name] = nil
        elseif value > 0 then checks[name] = true end
    end
    return direct
end

function M.rerolls()
    local hero = party.hero()
    if not hero then return nil end
    local owner, checks = inventory_owner.current(hero)
    if not owner or (owner == hero and not R.hp.max()) then return nil end
    return balance("reroll_count", R.reroll.get, 999, owner ~= hero, checks)
end

function M.sample()
    if R.game.cached("is_in_main_menu") == 1 then
        if not saw_menu then registrations = {} end
        saw_menu = true
        return nil
    end
    saw_menu = false
    if R.run.playing() ~= true or R.game.cached("is_in_loading_screen") == 1 then return nil end
    local hero = party.hero()
    if not hero then return nil end

    if party.size() and stats_hero ~= hero then return nil end
    local owner, checks = inventory_owner.current(hero)
    if not owner then return nil end
    local totals = inventory_available and registrations[owner]
    local detached = owner ~= hero
    local max_hp = R.hp.max()
    local readable = detached or max_hp ~= nil
    local damage = R.damage.engine_totals()
    local seconds
    local untimed = R.game.cached("gamemodifier_no_boss_timer") == 1
    if R.game.cached("game_chrono_started") == 1 and not untimed then
        seconds = R.game.cached("remaining_time_before_boss_awakens")
    end

    local play = R.game.cached("play_time")
    local row = {
        play_ms = type(play) == "number" and play >= 0 and play <= 86400
            and math.floor(play * 1000 + 0.5) or nil,
        paused = R.game.cached("is_in_pause"),
        chapter = R.game.cached("current_chapter"),
        game_difficulty = R.game.cached("game_difficulty"),
        run_modifiers = run_modifiers,
        skill_menu = R.game.cached("is_skill_menu_open"),
        item_menu = R.game.cached("is_mos_menu_open"),
        shop = R.game.cached("is_in_sandman_shop"),
        rerolls = readable and balance("reroll_count", R.reroll.get, 999, detached, checks) or nil,
        revives = R.game.cached("revive_token"),
        armor = R.stat.cached("armor"),
        vitality = stats.max_health,
        power_cooldown_multiplier = stats.cooldown_reduction_primary,
        special_cooldown_multiplier = stats.cooldown_reduction_secondary,
        hp = R.hp.get(),
        max_hp = max_hp,
        level = R.xp.level(),
        attack_power = R.stat.cached("attack_power"),
        shards = readable and balance("current_dream_shards_count", R.shards.get, 1000000, detached, checks) or nil,
        damage = damage and damage.dealt,
        item_registrations = totals and totals.calls or nil,
        item_registrations_flagged = totals and totals.flagged or nil,
        item_registrations_unknown = totals and totals.unknown or nil,
        chapter_seconds = seconds,
    }
    if detached then
        row.scene_rerolls, row.scene_shards = row.rerolls, row.shards
    end
    for key, value in pairs(stats) do row[key] = value end
    row.max_health, row.cooldown_reduction_primary, row.cooldown_reduction_secondary = nil, nil, nil
    scene(row)
    hourglass.attach(row, untimed)
    combat.attach(row, damage)
    party.attach(row, hero)
    return row
end

return M
