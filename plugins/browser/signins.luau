--!strict
-- Offer to import sign-ins and browsing history from an installed browser until the user imports or
-- declines. Show a bar on a signed-out site or a card on the new tab page. After importing data,
-- show confirmation for five seconds or until dismissed.

local ui = require("@opencode/ui")

local signins = {}

export type Choice = {
    sourceId: string,
    sourceName: string,
    profileId: string,
    label: string,
    -- Profile name when the source browser has multiple profiles; otherwise nil.
    profileName: string?,
}

export type Message = {
    text: string,
    error: boolean,
}

export type Env = {
    I18n: I18nService,
    Menu: MenuService,
    choices: () -> { Choice },
    icon: (sourceId: string) -> ImageId?,
    blocked: () -> boolean,
    importing: (choice: Choice) -> boolean,
    message: () -> Message?,
    confirmed: () -> { choice: Choice?, text: string }?,
    run: (choice: Choice) -> (),
    -- Opens the import dialog for this profile with its sites listed.
    choose: (choice: Choice) -> (),
    decline: () -> (),
    more: () -> (),
    close: () -> (),
}

-- Preserve source order so the last-used browser appears first. Include profile names only when
-- needed to distinguish choices within a browser.
function signins.choices(sources: { any }): { Choice }
    local out: { Choice } = {}
    for _, source in sources do
        for _, profile in source.profiles do
            table.insert(out, {
                sourceId = source.id,
                sourceName = source.name,
                profileId = profile.id,
                label = if #source.profiles > 1 then `{source.name} · {profile.name}` else source.name,
                profileName = if #source.profiles > 1 then profile.name else nil,
            })
        end
    end
    return out
end

local BODY = table.freeze({ size = 13, weight = "regular", lineHeight = 16, color = "text-base", wrap = true })
local NAME = table.freeze({ size = 13, weight = "medium", lineHeight = 16, color = "text-base", truncate = true })

-- Show the browser's own icon at 20 px (16 px in a menu), or a muted globe if unavailable.
local function glyph(env: Env, sourceId: string?): ui.Node
    local image = if sourceId then env.icon(sourceId) else nil
    if image ~= nil then
        return ui.image({ image = image, w = 20, h = 20, fit = "contain", shrink = false })
    end
    return ui.row({ w = 20, h = 20, center = true, shrink = false }, {
        ui.icon("outline-globe", { size = 16, color = "icon-weak" }),
    })
end

local function messageText(message: Message, props: { [string]: any }): ui.Node
    local style: { [string]: any } = table.clone(BODY)
    for k, v in props do
        style[k] = v
    end
    style.role = if message.error then "alert" else "status"
    style.color = if message.error then "status-danger" else "text-base"
    return ui.text(message.text, style :: any)
end

-- The bar has a surface-1 background, a muted 0.5 px bottom border and 12 px horizontal and 8 px vertical padding.
-- The card has 8 px corners and a muted 0.5 px inset border, inside a 608 px column 48 px from the top.
local function frame(variant: string, key: string, role: string?, label: string?, children: { ui.Node }): ui.Node
    local row = ui.row({
        key = key,
        role = role :: any,
        label = label,
        w = "full",
        gap = 12,
        px = 12,
        py = 8,
        align = "center",
        fill = "surface-1",
        radius = if variant == "card" then 8 else nil,
        border = if variant == "card" then "border-weak" else nil,
        borderWidth = if variant == "card" then 0.5 else nil,
    }, children)
    if variant == "card" then
        return ui.col({ w = "full", maxW = 608, px = 24, pt = 48 }, { row })
    end
    return ui.col({ w = "full", shrink = false }, { row, ui.divider({ color = "border-weak" } :: any) })
end

local function closeButton(env: Env, view: View, key: string, label: string, press: () -> ()): ui.Node
    return ui.iconButton({
        key = key,
        icon = "close",
        variant = "ghost-muted",
        size = "large",
        label = label,
        help = label,
        helpSide = "top",
        onPress = view:Handler(function()
            press()
        end),
    })
end

-- Replace the import offer with a dismissible summary of what was imported.
local function confirmation(env: Env, view: View, variant: string, done: { choice: Choice?, text: string }): ui.Node
    return frame(variant, "browser-signins", "status", nil, {
        glyph(env, if done.choice then done.choice.sourceId else nil),
        ui.icon("check", { size = 16, color = "status-success" }),
        ui.text(done.text, BODY, { grow = 1, shrink = true, minW = 0 }),
        closeButton(env, view, "browser-signins-close", env.I18n:T("common.close"), env.close),
    })
end

-- The bar offers import from the last-used browser. Its menu includes other sources, site selection, and more import options.
local function bar(env: Env, view: View, choices: { Choice }): ui.Node
    local first = choices[1]
    local message = env.message()
    local blocked = env.blocked()
    local menuKey = "browser-signins-more"
    local words = if message ~= nil
        then messageText(message, { grow = 1, shrink = true, minW = 0 })
        else ui.text(env.I18n:T("signins.bar", { browser = first.label }), BODY, { grow = 1, shrink = true, minW = 0 })
    return frame("bar", "browser-signins", nil, env.I18n:T("signins.title"), {
        glyph(env, first.sourceId),
        words,
        ui.row({ gap = 4, align = "center", shrink = false }, {
            ui.button({
                key = "browser-signins-import",
                text = env.I18n:T("signins.action"),
                size = "small",
                variant = "contrast",
                disabled = blocked,
                loading = env.importing(first),
                onPress = view:Handler(function()
                    env.run(first)
                end),
            }),
            ui.iconButton({
                key = menuKey,
                icon = "outline-chevron-down",
                variant = "ghost-muted",
                size = "large",
                label = env.I18n:T("signins.other"),
                help = env.I18n:T("signins.other"),
                helpSide = "top",
                menuTrigger = true,
                onPress = view:Handler(function()
                    local items: { MenuEntry } = {}
                    for i = 2, #choices do
                        table.insert(items, { id = `choice-{i}`, title = choices[i].label, enabled = not blocked })
                    end
                    if #choices > 1 then
                        table.insert(items, { kind = "separator" })
                    end
                    table.insert(items, { id = "choose", title = env.I18n:T("signins.choose"), enabled = not blocked })
                    table.insert(items, { id = "more", title = env.I18n:T("signins.more") })
                    local picked = env.Menu:OpenAsync({ anchorKey = menuKey, items = items, label = env.I18n:T("signins.other"), align = "end", width = 220 })
                    if picked == "choose" then
                        env.choose(first)
                    elseif picked == "more" then
                        env.more()
                    elseif picked ~= nil then
                        local index = tonumber(string.match(picked, "^choice%-(%d+)$"))
                        local choice = if index then choices[index] else nil
                        if choice then
                            env.run(choice)
                        end
                    end
                end),
            }),
            closeButton(env, view, "browser-signins-dismiss", env.I18n:T("signins.dismiss"), env.decline),
        }),
    })
end

-- Give each profile its own Import action. The shared “Choose sites to import” action uses the last-used browser.
local function card(env: Env, view: View, choices: { Choice }): ui.Node
    local blocked = env.blocked()
    local rows: { ui.Node } = {}
    for i, choice in choices do
        table.insert(rows, ui.row({ key = `browser-signins-choice-{i}`, w = "full", h = 44, gap = 12, align = "center" }, {
            glyph(env, choice.sourceId),
            ui.text(choice.label, NAME, { grow = 1, shrink = true, minW = 0 }),
            ui.button({
                key = `browser-signins-choice-btn-{i}`,
                text = env.I18n:T("signins.action"),
                size = "small",
                variant = "neutral",
                disabled = blocked,
                loading = env.importing(choice),
                onPress = view:Handler(function()
                    env.run(choice)
                end),
            }),
        }))
        if i < #choices then
            table.insert(rows, ui.divider({ color = "border-base" } :: any))
        end
    end
    local items: { ui.Node } = {
        ui.text(env.I18n:T("signins.title"), NAME),
        ui.col({ w = "full", px = 12, radius = 8, fill = "surface-1", border = "border-weak", borderWidth = 0.5 }, rows),
    }
    local message = env.message()
    if message ~= nil then
        table.insert(items, messageText(message, { lineHeight = 20 }))
    end
    table.insert(items, ui.row({ gap = 4, align = "center" }, {
        ui.button({
            key = "browser-signins-choose",
            text = env.I18n:T("signins.choose"),
            size = "small",
            variant = "ghost",
            disabled = blocked,
            onPress = view:Handler(function()
                env.choose(choices[1])
            end),
        }),
        ui.button({
            key = "browser-signins-decline",
            text = env.I18n:T("signins.dismiss"),
            size = "small",
            variant = "ghost",
            onPress = view:Handler(function()
                env.decline()
            end),
        }),
        ui.button({
            key = "browser-signins-settings",
            text = env.I18n:T("signins.more"),
            size = "small",
            variant = "ghost-muted",
            onPress = view:Handler(function()
                env.more()
            end),
        }),
    }))
    return ui.col({ key = "browser-signins", role = "region", label = env.I18n:T("signins.title"), w = "full", maxW = 608, px = 24, pt = 48, gap = 12 }, items)
end

-- The offer, its confirmation, or nothing (no other browser, or declined / already imported).
function signins.render(env: Env, view: View, variant: "bar" | "card", offering: boolean): ui.Node?
    local done = env.confirmed()
    if done ~= nil then
        return confirmation(env, view, variant, done)
    end
    if not offering then
        return nil
    end
    local choices = env.choices()
    if #choices == 0 then
        return nil
    end
    return if variant == "bar" then bar(env, view, choices) else card(env, view, choices)
end

return signins
