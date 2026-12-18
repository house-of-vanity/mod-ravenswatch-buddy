-- Only report the existing registrations. Arming a hook does not prove it fired.
local R = require "rsmm"
local M = {}
local status = {}

function M.observe(key, name, signature, callback)
    local result = "unsupported"
    if R.debug and type(R.debug.observe) == "function" then
        local ok, armed = pcall(R.debug.observe, name, signature, callback)
        if ok then
            result = armed and "armed" or "unavailable"
        elseif type(armed) == "string" and armed:find("raw native access disabled", 1, true) then
            result = "restricted"
        else
            result = "error"
        end
    end
    status[key] = result
    R.log("[buddy] observer", key, result)
    return result == "armed"
end

function M.meta()
    return {heartbeat=os.time(), sdk_tier=status.tier, sdk_grant=status.grant,
        sdk_registration=status.registration}
end

return M
