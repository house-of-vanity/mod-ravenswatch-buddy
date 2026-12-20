package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local mem = {}
local R = {log = function() end, debug = {}, interact = {}}
package.loaded.rsmm = R
function R.debug.find_u32(base, low, opts)
    assert(opts.log == false)
    local hits = {}
    for off = 0, opts.max_off - 4, 4 do
        if mem[base + off] == low and mem[base + off + 4] == opts.pairs_with then
            hits[#hits + 1] = {off=off}
        end
    end
    return hits
end
local identity = require "identity"
local function check(id, source)
    local actual, via = identity.lookup(100000, {[200000]="0x2a:0x2b",[300000]="0xffffffffffffffff:0x2c"},
        {["0x2a:0x2b"]="Apple",["0xffffffffffffffff:0x2c"]="Pear"}, {apple="Apple",pear="Pear"})
    assert(id == actual and source == via)
end
mem = {[100008]=200000,[100012]=0}
check("Apple","source+8")
mem = {[100136]=42,[100140]=0,[100144]=43,[100148]=0}
check("Apple","guid+136")
mem[100148] = 1
check(nil,nil)
mem = {[100008]=0xffffffff,[100012]=0xffffffff,[100016]=44,[100020]=0}
check("Pear","guid+8")
mem[100024], mem[100028] = 200000, 0
check(nil,"ambiguous")
mem = {}
R.interact.name = function() return "apple", 40, {{text="apple"}} end
check(nil,nil)
R.interact.name = function() return "apple", 40, {{text="apple", via="EntitySettings"}} end
check("Apple","resource+40")

local label = "items/Unknown.entity.ot"
R.interact.name = function() return label, 40, {{text=label, via="EntitySettings"}} end
check(nil,"catalog_miss")
R.interact.name = function() return label, 40, {{text=label}} end
check(nil,nil)
