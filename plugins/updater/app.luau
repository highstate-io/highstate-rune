--!strict
-- Keep the published contract available to plugins after moving update checks
-- from the session menu to standalone Highstate.

local plugin = require("@opencode/plugin")

return plugin.defineApp(function(ctx)
    local Contracts = ctx:GetService("Contracts")
    Contracts:Provide("updater", { checks = 0 })
end)