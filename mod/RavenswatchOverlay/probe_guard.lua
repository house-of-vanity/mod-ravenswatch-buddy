-- Require an active advanced observer and the exact RSMM layout stamp.
local R = require "rsmm"
local observers = require "observers"
local M = {}
local build = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68"

local function check()
    local meta = observers.meta()
    if meta.sdk_tier ~= "armed" and meta.sdk_grant ~= "armed" and meta.sdk_registration ~= "armed" then
        return false, "inactive"
    end
    -- R.give.count applies the SDK's runtime executable and loader VA gates.
    local map = require "engine_gen"
    if map._va_build ~= build or R.give.count() < 1 then return false, "build" end
    local d = R.damage
    if not d or type(d._pread) ~= "function" or type(d._pflush) ~= "function" then
        return false, "unsupported"
    end
    return true
end

function M.ready()
    local ok, ready, reason = pcall(check)
    if not ok then return false, "unsupported" end
    return ready, reason
end
return M
