package.path = "mod/RavenswatchOverlay/?.lua;" .. package.path
local base = 0x58000000
local build = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68"
local menu = {kind="menu", class="SandmanMenu", ptr=base}
local ui = {{kind="root", class="BookMenu"}, menu}
local memory, types, ids, components, instances = {}, {}, {}, {}, {}
local reads, flushes, armed, count = 0, 0, true, 104
local function read(p)
    reads = reads + 1
    return memory[p]
end
package.loaded.engine_gen = {_va_build=build}
package.loaded.rsmm = {
    ptr = {
        plausible = function(p) return p and p >= base and p % 8 == 0 end,
        vector_valid = function(p, data, size, opts)
            assert(data == 0x190 and size == 0x198)
            return opts.check_entry(components[p])
        end,
    },
    rtti = {name=function(p) return types[p] end},
    ui = {open=function() return ui end},
    give = {count=function() return count end},
    damage = {_pread=read, _pflush=function() flushes = flushes + 1 end},
}
package.loaded.observers = {meta=function() return {sdk_grant=armed and "armed" or "restricted"} end}
package.loaded.inventory = {resource=function(owner) return ids[owner] end}
local offers = require "offers"
types[base] = "oCDtEntityCpntSandmanMenuUiController"
local function object(p, id)
    types[p], types[p+0x100] = "oCDtEntityCpntMagicalObject", "oCEntity"
    memory[p+8], components[p+0x100], ids[p+0x100] = p+0x100, p, id
end
for i = 0, 6 do
    local drop, n = base + 0x10000 + i*0x1000, i == 0 and 4 or 1
    types[drop] = "oCDtEntityCpntMagicalObjectsDrop"
    memory[base+0x138+8*i] = drop
    memory[drop+0x230], memory[drop+0x238] = drop+0x400, n
    memory[drop+0x250], memory[drop+0x258] = drop+0x500, n
    for j = 0, n-1 do
        local def, index = drop+0x600+0x20*j, #instances+1
        local item = def+0x200
        instances[index] = item
        object(def, "id"..index)
        object(item, "id"..index)
        memory[drop+0x400+8*j], memory[drop+0x500+8*j] = def, item
    end
end
local function slot(i) return base+0x170+(i-1)*0x20 end
local function viewer(i) return base+0x30000+0x1000*i end
local function sold(i, flag) memory[slot(i)], memory[viewer(i)+0x5e1] = flag, flag end
for i, index in ipairs({2,1,5,6,9,8}) do
    types[viewer(i)] = "oe::dt::MagicalObjectUiViewerEntityCpnt"
    memory[slot(i)+0x10], memory[viewer(i)+0xf0] = viewer(i), instances[index]
    sold(i, 0)
end

local row = {selection_kind="shop", selection_screen="SandmanMenu", selection_serial=1}
local function expect(status, slots)
    offers.attach(row)
    assert(row.shop_slots_status == status, tostring(row.shop_slots_status))
    assert(row.shop_slots == slots and not row.stock_probe)
    if not slots then assert(not row.shop_slots_matched) end
end
armed = false
expect("inactive")
armed = true
package.loaded.engine_gen._va_build = "other"
expect("build")
package.loaded.engine_gen._va_build, count = build, 0
expect("build")
count = 104
assert(reads == 0)
local first = "id2=0|id1=0|id5=0|id6=0|id9=0|id8=0"
expect("pending")
expect("sampled", first)
assert(row.shop_slots_matched == 6 and flushes == 4)
row.shop_purchases = 1
expect("pending")
sold(4, 1)
expect("pending")
expect("sampled", first:gsub("id6=0","id6=1"))
sold(4, 0)
expect("pending")
expect("sampled", first)
memory[viewer(1)+0xf0] = instances[1]
expect("pending")
expect("sampled", first:gsub("id2","id1"))
memory[viewer(1)+0xf0] = 0
expect("unbound")
memory[viewer(1)+0xf0] = instances[2]
expect("pending")
row.selection_serial = 2
expect("pending")
offers.clear()
expect("pending")
ui[3] = {kind="modal"}
expect("menu")
ui[3] = nil
memory[viewer(1)+0x5e1] = 1
expect("sold")
sold(1, 0)
memory[slot(2)+0x10] = viewer(1)
expect("viewer")
memory[slot(2)+0x10] = viewer(2)
ids[instances[2]+0x100] = "other"
expect("conflict")
ids[instances[2]+0x100] = nil
expect("pending")
expect("sampled", first)
assert(row.shop_slots_matched == 5)
local drop = memory[base+0x138]
memory[drop+0x258] = 3
expect("count")
memory[drop+0x258] = 4
local once = true
package.loaded.rsmm.ui.open = function()
    if once then once = false; return ui end
    return {}
end
expect("closed")
local before = flushes
package.loaded.rsmm.damage._pread = function() error("read failed") end
package.loaded.rsmm.ui.open = function() return ui end
expect("unreadable")
assert(flushes == before + 2)
row.selection_kind = "mirror"
expect(nil)
