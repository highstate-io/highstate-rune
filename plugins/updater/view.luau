--!strict
-- Preferences > Updates.

local ui = require("@opencode/ui")

local view = {}

function view.section(
    i18n: I18n,
    v: View,
    input: {
        showInstallOnQuit: boolean,
        installOnQuit: boolean,
        installOnQuitDisabled: boolean,
        label: string,
        description: string?,
        enabled: boolean,
        toggleInstallOnQuit: (on: boolean) -> (),
        run: () -> (),
    }
): UiNode
    local rows: { UiNode } = {}
    if input.showInstallOnQuit then
        table.insert(
            rows,
            ui.settingsRow(
                { id = "settings-install-on-quit", title = i18n:T("installOnQuit.title"), description = i18n:T("installOnQuit.description") },
                ui.switch({
                    key = "install-on-quit-switch",
                    label = i18n:T("installOnQuit.title"),
                    disabled = input.installOnQuitDisabled,
                    checked = if input.installOnQuitDisabled then false else input.installOnQuit,
                    onChange = v:Handler(function(event)
                        input.toggleInstallOnQuit((event :: any).checked == true)
                    end),
                })
            )
        )
    end
    table.insert(
        rows,
        ui.settingsRow(
            { id = "settings-check-updates", title = i18n:T("check.title"), description = i18n:T(input.description or "check.description") },
            ui.button({
                key = "check-updates-button",
                text = i18n:T(input.label),
                disabled = not input.enabled,
                onPress = v:Handler(input.run),
            })
        )
    )
    return ui.settingsList({ key = "settings-updates", title = i18n:T("section.title") }, rows)
end

return view
