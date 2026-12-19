-- Standard telemetry omits SDK-private diagnostics.
-- RSMM reserves the pointer toolkit used by these modules for its own SDK.
local function idle() end
return { cost = idle, generated = idle, target = idle, reset = idle, attach = idle, clear = idle, refresh = idle }
