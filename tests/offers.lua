package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local screen, scans, unknown = "SandmanMenu", 0, false
package.loaded.rsmm = {
    game = { cached = function() return 1 end },
    give = { count = function() return 104 end },
    ui = { open = function() return {{class = screen, ptr = 123456}} end },
    log = function() end,
    rtti = { name = function(p)
        if p == 200000 then return "oe::dt::oCDtEntityCpntMagicalObjectsDrop" end
        return "Unrelated"
    end },
    debug = { find_arrays = function(menu, opts)
        scans = scans + 1
        assert(menu == 123456 and opts.data_off == 0x230 and opts.count_off == 0x238)
        assert(not opts.check_entry(1, 200001, 0))
        assert(opts.check_entry(1, 200000, 0))
        assert(opts.check_entry(unknown and 3 or 2, 200000, 1))
        return {{off=0x138,holder=200000,count=2},{off=0x140,holder=200000,count=2}}
    end },
}
package.loaded.inventory = {
    progress = function() return "ready" end,
    definition = function(p) return ({"Damage_Attack","Reduce_Primary_CD"})[p] end,
}
local offers = require "offers"
local row = {}
offers.sample(screen, 1, 2)
offers.sample(screen, 1, 2)
offers.attach(row)
assert(scans == 1 and row.stock_probe == "Damage_Attack|Reduce_Primary_CD")
offers.clear()
offers.attach(row)
assert(row.stock_probe == nil)
screen = "SelectionMenu"
offers.sample(screen, 2, 2)
unknown = true
offers.sample(screen, 2, 1)
offers.attach(row)
assert(scans == 3 and row.stock_probe == "Damage_Attack|?")
