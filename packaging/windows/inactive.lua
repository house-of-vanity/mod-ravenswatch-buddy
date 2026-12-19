-- Standard telemetry omits the optional marker, reroll cost and Sandman diagnostics.
-- RSMM reserves the pointer toolkit used by these modules for its own SDK.
local function idle() end
return { cost = idle, generated = idle, target = idle, reset = idle, attach = idle, clear = idle }
