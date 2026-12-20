package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local protocol = require "protocol"
local idle = protocol.stamp({buddy_status="ready"})
assert(idle.buddy_protocol == 1 and idle.choice_count == 0)
local entries = {}
for i=1,12 do entries[i] = {serial=i, event="ui:open", time=9876, class="SelectionMenu"} end
local row = protocol.stamp({}, entries)
assert(protocol.limit == 12 and row.choice_count == 12)
assert(row.choice_1_serial == 1 and row.choice_12_event == "ui:open")
assert(row.choice_12_time == 9876 and row.choice_12_class == "SelectionMenu")

-- Feed the production window through the CLI during the package smoke test.
if arg[1] == "--emit" then
    local fields = {}
    for key, value in pairs(row) do
        fields[#fields+1] = string.format('"%s":%s', key,
            type(value) == "string" and string.format("%q",value) or tostring(value))
    end
    print('s\toverlay.rows\t[{' .. table.concat(fields,",") .. '}]')
    print('s\toverlay.meta\t{"heartbeat":' .. os.time() .. '}')
end
