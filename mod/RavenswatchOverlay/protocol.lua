-- RSMM publishes flat scalars. Keep the rolling window in chronological order.
local M = {version=1, limit=12}
function M.stamp(row, recent)
    row.buddy_protocol = M.version
    row.choice_count = recent and #recent or 0
    for i, entry in ipairs(recent or {}) do
        for key, value in pairs(entry) do
            row["choice_" .. i .. "_" .. key] = value
        end
    end
    return row
end
return M
