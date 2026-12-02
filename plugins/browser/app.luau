--!strict
-- One app instance owns device-local browser history across windows, sessions and servers.
-- Windows read from the store and submit changes through `browser.history` so concurrent visits
-- cannot overwrite each other.

local plugin = require("@opencode/plugin")
local history = require("./history")

return plugin.defineApp(function(ctx)
    local Store = ctx:GetService("Store")
    local Contracts = ctx:GetService("Contracts")
    local stored = Store:Value("history", { visits = {} })

    local function visits(): { history.Visit }
        local value = stored:Get()
        return if type(value) == "table" and type(value.visits) == "table" then value.visits else {}
    end

    Contracts:Provide("browser.history", {
        -- A page a window showed, once loaded: first in the list, replacing an earlier visit of
        -- its address.
        remember = function(url: string, title: string, icon: string?)
            if history.recordable(url) then
                stored:Set({ visits = history.remember(visits(), { url = url, title = title, icon = icon }) })
            end
        end,
        forget = function(url: string)
            stored:Set({ visits = history.forget(visits(), url) })
        end,
        clear = function()
            stored:Set({ visits = {} })
        end,
    })
end)
