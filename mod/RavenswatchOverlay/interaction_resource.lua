local R = require "rsmm"

return function(entity, strict)
    -- Passing the event itself lets the SDK fall back to the actor.
    local ok, path, off, hits = pcall(R.interact.name, entity)
    if not ok or type(path) ~= "string" then return end
    local name = path:match("([^/\\]+)$")
    name = name and name:gsub("%.entity%.ot$", "")
    if not name or #name > 120 or not name:match("^[%w_ '%.%-]+$") then return end
    local id = name:gsub("[' ]+", "_")
    if id:lower():match("^hero_") then return end
    if strict or id:match("^Refugee_Scenario_") then
        local hit = type(hits) == "table" and hits[1]
        if not (hit and hit.via and hit.text == path and off == 0x28) then return end
    end
    return id
end
