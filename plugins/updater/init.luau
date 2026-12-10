--!strict
-- Connects this window’s update controls to the host updater: the titlebar or sidebar Update
-- pill, Preferences > Updates, and the hidden Check for Updates… command. User-requested
-- checks report results through toasts.

local plugin = require("@opencode/plugin")
local machine = require("@self/machine")
local action = require("@self/action")
local view = require("@self/view")

type InstallOnQuit = { enabled: boolean }

return plugin.defineWindow(function(ctx)
    local I18n = ctx:GetService("I18n")
    local Updater = ctx:GetService("Updater")
    local Store = ctx:GetService("Store")
    local Toast = ctx:GetService("Toast")
    local Contracts = ctx:GetService("Contracts")
    local App = ctx:GetService("App")
    local installOnQuit = Store:Value("installOnQuit", { enabled = false }) :: StoreValue<InstallOnQuit>
    local changed = ctx:CreateSignal()

    -- Guard against imported or manually edited `null` / non-table store values so setup and
    -- Settings › Updates never throw `attempt to index nil`.
    local function asTable(value: any): { [string]: any }
        return if type(value) == "table" then value else {}
    end

    local windowState = machine.initial
    local dispatchWindow: (event: machine.Event) -> ()

    local function requestFailed(message: string?)
        Toast:Show({ title = I18n:T("common.requestFailed"), description = message })
    end

    local function install()
        local err = Updater:InstallAsync()
        if err then
            requestFailed(err)
        end
    end

    -- Update Ready (Restart / Later) or, for a download this install can't put in place by itself
    -- (Linux), Update Available (Download Highstate / Later). One at a time: a newer one replaces it.
    local offer: ToastHandle? = nil
    local function showOffer(version: string, ready: boolean)
        if offer then
            offer:Dismiss()
        end
        offer = Toast:Show({
            title = I18n:T(if ready then "dialog.ready.title" else "dialog.available.title"),
            description = I18n:T(if ready then "dialog.ready.message" else "dialog.available.message", { version = version }),
            persistent = true,
            actions = {
                { label = I18n:T(if ready then "dialog.restart" else "action.download"), variant = "primary", run = function()
                    task.spawn(install)
                end },
                { label = I18n:T("dialog.later"), variant = "secondary" },
            },
        })
    end

    -- A different process placed this version. Withdraw a stale offer and explain why there
    -- is nothing to install. A manual check can ask to see the explanation again.
    local installedVersion: string? = nil
    local function installed(version: string, manual: boolean)
        if offer then
            offer:Dismiss()
            offer = nil
        end
        if manual or version ~= installedVersion then
            Toast:Show({ title = I18n:T("section.title"), description = I18n:T("toast.installed.description", { version = version }) })
        end
        installedVersion = version
    end
    -- Keep the loading toast visible until the check returns, then show its result.
    local function check()
        local checking = Toast:Show({ title = I18n:T("action.checking"), variant = "loading", persistent = true })
        local state = Updater:CheckAsync()
        checking:Dismiss()
        if state.phase == "disabled" then
            Toast:Show({ title = I18n:T("action.unavailable"), description = I18n:T(action(state, nil).description or "check.unavailable") })
        elseif state.phase == "installed" then
            installed(state.version or "", true)
        elseif state.phase == "up-to-date" then
            Toast:Show({
                title = I18n:T("toast.latest.title"),
                description = I18n:T("toast.latest.description", { version = App.Version }),
                variant = "success",
            })
        elseif state.phase == "ready" or state.phase == "download-required" then
            -- Every Linux update requires a download, so show the offer in a toast like a ready update.
            showOffer(state.version or "", state.phase == "ready")
        elseif state.phase == "error" then
            requestFailed(state.error)
        end
    end

    local function runWindow(effect: machine.Effect)
        if effect.type == "toast-failed" then
            requestFailed(effect.message)
            return
        end
        local attempt = effect.attempt
        local work = if effect.action == "check" then check else install
        task.spawn(function()
            local ok, err = pcall(work)
            if not ok then
                requestFailed(tostring(err))
            end
            dispatchWindow({ type = "action.settled", attempt = attempt })
        end)
    end

    dispatchWindow = function(event)
        local next, effects = machine.transition(windowState, event)
        windowState = next
        changed:Fire()
        for _, effect in effects do
            runWindow(effect)
        end
    end

    -- No updater in this build answers that nothing can check or install.
    local function act(name: machine.Action)
        dispatchWindow({ type = "action.requested", action = name, available = Updater:State() ~= nil })
    end

    -- Show the titlebar item while an update is ready, offered as a download or
    -- installing. Its title names what a click does.
    ctx:AddTitlebarItem({
        id = "update",
        show = function()
            local state = Updater:State()
            local phase = state and state.phase
            if phase ~= "ready" and phase ~= "download-required" and phase ~= "installing" then
                return nil
            end
            return {
                label = I18n:T("status.label"),
                title = I18n:T(action(state, windowState).label),
                busy = phase == "installing",
            }
        end,
        run = function()
            act("install")
        end,
    })

    local isDesktop = App.Platform ~= "web"
    local initialUpdaterState = Updater:State()
    local showInstallOnQuit = isDesktop and (initialUpdaterState == nil or initialUpdaterState.error ~= "standalone-only")
    local settingsEntries: { { id: string, title: string } } = {}
    if showInstallOnQuit then
        table.insert(settingsEntries, { id = "settings-install-on-quit", title = I18n:T("installOnQuit.title") })
    end
    table.insert(settingsEntries, { id = "settings-check-updates", title = I18n:T("check.title") })

    ctx:AddSettingsPage({
        id = "updates",
        page = "general",
        title = I18n:T("section.title"),
        entries = settingsEntries,
        render = function(v)
            local state = Updater:State()
            local current = action(state, windowState)
            local updaterDisabled = state == nil or state.phase == "disabled"
            local quitOn = asTable(installOnQuit:Get()).enabled == true
            return v:Memo(
                "updates",
                `{current.label}:{current.description or ""}:{current.run or ""}:{updaterDisabled}:{quitOn}:{changed:Version()}:{I18n:Locale().id}`,
                function()
                    return view.section(I18n, v, {
                        showInstallOnQuit = showInstallOnQuit,
                        installOnQuit = quitOn,
                        installOnQuitDisabled = updaterDisabled,
                        label = current.label,
                        description = current.description,
                        -- Disabled while the action runs, or with no updater in this build.
                        enabled = current.run ~= nil and state ~= nil,
                        toggleInstallOnQuit = function(on)
                            installOnQuit:Set({ enabled = on })
                        end,
                        run = function()
                            local run = action(Updater:State(), windowState).run
                            if run then
                                act(run)
                            end
                        end,
                    })
                end
            )
        end,
    })

    ctx:AddCommand({
        id = "check",
        title = I18n:T("menu.check"),
        hidden = true,
        run = function()
            act("check")
        end,
    })

    -- Only the focused window handles checks requested from the beta app menu.
    local focused = true
    ctx.FocusChanged:Connect(function(f: boolean)
        focused = f
    end)
    Updater.StateChanged:Connect(function(state: UpdaterState?)
        if state and state.phase == "installed" and state.version then
            installed(state.version, false)
        end
    end)
    local menu = Contracts:Use("updater")
    local checks = if menu:State() == "active" then (menu:Get() :: any).checks else 0
    menu.Changed:Connect(function()
        if menu:State() ~= "active" then
            return
        end
        local now = (menu:Get() :: any).checks
        if now ~= checks then
            checks = now
            if focused then
                act("check")
            end
        end
    end)

    ctx.Disposing:Connect(function()
        dispatchWindow({ type = "disposed" })
    end)
end)
