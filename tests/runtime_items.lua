package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local member = true
local R = {
    give = {
        owned_count = function() return 1 end,
        owned = function()
            local first = true
            return function()
                if first then first = false; return 0, 3, 4, 200000 end
            end
        end,
        guid_at = function(i) assert(i == 0); return 1, 2, 400000 end,
    },
    rtti = {name = function(p)
        if p == 100000 then return "oe::dt::oCDtEntityCpntMagicalObjectData" end
        if p == 200000 then return "oCEntity" end
    end},
    debug = {
        find_arrays = function(p, opts)
            assert(p == 100000 and opts.max_off == 16)
            opts.check_entry(member and p or 900000, 200000)
            return {{off=8, holder=200000}}
        end,
        find_u32 = function(p, v, opts)
            assert(p == 100000 + 0x68 and v == 200000 and opts.pairs_with == 0)
            return {{off=0}}
        end,
    },
}
package.loaded.rsmm = R
local runtime = require "runtime_items"
local inventory = {
    resource = function(p) assert(p == 200000); return "Actual" end,
    catalog_id = function(lo, hi)
        if lo == 1 and hi == 2 then return "Parallel" end
        if lo == 3 and hi == 4 then return "GUID" end
    end,
}
local read = runtime.reader(inventory)
assert(read(100000) == "oCDtEntityCpntMagicalObjectData/Actual/1/owner:0:oCEntity:Parallel:GUID")
assert(read(200000) == "oCEntity/Actual/1/same:0:oCEntity:Parallel:GUID")
member = false
assert(read(100000) == "oCDtEntityCpntMagicalObjectData/?/1/object:0:oCEntity:Parallel:GUID")
R.give.owned_count = function() return 2 end
assert(runtime.reader(inventory)(200000) == "oCEntity/Actual/partial")
R.give.owned = nil
assert(runtime.reader(inventory)(200000) == "oCEntity/Actual/unavailable")

member = true
R.rtti.name = function(p)
    if p == 100000 then return "oCDtEntityCpntMagicalObject" end
    return "oCEntity"
end
R.give.owned_count = function() return 1 end
R.give.owned = function()
    return function(_, i)
        if i == nil then return 0, 3, 4, 100000 end
    end
end
local _, resolved = runtime.reader(inventory)(100000)
assert(resolved == "Actual")
member = false
local _, missing = runtime.reader(inventory)(100000)
assert(missing == nil)
member = true
R.debug.find_u32 = function(p, low, opts)
    assert(p == 500000 and low == 100000 and opts.pairs_with == 0)
    return {{off=216}}
end
assert(runtime.merchant(500000, inventory) == "slot+216=Actual")
local _, id, entity = runtime.reader(inventory)(100000)
assert(id == "Actual" and entity == 200000)
R.debug.find_u32 = function(p, low, opts)
    assert(p == 500000 and low == 200000 and opts.pairs_with == 0 and not opts.log)
    return {{off=212}, {off=216}}
end
assert(runtime.owner_refs(500000, {[entity]=id}) == "owner+216=Actual")
assert(runtime.owner_refs(500000, {}) == "no_verified_owners")
