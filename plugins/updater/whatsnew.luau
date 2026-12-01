--!strict
-- What's New after an update (`whats-new-machine.ts`, `whats-new.tsx`): at startup an unchanged
-- version shows nothing; the first run and disabled release notes only remember the version;
-- otherwise the channel's notes load: on beta those the build carries since the commit seen last,
-- elsewhere the changelog's desktop highlights since the version seen last. It only moves
-- forward, so results match on the phase.

local whatsnew = {}

-- Bounds the changelog request, so a stalled connection never opens a dialog mid-session.
whatsnew.TIMEOUT = 15

whatsnew.CHANGELOG_URL = "https://api.github.com/repos/highstate-io/highstate-rune/releases"

export type Highlight = { title: string, description: string, media: { type: string, src: string, alt: string? }? }

export type Content = { highlights: { Highlight } }

export type Init = {
    version: string?,
    previousVersion: string?,
    enabled: boolean,
}

export type State = { status: "loading", version: string } | { status: "done" }

export type Event =
    { type: "loaded", content: Content? }
    | { type: "load.failed" }
    | { type: "load.timed-out" }
    | { type: "disabled" }
    | { type: "disposed" }

export type Effect =
    { type: "load", previousVersion: string, version: string, timeout: number }
    | { type: "abort-load" }
    | { type: "mark-seen", version: string }
    | { type: "open", content: Content }

local DONE: State = { status = "done" }

function whatsnew.init(input: Init): (State, { Effect })
    local version = input.version
    if not version or input.previousVersion == version then
        return DONE, {}
    end
    if not input.previousVersion or not input.enabled then
        return DONE, { { type = "mark-seen", version = version } }
    end
    local previous = input.previousVersion :: string
    return { status = "loading", version = version },
        { { type = "load", previousVersion = previous, version = version, timeout = whatsnew.TIMEOUT } }
end

function whatsnew.transition(state: State, event: Event): (State, { Effect })
    if state.status == "done" then
        return state, {}
    end
    -- A failed or abandoned load leaves the release unseen, so the next start tries again.
    if event.type == "load.failed" or event.type == "load.timed-out" or event.type == "disposed" then
        return DONE, { { type = "abort-load" } }
    end
    local seen: { Effect } = { { type = "abort-load" }, { type = "mark-seen", version = state.version } }
    local content = if event.type == "loaded" then event.content else nil
    if not content or #content.highlights == 0 then
        return DONE, seen
    end
    table.insert(seen, { type = "open", content = content })
    return DONE, seen
end

-- A trimmed, non-empty string, or a number written out.
local function text(value: any): string?
    if type(value) == "number" then
        return tostring(value)
    end
    if type(value) ~= "string" then
        return nil
    end
    local trimmed = string.match(value, "^%s*(.-)%s*$") :: string
    return if trimmed == "" then nil else trimmed
end

local function normalize(value: string?): string?
    local v = text(value)
    if not v then
        return nil
    end
    return if string.sub(v, 1, 1) == "v" or string.sub(v, 1, 1) == "V" then string.sub(v, 2) else v
end

-- The desktop highlights of the releases from `current` back to `previous`, at most 5, each once.
function whatsnew.highlights(changelog: any, current: string, previous: string): { Highlight }
    if type(changelog) ~= "table" then
        return {}
    end
    local out: { Highlight } = {}
    local inRange = false
    for _, release in changelog do
        if type(release) ~= "table" or release.draft then
            continue
        end
        local tag = normalize(release.tag_name)
        if tag == normalize(previous) then
            break
        end
        if tag == normalize(current) then
            inRange = true
        end
        local body = text(release.body)
        if inRange and body and tag then
            table.insert(out, { title = text(release.name) or tag, description = body })
            if #out == 5 then
                break
            end
        end
    end
    return out
end

return whatsnew
