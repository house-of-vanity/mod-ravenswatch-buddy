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
        if opts.max_off == 8 then
            assert(menu == 123456 + 0x138 and opts.max_count == 2)
            if opts.check_entry(1, 200000, 0) and opts.check_entry(unknown and 3 or 2, 200000, 1) then
                return {{off=0,holder=200000,count=2}}
            end
            return {}
        end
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
    prototype = function(p) return ({"Damage_Attack","Reduce_Primary_CD"})[p], "pool" end,
    label = tostring,
}
local now = 1
os.time = function() return now end
local offers = require "offers"
local row = {selection_kind = "shop", selection_serial = 1, rerolls = 2}
offers.sample(screen, 1, 2)
offers.sample(screen, 1, 2)
offers.attach(row)
assert(scans == 1 and row.stock_probe == "Damage_Attack|Reduce_Primary_CD")
offers.clear()
offers.attach(row)
assert(row.stock_probe == nil)
screen = "SelectionMenu"
row.selection_kind, row.selection_serial = "item_or_reward", 2
package.loaded.inventory.progress = function() return "pending" end
offers.sample(screen, 2, 2)
package.loaded.inventory.progress = function() return "ready" end
offers.attach(row)
assert(row.stock_labels == "1|2")
row.rerolls = 1
offers.attach(row)
assert(not row.stock_probe)
now = now + 1
unknown = true
offers.sample(screen, 2, 1)
offers.attach(row)
assert(row.stock_labels == "1|3")
assert(scans == 3 and row.stock_probe == "Damage_Attack|?")

now = now + 1
unknown = false
offers.sample(screen, 2, 1)
offers.attach(row)
assert(row.stock_labels == "1|2")
assert(scans == 4 and row.stock_probe == "Damage_Attack|Reduce_Primary_CD")
row.selection_serial = 3
offers.attach(row)
assert(not row.stock_probe)
now = now + 1
unknown = true
for _ = 1, 8 do offers.sample(screen, 3, 1) end
assert(scans == 7)

package.loaded.rsmm.ui.open = function() return {} end
assert(offers.sample(screen, 4, 1) == "menu_missing")
unknown = false
assert(offers.sample(screen, 4, 1, 123456) == "Damage_Attack|Reduce_Primary_CD")
package.loaded.rsmm.game.cached = function() return 0 end
assert(offers.sample(screen, 5, 1) == "menu_flag_off")
assert(offers.sample(screen, 6, 1, 123456) == "Damage_Attack|Reduce_Primary_CD")
row.selection_serial = 6
row.selection_kind = "talent"
offers.attach(row)
assert(not row.stock_probe)

-- No counter change, no close/open, and the previous probe was complete.
package.loaded.rsmm.game.cached = function() return 1 end
package.loaded.rsmm.ui.open = function() return {{class=screen, ptr=123456}} end
row.selection_kind = "item_or_reward"
now = now + 1
unknown = true
offers.sample(screen, 6, 1)
offers.attach(row)
assert(row.stock_labels == "1|3" and row.stock_probe == "Damage_Attack|?")
for _ = 1, 4 do offers.sample(screen, 6, 1) end
now = now + 1
unknown = false
offers.sample(screen, 6, 1)
offers.attach(row)
assert(row.stock_labels == "1|2" and row.stock_probe == "Damage_Attack|Reduce_Primary_CD")
