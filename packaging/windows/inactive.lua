-- Standard telemetry omits the optional marker, reroll and Sandman diagnostics.
-- RSMM reserves the pointer toolkit used by these modules for its own SDK.
local function idle() end
return { generated = idle, target = idle, reset = idle, attach = idle, clear = idle }
