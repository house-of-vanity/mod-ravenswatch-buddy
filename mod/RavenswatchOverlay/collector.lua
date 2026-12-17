local R = require "rsmm"
local combat = require "combat"
local results = require "results"
local M = {}
local registrations = {}
local saw_menu = false

-- Restricted SDKs expose observe() but throw when it is called.
local inventory_available = false
if R.debug and R.debug.observe then
    local ok, armed = pcall(R.debug.observe, "MagicalObject_RegisterInstance", "vppu",
        function(_, hero, _, add_to_active)
            if not hero or hero ~= R.entity.hero() then return end
            local totals = registrations[hero] or {calls=0, flagged=0, unknown=0}
            totals.calls = totals.calls + 1
            if type(add_to_active) ~= "number" then
                totals.unknown = totals.unknown + 1
            elseif add_to_active % 256 ~= 0 then
                totals.flagged = totals.flagged + 1
            end
            registrations[hero] = totals
        end)
    inventory_available = ok and armed or false
end
if not inventory_available then
    R.log("[buddy] item registration observer unavailable, continuing with SDK events")
end

R.on("run:start", function() registrations = {} end)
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

-- Resolve the value records on the game thread. The loader's periodic
-- callback can then read their live values between gameplay events.
local tracked_stats = {
    "deathdoor_hero_count", "perma_death_hero_count",
    "hero_count", "status_shield", "extra_mo_choice", "extra_skill_choice", "free_reroll",
    "reduce_all_dream_shard_prices", "reduce_sandman_dream_shard_prices",
    "dream_shard_costs_modifier", "shield_increase", "increase_damage_taken",
    "life_on_hit", "crit_chance", "crit_damage", "max_health", "cooldown_reduction",
}
for _, slot in ipairs({"basic", "primary", "secondary", "defensive", "trait", "ultimate", "dash"}) do
    for _, family in ipairs({"crit_chance", "attack_power", "cooldown_reduction", "life_on_hit"}) do
        tracked_stats[#tracked_stats + 1] = family .. "_" .. slot
    end
end
local stats = {}
function M.refresh_records()
    for _, name in ipairs(game_values) do R.game.get(name) end
    if R.game.get("is_in_victory_sequence") == 1 then results.signal("victory") end
    if R.game.get("is_in_defeat_sequence") == 1 then results.signal("defeat") end
    stats = {}
    if R.run.playing() and R.entity.hero() then
        for _, name in ipairs(tracked_stats) do
            if not R.stat.keys or R.stat.keys[name] then
                stats[name] = R.stat.get(name)
            end
        end
    end
end

function M.sample()
    if R.game.cached("is_in_main_menu") == 1 then
        if not saw_menu then registrations = {} end
        saw_menu = true
        return nil
    end
    saw_menu = false
    if R.run.playing() ~= true or R.game.cached("is_in_loading_screen") == 1 then return nil end
    local hero = R.entity.hero()
    if not hero then return nil end

    local totals = inventory_available and registrations[hero]
    local damage = R.damage.engine_totals()
    local seconds
    if R.game.cached("game_chrono_started") == 1
        and R.game.cached("gamemodifier_no_boss_timer") ~= 1 then
        seconds = R.game.cached("remaining_time_before_boss_awakens")
    end

    local play = R.game.cached("play_time")
    local row = {
        play_ms = type(play) == "number" and play >= 0 and play <= 86400
            and math.floor(play * 1000 + 0.5) or nil,
        paused = R.game.cached("is_in_pause"),
        chapter = R.game.cached("current_chapter"),
        game_difficulty = R.game.cached("game_difficulty"),
        skill_menu = R.game.cached("is_skill_menu_open"),
        item_menu = R.game.cached("is_mos_menu_open"),
        shop = R.game.cached("is_in_sandman_shop"),
        rerolls = R.reroll.get(),
        revives = R.game.cached("revive_token"),
        armor = R.stat.cached("armor"),
        vitality = stats.max_health,
        power_cooldown_multiplier = stats.cooldown_reduction_primary,
        special_cooldown_multiplier = stats.cooldown_reduction_secondary,
        hp = R.hp.get(),
        max_hp = R.hp.max(),
        level = R.xp.level(),
        attack_power = R.stat.cached("attack_power"),
        shards = R.shards.get(),
        damage = damage and damage.dealt,
        item_registrations = totals and totals.calls or nil,
        item_registrations_flagged = totals and totals.flagged or nil,
        item_registrations_unknown = totals and totals.unknown or nil,
        chapter_seconds = seconds,
    }
    for key, value in pairs(stats) do row[key] = value end
    row.max_health, row.cooldown_reduction_primary, row.cooldown_reduction_secondary = nil, nil, nil
    combat.attach(row)
    return row
end

return M
