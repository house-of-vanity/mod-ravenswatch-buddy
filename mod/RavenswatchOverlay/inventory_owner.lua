local party = require "party"
-- Compare callback owners with the last local controller that supplied a
-- talent roster. Never dereference a remembered address or publish it.
local R = require "rsmm"
local M = {}
local owner, chapter, checks, wukong
local last_slot, owner_slot, actor, returned, split
local local_only = {local_only = true}

function M.reset()
    owner, chapter, checks, wukong = nil, nil, nil, nil
    last_slot, owner_slot, actor, returned, split = nil, nil, nil, nil, nil
end

-- While a solo form is removed the hero count can briefly disappear or
-- include both actors. Suspend attribution until the scene is consistent.
local function swapping()
    local cached = R.game and R.game.cached
    if not wukong or not cached or not R.run.playing() or party.session_size() then return false end
    local players = cached("game_session_size")
    return (not players or players == 0 or players == 1) and cached("is_connected_to_session") == 0
        and cached("current_chapter") == chapter and cached("is_in_loading_screen") == 0
        and cached("is_in_main_menu") == 0 and (players ~= 1 or cached("hero_count") ~= 1)
end

local function solo_chapter()
    local cached = R.game and R.game.cached
    if party.size() or not cached or (R.game.keys and not R.game.keys.game_session_size)
        or not R.run.playing() or cached("hero_count") ~= 1
        or cached("game_session_size") ~= 1 or cached("is_in_loading_screen") ~= 0
        or cached("is_in_main_menu") ~= 0 then return end
    return cached("current_chapter")
end

-- A solo Transfiguration can create a second local SDK damage row.
-- Use direct actions only, never delayed damage from a previous form.
function M.hit(hit)
    if hit.is_local ~= true or hit.source ~= "hero-stats" or not hit.slot
        or not (hit.kind == "taken" or hit.kind == "dealt" and hit.damage_kind == "attack") then return end
    last_slot = hit.slot
    if not wukong then return end
    if not actor then owner_slot = hit.slot
    elseif owner_slot and hit.slot ~= owner_slot then
        split, returned = true, false
    elseif split then returned = true end
end

function M.confirm(controller, transfiguration)
    if swapping() then return end
    local ch = solo_chapter()
    if ch and controller and controller ~= 0 and R.entity.hero(local_only) == controller then
        -- A missing template cannot establish ownership or revoke a verified
        -- Transfiguration roster on the same local controller.
        if owner ~= controller or chapter ~= ch then checks, wukong = {}, nil end
        owner, chapter = controller, ch
        if transfiguration ~= nil then wukong = transfiguration end
        owner_slot, actor, returned, split = last_slot, nil, nil, nil
    elseif not (wukong and ch == chapter and controller == owner) then
        M.reset()
    end
end

function M.current(current)
    if owner then
        if swapping() then return nil end
        if solo_chapter() ~= chapter then M.reset()
        elseif not current then return owner, checks
        elseif current == owner then
            actor, returned, split = nil, nil, nil
        elseif wukong then
            if current ~= actor then actor, returned, split = current, false, nil end
            return owner, checks
        elseif current ~= owner then
            -- A projectile can temporarily replace the SDK's hero. A different
            -- controller with a working health mirror must establish its own roster.
            local max = R.hp and R.hp.max and R.hp.max()
            if not max or max <= 0 then return owner, checks end
            M.reset()
        end
    end
    return current, checks
end

function M.form(controller)
    if wukong and owner == controller and actor and not swapping() then return not returned end
end

-- UPDATE_OBJECT_UI follows the swap back even when the SDK keeps the
-- temporary hero and both forms shared a single damage slot.
function M.returned()
    if actor then returned = true end
end

function M.matches(controller)
    return controller and controller ~= 0 and controller == M.current(party.hero())
end

return M
