local R = require "rsmm"
local M = {}
local kinds = {attack=true, power=true, special=true, defense=true,
    trait=true, ultimate=true, dash=true, other=true}
local counters, run = nil, 0
local window, next_hit, peers, final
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

local function observe(hit)
    if not counters or hit.kind ~= "dealt" then return end
    local amount = hit.amount
    if type(amount) ~= "number" or not (amount > 0 and amount < math.huge) then return end
    local kind = kinds[hit.damage_kind] and hit.damage_kind or "other"
    if hit.is_local ~= true then
        if hit.is_local ~= false or type(hit.slot) ~= "number" or hit.slot < 0 then return end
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
        counters[prefix .. "label"] = hit.label or ("Player " .. hit.slot)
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
    R.damage.on(observe)
    return true
end
local ok, enabled = pcall(connect)
if ok and enabled then
    R.on("run:start", function()
        final = nil
        run = run + 1
        window, next_hit, peers = {}, 1, {}
        counters = {combat_run=run}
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
    for kind in pairs(kinds) do
        row["final_damage_" .. kind] = totals["enemy_damage_" .. kind] or 0
    end
end

function M.attach(row)
    if not counters then return end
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
