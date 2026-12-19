local R = require "rsmm"
local M = {}

-- GameModifierDefinition scene values. Use SDK names where available.
-- The four numeric modifiers are not boolean switches.
local definitions = {
    {"DashLowCooldown", 0x2bc7662e},
    {"DreamShardsAtStart", 0xb7d68cb3},
    {"MoreExperience", "gamemodifier_more_experience", 0.5},
    {"MoreStartingHp", 0xcd8ac2af},
    {"NoBossTimer", "gamemodifier_no_boss_timer"},
    {"OneLegendaryMOAtStart", 0x634a1d8f},
    {"OneMoreAbilityCharge", 0x3eaa8a31},
    {"OneFreeReroll", 0x0c1d13d8},
    {"DayOnly", "gamemodifier_day_only"},
    {"NightOnly", "gamemodifier_night_only"},
    {"OneChapter", "gamemodifier_one_chapter"},
    {"EnemiesHealAtDeath", 0x794deeab},
    {"HigherPrices", "dream_shard_costs_modifier", 2},
    {"LessChoices", 0x672dce50},
    {"NoFountains", 0x70e7a97a},
    {"AllEnemiesTainted", 0x2d53c153},
    {"LessHealing", 0xa789edfc},
    {"LoseHpWhenNotInCombat", 0xd99e7da9},
    {"NoFeathers", "gamemodifier_no_revive_token"},
    {"NoMinimap", "gamemodifier_no_minimap"},
    {"OneLessDayNightCycle", "gamemodifier_less_day_night_half_cycle", 2},
    {"StrongerLowLifeEnemies", 0x11496661},
}

-- Resolve on the game thread only. Older SDKs may lack unnamed key reads.
function M.read()
    local active = {}
    for _, def in ipairs(definitions) do
        local id, key, expected = table.unpack(def)
        local read = R.game.get
        if type(key) == "number" then
            read = R.game.get_key
        elseif R.game.keys and not R.game.keys[key] then
            read = nil
        end
        if read then
            local ok, value = pcall(read, key)
            if ok and value == (expected or 1) then active[#active+1] = id end
        end
    end
    if #active > 0 then return table.concat(active, "|") end
end

return M
