-- Experimental component activity, never a verdict about rendered icons.
local R = require "rsmm"
local guard = require "probe_guard"
local roles = require "marker_roles"
local resource = require "interaction_resource"
local M = {}
local MAX_OWNERS, MAX_SCANS = 32, 96
local order = {"big", "small", "display", "detected", "activated"}
local tracked, offset, scans, count, changes, dropped, status

function M.reset()
    tracked, offset, scans, count, changes, dropped, status = {}, nil, 0, 0, 0, 0, "waiting"
end
M.reset()

local function class(ptr)
    if not R.ptr.plausible(ptr) then return end
    local name = R.rtti.name(ptr)
    return name and name:match("([^:]+)$")
end

-- SDK entity.lua part names. Compare only exact, terminated names.
local function role_of(read, settings)
    if not R.ptr.plausible(settings) then return end
    local p = read(settings + 0xe8, 8)
    if not R.ptr.plausible(p) then return end
    local name = ""
    for i = 0, 36, 4 do
        local word = read(p + i, 4)
        if not word then return end
        local chunk = string.pack("<I4", word)
        local stop = chunk:find("\0", 1, true)
        if stop then return roles.names[name .. chunk:sub(1, stop - 1)] end
        name = name .. chunk
    end
end

-- Check identity, ownership and slot membership before each guarded flag read.
-- The active bit is the one used by RSMM hook_ui_state.cpp::trace_after.
local function sample(read, owner)
    local entity = owner.entity
    if read(entity, 8) ~= owner.vtable or read(entity + 0x28, 8) ~= owner.template
        or read(entity + 0x190, 8) ~= owner.array or read(entity + 0x198, 4) ~= owner.size then return end
    local bits = {}
    for _, role in ipairs(order) do
        local part = owner[role]
        if part then
            local p = part.ptr
            if read(part.slot, 8) ~= p or read(p, 8) ~= part.vtable
                or read(p + 8, 8) ~= entity or read(p + 0x10, 8) ~= part.settings then return end
            local flags = read(p + 0x64, 1)
            if not flags then return end
            bits[#bits + 1] = role .. (flags & 8 == 8 and "+" or "-")
        end
    end
    return table.concat(bits, ",")
end

-- Same world transform as SDK 69 R.interact. Do not assign a tile by distance.
local function position(read, entity)
    local xyz = {}
    for i = 0, 2 do
        local word = read(entity + 0x2e0 + i*4, 4)
        if not word then return end
        local value = string.unpack("<f", string.pack("<I4", word))
        if value ~= value or math.abs(value) > 1e6 then return end
        xyz[i+1] = string.format("%.2f", value)
    end
    return table.concat(xyz, ",")
end

local function scan(read, entity, info)
    info.name = resource(entity, true)
    info.position = position(read, entity)
    local parts = R.entity.components(entity)
    if not parts or #parts == 0 or #parts > 256 then return "components" end
    local owner = {entity=entity, vtable=read(entity, 8), template=read(entity + 0x28, 8),
        array=read(entity + 0x190, 8), size=#parts}
    if not owner.vtable or not R.ptr.plausible(owner.template)
        or not R.ptr.plausible(owner.array) then return "layout" end
    for i, part in ipairs(parts) do
        local p = part.ptr
        local kind = class(p)
        if kind == roles.marker or kind == roles.state then
            local settings = read(p + 0x10, 8)
            local role = role_of(read, settings)
            if role then
                local marker = role == "big" or role == "small"
                if owner[role] or marker ~= (kind == roles.marker) then return "ambiguous" end
                local vtable = read(p, 8)
                if not vtable then return "layout" end
                owner[role] = {ptr=p, slot=owner.array + (i-1)*8, vtable=vtable, settings=settings}
            end
        end
    end
    if not owner.big and not owner.small then return "no_marker" end
    R.damage._pflush()
    owner.bits = sample(read, owner)
    if not owner.bits then return "unstable" end
    owner.name, owner.position = info.name, info.position
    info.bits = owner.bits
    tracked[info.id], count = owner, count + 1
    return "tracking"
end

local function inspect(info, dispatcher, target)
    local ready, reason = guard.ready()
    if not ready then return reason end
    if not R.entity or not R.entity.components or not R.interact or not R.interact.name
        or not R.ptr or not R.ptr.plausible or not R.rtti or not R.rtti.name then return "unsupported" end
    if not R.ptr.plausible(dispatcher) then return "dispatcher" end
    -- Only SDK-resolved requests establish the dispatcher layout for this map.
    if target then
        if class(target) ~= "oCEntity" then return "target" end
        local delta = dispatcher - target
        if delta < 8 or delta > 0x4000 or delta % 8 ~= 0 then return "layout" end
        if offset and offset ~= delta then offset = false end
        if offset == nil then offset = delta end
    end
    if offset == false then return "conflict" end
    if not offset then return "uncalibrated" end
    local entity = dispatcher - offset
    if class(entity) ~= "oCEntity" then return "entity" end
    local owner = tracked[info.id]
    if owner then
        R.damage._pflush()
        if owner.entity ~= entity then return "unstable" end
        info.bits = sample(R.damage._pread, owner)
        if not info.bits then return "unstable" end
        info.name, info.position = owner.name, owner.position
        return "tracking"
    end
    if scans >= MAX_SCANS or count >= MAX_OWNERS then return "limit" end
    scans = scans + 1
    R.damage._pflush()
    return scan(R.damage._pread, entity, info)
end

function M.target(dispatcher, id, entity)
    local info = {id=id}
    local ok, result = pcall(inspect, info, tonumber(dispatcher), entity)
    status = ok and result or "unreadable"
    if not ok then return {status=status} end
    info.status = status
    return info
end

-- Poll only positively identified owners. Lost identity is an unknown state.
function M.refresh(record)
    if count == 0 then return end
    local ready, reason = guard.ready()
    if offset == false then ready, reason = false, "conflict" end
    if ready and not pcall(R.damage._pflush) then ready, reason = false, "unreadable" end
    if not ready then status = reason end
    for id, owner in pairs(tracked) do
        local ok, bits
        if ready then ok, bits = pcall(sample, R.damage._pread, owner) end
        if not ok or not bits then
            tracked[id], count, dropped = nil, count - 1, dropped + 1
            if status == "tracking" and count == 0 then status = "lost" end
            record("lost", id)
        elseif bits ~= owner.bits then
            owner.bits, changes = bits, changes + 1
            record("state", id, nil, nil, {bits=bits, name=owner.name})
        end
    end
end

function M.attach(row)
    row.map_probe, row.map_probe_scans = status, scans
    row.map_probe_owners, row.map_probe_changes, row.map_probe_lost = count, changes, dropped
    if count > 0 then
        local readings = {}
        for id, owner in pairs(tracked) do readings[#readings + 1] = id .. ":" .. owner.bits end
        table.sort(readings)
        row.map_probe_states = table.concat(readings, "|")
    end
end
return M
