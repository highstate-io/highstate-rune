--!strict
-- Registers Check for Updates… after About in the app menu. The item is disabled when no updater
-- is running. On beta, each click increments `updater.checks` so the focused window can show
-- progress and results. On other builds, the host handles `updater.check` with a native dialog.
-- The host schedules background checks, downloads and verification.

local plugin = require("@opencode/plugin")

return plugin.defineApp(function(ctx)
    local I18n = ctx:GetService("I18n")
    local Contracts = ctx:GetService("Contracts")
    local Updater = ctx:GetService("Updater")
    local checks = 0

    local function publish()
        Contracts:Provide("updater", { checks = checks })
    end

    publish()

    local function isEnabled(state: UpdaterState?): boolean
        return state ~= nil and state.phase ~= "disabled"
    end

    local currentEnabled = isEnabled(Updater:State())

    local function register(enabled: boolean)
        ctx:AddMenubarItem({
            menu = "app",
            id = "check",
            label = I18n:T("menu.check"),
            enabled = enabled,
            run = function()
                checks += 1
                publish()
            end,
        })
    end

    register(currentEnabled)

    Updater.StateChanged:Connect(function(state: UpdaterState?)
        local next = isEnabled(state)
        if next ~= currentEnabled then
            currentEnabled = next
            register(next)
        end
    end)
end)
