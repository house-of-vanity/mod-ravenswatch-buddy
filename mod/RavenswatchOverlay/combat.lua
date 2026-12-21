local R = require "rsmm"
local M = {}
local inventory_owner = require "inventory_owner"
local kinds = {attack=true, power=true, special=true, defense=true,
    trait=true, ultimate=true, dash=true, other=true}
local counters, run = nil, 0
local window, next_hit, peers, final, epoch
local limit = 100

local function add(key, amount)
    counters[key] = (counters[key] or 0) + amount
end

-- Store a bounded window so recordings and the HUD share the same sample.
local function recent(kind, amount)
    local slot = window[next_hit] or {}
    slot.kind, slot.amount, slot.second = kind, amount, os.time()
    window[next_hit] = slot
    next_hit = next_hit % limit + 1
end

local function positive(n)
    return type(n) == "number" and n > 0 and n < math.huge
end

local function observe(hit)
    if not counters or type(hit) ~= "table" or not positive(hit.amount) then return end
    inventory_owner.hit(hit)
    local amount = hit.amount
    if hit.kind ~= "dealt" then
        -- Only the bookkeeping hook reports processed damage. Resolver
        -- and replicated events can describe the same hit, even on a block.
        if hit.is_local ~= true or hit.source ~= "hero-stats" then return end
        if hit.kind == "taken" then
            add("hits_taken", 1)
            add("damage_taken", amount)
        elseif hit.kind == "discarded" then
            add("discarded_hits", 1)
            add("discarded_damage", amount)
        end
        return
    end
    local kind = kinds[hit.damage_kind] and hit.damage_kind or "other"
    if hit.is_local ~= true then
        if hit.is_local ~= false or type(hit.slot) ~= "number"
            or hit.slot < 1 or hit.slot > 4 or hit.slot % 1 ~= 0 then return end
        local index
        for i, slot in ipairs(peers) do
            if slot == hit.slot then index = i; break end
        end
        if not index then
            if #peers >= 3 then return end
            index = #peers + 1
            peers[index] = hit.slot
        end
        local prefix = "party_" .. index .. "_"
        counters[prefix .. "slot"] = hit.slot
        counters[prefix .. "epoch"] = epoch
        counters[prefix .. "label"] = "Ally " .. index
        if hit.is_enemy == true then
            add(prefix .. "enemy_hits", 1)
            if type(hit.killed) == "boolean" then
                add(prefix .. "enemy_kills", hit.killed and 1 or 0)
            end
        end
        add(prefix .. "dealt_" .. kind, amount)
        local key = hit.is_enemy == true and ("enemy_damage_" .. kind)
            or (hit.is_enemy == false and "scenery_damage" or "unknown_target_damage")
        add(prefix .. key, amount)
        return
    end
    add("dealt_" .. kind, amount)
    if hit.is_enemy == true then
        add("enemy_damage_" .. kind, amount)
        add("enemy_hits_" .. kind, 1)
        if type(hit.killed) == "boolean" then
            add("enemy_kills_" .. kind, hit.killed and 1 or 0)
        end
        recent(kind, amount)
    elseif hit.is_enemy == false then
        add("scenery_damage", amount)
    else
        add("unknown_target_damage", amount)
    end
end

-- Keep our own run totals. Other mods may share the SDK meter.
local function connect()
    if not R.damage or not R.damage.on or not R.damage.enable then return false end
    if not R.damage.enable() then return false end
    -- SDK 69 ignores this option. Newer loaders can publish rejected hits.
    R.damage.on(observe, {discarded=true})
    return true
end
local ok, enabled = pcall(connect)
if ok and enabled then
    R.on("run:start", function()
        final = nil
        run, epoch = run + 1, 0
        window, next_hit, peers = {}, 1, {}
        counters = {combat_run=run, party_epoch=epoch}
    end)
    -- SDK slots can change owners when controllers respawn on a new map.
    R.on("gameplay:MAP_GENERATION_DONE", function()
        if not counters then return end
        for key in pairs(counters) do
            if key:match("^party_") then counters[key] = nil end
        end
        peers, epoch = {}, epoch + 1
        counters.party_epoch = epoch
    end)
    R.on("run:end", function()
        final = counters or final
        if counters and R.log then
            local totals = {}
            for kind in pairs(kinds) do
                local n = counters["enemy_damage_" .. kind]
                if n then totals[#totals + 1] = string.format("%s=%.2f", kind, n) end
            end
            table.sort(totals)
            R.log("[buddy] session enemy damage", table.concat(totals, " "),
                "scenery", counters.scenery_damage or 0, "unknown", counters.unknown_target_damage or 0)
        end
        counters, window, peers = nil, nil, nil
    end)
end

function M.result(row)
    local totals = counters or final
    if not totals then return end
    row.final_run = totals.combat_run
    -- Include the last hit between the last regular sample and run:end.
    for kind in pairs(kinds) do
        row["final_damage_" .. kind] = totals["enemy_damage_" .. kind] or 0
    end
    for key, value in pairs(totals) do
        if key ~= "combat_run" and not key:match("^enemy_damage_") then
            row["final_" .. key] = value
        end
    end
end

function M.attach(row, engine)
    if not counters then return end
    if type(engine) == "table" and positive(engine.best) then row.engine_best_hit = engine.best end
    for key, value in pairs(counters) do row[key] = value end
    -- Group simultaneous hits so one area attack cannot dominate a sample.
    local totals, active = {}, {}
    for _, hit in ipairs(window) do
        active[hit.second] = true
        local t = totals[hit.kind]
        if not t then
            t = {amount=0, hits=0, burst=0, seconds={}}
            totals[hit.kind] = t
        end
        t.amount, t.hits = t.amount + hit.amount, t.hits + 1
        local burst = (t.seconds[hit.second] or 0) + hit.amount
        t.seconds[hit.second] = burst
        t.burst = math.max(t.burst, burst)
    end
    -- Enemy hits can share a timestamp (bursts or multiple targets).
    local function seconds(buckets)
        local n = 0
        for _ in pairs(buckets) do n = n + 1 end
        return n
    end
    if totals.attack then
        row.recent_attack_seconds = seconds(totals.attack.seconds)
        row.recent_enemy_seconds = seconds(active)
    end
    for kind, t in pairs(totals) do
        row["recent_damage_" .. kind] = t.amount
        row["recent_hits_" .. kind] = t.hits
        row["recent_burst_" .. kind] = t.burst
    end
end

return M
