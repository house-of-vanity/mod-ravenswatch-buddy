local R = require "rsmm"
local M = {}
local collected = {}
local saw_menu = false

-- Observe the game's per-copy registration. The SDK calls the original
-- routine with its original arguments and preserves the return value.
local inventory_available = R.debug.observe("MagicalObject_RegisterInstance", "vppu",
    function(_, hero)
        collected[hero] = (collected[hero] or 0) + 1
    end)

R.on("gameplay:GAME_END_FAILED", function() collected = {} end)
R.on("gameplay:GAME_END_SUCCESS_SKIP_NEXT", function() collected = {} end)

local game_values = {
    "is_in_main_menu",
    "is_in_loading_screen",
    "current_chapter",
    "is_skill_menu_open",
    "is_mos_menu_open",
    "is_in_sandman_shop",
    "revive_token",
    "game_chrono_started",
    "gamemodifier_no_boss_timer",
    "remaining_time_before_boss_awakens",
}

-- Resolve the value records on the game thread. The loader's periodic
-- callback can then read their live values between gameplay events.
local choice_stats = {
    "extra_mo_choice", "extra_skill_choice", "free_reroll",
    "reduce_all_dream_shard_prices", "reduce_sandman_dream_shard_prices",
    "dream_shard_costs_modifier",
}
local stats = {}
function M.refresh_records()
    for _, name in ipairs(game_values) do R.game.get(name) end
    stats = {}
    if R.run.playing() and R.entity.hero() then
        for _, name in ipairs(choice_stats) do stats[name] = R.stat.get(name) end
        for _, name in ipairs({
            "crit_chance", "crit_damage", "max_health",
            "cooldown_reduction_primary", "cooldown_reduction_secondary",
        }) do
            stats[name] = R.stat.get(name)
        end
    end
end

function M.sample()
    if R.game.cached("is_in_main_menu") == 1 then
        if not saw_menu then collected = {} end
        saw_menu = true
        return nil
    end
    saw_menu = false
    if R.run.playing() ~= true or R.game.cached("is_in_loading_screen") == 1 then return nil end
    local hero = R.entity.hero()
    if not hero then return nil end

    local item_count = inventory_available and (collected[hero] or 0) or nil
    local damage = R.damage.engine_totals()
    local seconds
    if R.game.cached("game_chrono_started") == 1
        and R.game.cached("gamemodifier_no_boss_timer") ~= 1 then
        seconds = R.game.cached("remaining_time_before_boss_awakens")
    end

    local row = {
        chapter = R.game.cached("current_chapter"),
        skill_menu = R.game.cached("is_skill_menu_open"),
        item_menu = R.game.cached("is_mos_menu_open"),
        shop = R.game.cached("is_in_sandman_shop"),
        rerolls = R.reroll.get(),
        revives = R.game.cached("revive_token"),
        armor = R.stat.cached("armor"),
        vitality = stats.max_health,
        crit_chance = stats.crit_chance,
        crit_damage = stats.crit_damage,
        power_cooldown_multiplier = stats.cooldown_reduction_primary,
        special_cooldown_multiplier = stats.cooldown_reduction_secondary,
        hp = R.hp.get(),
        max_hp = R.hp.max(),
        level = R.xp.level(),
        attack_power = R.stat.cached("attack_power"),
        shards = R.shards.get(),
        damage = damage and damage.dealt,
        item_count = item_count,
        chapter_seconds = seconds,
    }
    for _, name in ipairs(choice_stats) do row[name] = stats[name] end
    return row
end

return M
