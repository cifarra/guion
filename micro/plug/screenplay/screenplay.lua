-- screenplay: type Fountain in screenplay columns.
-- Fountain ignores leading spaces on everything but action, so the layout
-- is real text and the file stays portable.
VERSION = "1.0.0"

local micro   = import("micro")
local config  = import("micro/config")
local buffer  = import("micro/buffer")
local shell   = import("micro/shell")
local strings = import("strings")

local DIALOGUE, PAREN, CHARACTER = 10, 15, 20 -- columns
local WIDTH = 60                              -- action width / right edge
local EDGE  = DIALOGUE + 35                   -- dialogue right edge
local PAGE  = 55                              -- lines per page

-- helpers ------------------------------------------------------------------

local function sp(n) return string.rep(" ", n) end
local function trim(s) return (s:gsub("^%s+", ""):gsub("%s+$", "")) end
local function blank(s) return s:find("%S") == nil end
local function indent(s) return #s:match("^ *") end

local function len(s) -- in runes
    local _, n = s:gsub("[^\128-\191]", "")
    return n
end

local function isupper(s)
    local u = strings.ToUpper(s)
    return u == s and u ~= strings.ToLower(s)
end

local function active(bp) return bp.Buf:FileType() == "fountain" end
local function line(bp, y)
    if y < 0 or y >= bp.Buf:LinesNum() then return "" end
    return bp.Buf:Line(y)
end

local function replace(bp, y1, y2, text) -- replace whole lines y1..y2
    bp.Buf:Replace(buffer.Loc(0, y1), buffer.Loc(len(line(bp, y2)), y2), text)
end

local function goto_(bp, x, y)
    bp.Cursor:GotoLoc(buffer.Loc(x, y))
    bp.Cursor:StoreVisualX()
    bp:Relocate()
end

local KEYS = { title=1, credit=1, author=1, authors=1, source=1,
    ["draft date"]=1, contact=1, copyright=1, notes=1 }

local function intitle(bp, y)
    local key = line(bp, 0):match("^([%a ]+):")
    if not key or not KEYS[key:lower()] then return false end
    for i = 0, y do if blank(line(bp, i)) then return false end end
    return true
end

local function isscene(s)
    s = s:lower()
    return s:find("^int[%. ]") or s:find("^ext[%. ]") or s:find("^est[%. ]")
        or s:find("^int%.?/ext[%. ]") or s:find("^i/e[%. ]")
        or s:find("^%.[^%.]")
end

local function istransition(s)
    return isupper(s) and s:find(" TO:$") ~= nil
end

local function kind(s)
    local n = indent(s)
    if blank(s) then return "blank" end
    if n >= 30 then return "transition" end
    if n == CHARACTER then return "character" end
    if n == PAREN then return "paren" end
    if n == DIALOGUE then return "dialogue" end
    if isscene(s) then return "scene" end
    return "action"
end

-- split s at the last space that keeps the head within w runes
local function split(s, w)
    local n, cut = 0, nil
    local first = s:find("%S") or 1
    for i = 1, #s do
        local b = s:byte(i)
        if b < 128 or b >= 192 then n = n + 1 end
        if n > w + 1 then break end
        if b == 32 and i > first then cut = i end
    end
    if not cut then return s, "" end
    return (s:sub(1, cut - 1):gsub("%s+$", "")), trim(s:sub(cut + 1))
end

-- name completion ----------------------------------------------------------
-- the rest of a known name is inserted selected: typing replaces it,
-- Enter or Tab keeps it, Backspace drops it

local hint = nil

local function hinted(bp)
    local c = bp.Cursor
    return hint and c:HasSelection() and c.X == hint.x and c.Y == hint.y
end

local function accept(bp)
    local y = bp.Cursor.Y
    hint = nil
    bp.Cursor:ResetSelection()
    goto_(bp, len(line(bp, y)), y)
end

local function suggest(bp)
    hint = nil
    local x, y = bp.Cursor.X, bp.Cursor.Y
    local s = line(bp, y)
    local typed = s:sub(CHARACTER + 1)
    if x ~= len(s) or blank(typed) then return end
    local found
    local function try(i) -- true: stop looking
        local l = line(bp, i)
        if kind(l) ~= "character" then return false end
        local name = trim((trim(l):gsub("%s*[%(%^].*$", "")))
        if name == typed then found = nil; return true end
        if not found and name:sub(1, #typed) == typed then found = name end
        return false
    end
    local stop = false -- nearest speaker above wins, then below
    for i = y - 1, 0, -1 do if try(i) then stop = true; break end end
    if not stop then
        for i = y + 1, bp.Buf:LinesNum() - 1 do if try(i) then break end end
    end
    if not found then return end
    local rest = found:sub(#typed + 1)
    bp.Buf:Insert(buffer.Loc(x, y), rest)
    goto_(bp, x, y)
    bp.Cursor:SetSelectionStart(buffer.Loc(x, y))
    bp.Cursor:SetSelectionEnd(buffer.Loc(x + len(rest), y))
    hint = { x = x, y = y }
end

-- typing -------------------------------------------------------------------

function preRune(bp, r)
    if not active(bp) then return true end
    local c = bp.Cursor
    if hinted(bp) then
        c:DeleteSelection()
        c:ResetSelection()
    end
    if c:HasSelection() then return true end
    local s = line(bp, c.Y)
    if indent(s) == CHARACTER and c.X >= CHARACTER then
        if not trim(s):find("^@") then r = strings.ToUpper(r) end -- @ keeps case
        bp.Buf:Insert(buffer.Loc(c.X, c.Y), r)
        suggest(bp)
        return false
    end
    return true
end

function onRune(bp, r)
    if not active(bp) then return end
    local x, y = bp.Cursor.X, bp.Cursor.Y
    local s = line(bp, y)

    if indent(s) == 0 and not intitle(bp, y) and blank(line(bp, y - 1))
        and isscene(s) and s:find("%.") and not s:find("^%.") then
        local u = strings.ToUpper(s)
        if u ~= s and len(u) == len(s) then
            replace(bp, y, y, u)
            goto_(bp, x, y)
        end
        return
    end

    if kind(s) ~= "dialogue" or len(s:gsub("%s+$", "") .. "") <= EDGE then return end
    -- push overflowing words down through the rest of the speech
    local out, cur, last = {}, s, y
    while true do
        local head, tail = split(cur, EDGE)
        if len((cur:gsub("%s+$", ""))) <= EDGE or tail == "" then
            out[#out + 1] = cur
            break
        end
        out[#out + 1] = head
        cur = sp(DIALOGUE) .. tail
        if #out == 1 and s:find(" $") then cur = cur .. " " end
        local nxt = line(bp, last + 1)
        if kind(nxt) == "dialogue" and not trim(nxt):find("^~") then
            last = last + 1
            cur = (cur:gsub("%s+$", "")) .. " " .. trim(nxt)
        end
    end
    if #out == 1 then return end
    replace(bp, y, last, table.concat(out, "\n"))
    local h = len(out[1])
    if x > h then x, y = DIALOGUE + x - h - 1, y + 1 end
    goto_(bp, x, y)
end

function preInsertNewline(bp)
    if active(bp) and hinted(bp) then accept(bp) end
    if not active(bp) or bp.Cursor:HasSelection() then return true end
    local x, y = bp.Cursor.X, bp.Cursor.Y
    local s = line(bp, y)
    local k, n = kind(s), len(s)

    if k == "blank" then
        if n == 0 then return true end
        replace(bp, y, y, "")
        goto_(bp, 0, y)
        return false
    end
    if intitle(bp, y) then return true end

    if k == "paren" and x >= n - 1 then
        if not s:find("%)%s*$") then s = s .. ")" end
        replace(bp, y, y, s .. "\n" .. sp(DIALOGUE))
        goto_(bp, DIALOGUE, y + 1)
        return false
    end
    if x < n then return true end

    local t = trim(s)
    if k == "character" then
        bp.Buf:Insert(buffer.Loc(n, y), "\n" .. sp(DIALOGUE))
        goto_(bp, DIALOGUE, y + 1)
        return false
    end
    if k == "action" and istransition(t) then
        s = sp(math.max(30, WIDTH - len(t))) .. t
        replace(bp, y, y, s)
    end
    bp.Buf:Insert(buffer.Loc(len(s), y), "\n\n")
    goto_(bp, 0, y + 2)
    return false
end

function preBackspace(bp)
    if not active(bp) or bp.Cursor:HasSelection() then return true end
    local x, y = bp.Cursor.X, bp.Cursor.Y
    local s = line(bp, y)
    if x > 0 and blank(s) then -- empty slot: back to the margin
        replace(bp, y, y, "")
        goto_(bp, 0, y)
        return false
    end
    local p = line(bp, y - 1)
    if x == DIALOGUE and kind(s) == "dialogue" and kind(p) == "dialogue" then
        p = p:gsub("%s+$", "")
        replace(bp, y - 1, y, p .. " " .. trim(s))
        goto_(bp, len(p), y - 1)
        return false
    end
    return true
end

-- keys ---------------------------------------------------------------------

function tab(bp)
    if not active(bp) then return false end
    if hinted(bp) then accept(bp); return true end
    if bp.Cursor:HasSelection() then return true end
    local y = bp.Cursor.Y
    local s = line(bp, y)
    local t, n = trim(s), indent(s)
    if intitle(bp, y) then return true end

    local pk = kind(line(bp, y - 1))
    if pk == "character" or pk == "dialogue" or pk == "paren" then
        if t == "" and n ~= PAREN then
            replace(bp, y, y, sp(PAREN) .. "()")
            goto_(bp, PAREN + 1, y)
        elseif t == "()" then
            replace(bp, y, y, sp(DIALOGUE))
            goto_(bp, DIALOGUE, y)
        end
    elseif t == "" then
        local to = (n == CHARACTER) and 0 or CHARACTER
        replace(bp, y, y, sp(to))
        goto_(bp, to, y)
    elseif n == 0 and pk == "blank" and len(t) <= 35 and not isscene(t)
        and not t:find("^[#=>~!%[/]") and bp.Cursor.X == len(s) then
        t = strings.ToUpper(t) -- typed the name first: promote it
        replace(bp, y, y, sp(CHARACTER) .. t)
        goto_(bp, CHARACTER + len(t), y)
        suggest(bp)
    end
    return true
end

function softbreak(bp)
    if not active(bp) then return false end
    if bp.Cursor:HasSelection() then bp.Cursor:DeleteSelection() end
    local x, y = bp.Cursor.X, bp.Cursor.Y
    local n = math.min(indent(line(bp, y)), x)
    bp.Buf:Insert(buffer.Loc(x, y), "\n" .. sp(n))
    goto_(bp, n, y + 1)
    return true
end

local function jump(bp, step)
    if not active(bp) then return false end
    local y = bp.Cursor.Y + step
    while y >= 0 and y < bp.Buf:LinesNum() do
        if kind(line(bp, y)) == "scene" then
            goto_(bp, 0, y)
            return true
        end
        y = y + step
    end
    return true
end
function prevscene(bp) return jump(bp, -1) end
function nextscene(bp) return jump(bp, 1) end

-- layout -------------------------------------------------------------------

-- lay out one block (lines without blanks between them)
local function layout(b)
    local first = trim(b[1])
    if first:find("^[#=>~!%[/%(]") or isscene(first) then return b end
    if #b == 1 then
        if istransition(first) then
            return { sp(math.max(30, WIDTH - len(first))) .. first }
        end
        return b
    end
    if not isupper((first:gsub("%b()", ""))) and not first:find("^@") then return b end

    local out, text = { sp(CHARACTER) .. first }, ""
    local function flush()
        while text ~= "" do
            local s = sp(DIALOGUE) .. text
            if len(s) <= EDGE then
                out[#out + 1], text = s, ""
            else
                local h, t = split(s, EDGE)
                out[#out + 1], text = h, t
            end
        end
    end
    for i = 2, #b do
        local t = trim(b[i])
        if t:find("^%(.*%)$") then
            flush(); out[#out + 1] = sp(PAREN) .. t
        elseif t:find("^~") then
            flush(); out[#out + 1] = sp(DIALOGUE) .. t
        else
            text = trim(text .. " " .. t)
        end
    end
    flush()
    return out
end

function reflow(bp) -- current speech
    if not active(bp) then return false end
    local y = bp.Cursor.Y
    if blank(line(bp, y)) or intitle(bp, y) then return true end
    local a, z, b = y, y, {}
    while a > 0 and not blank(line(bp, a - 1)) do a = a - 1 end
    while z < bp.Buf:LinesNum() - 1 and not blank(line(bp, z + 1)) do z = z + 1 end
    for i = a, z do b[#b + 1] = line(bp, i) end
    local new = table.concat(layout(b), "\n")
    if new ~= table.concat(b, "\n") then
        replace(bp, a, z, new)
        local e = math.min(y, bp.Buf:LinesNum() - 1)
        goto_(bp, len(line(bp, e)), e)
    end
    return true
end

function format(bp) -- whole script, e.g. a flush-left file from another app
    if not active(bp) then return end
    local out, b, y, n = {}, {}, 0, bp.Buf:LinesNum()
    while intitle(bp, y) and y < n do
        out[#out + 1] = line(bp, y); y = y + 1
    end
    local boneyard = false
    local function flush()
        for _, s in ipairs(#b > 0 and not boneyard and layout(b) or b) do
            out[#out + 1] = s
        end
        for _, s in ipairs(b) do
            if s:find("/*", 1, true) then boneyard = true end
            if s:find("*/", 1, true) then boneyard = false end
        end
        b = {}
    end
    for i = y, n - 1 do
        local s = line(bp, i)
        if blank(s) then flush(); out[#out + 1] = "" else b[#b + 1] = s end
    end
    flush()
    local at = bp.Cursor.Y
    replace(bp, 0, n - 1, table.concat(out, "\n"))
    goto_(bp, 0, math.min(at, bp.Buf:LinesNum() - 1))
end

-- status + export ----------------------------------------------------------

local cache = {}
function page(b)
    if b:FileType() ~= "fountain" then return "" end
    local n, y = b:LinesNum(), b:GetActiveCursor().Y
    if cache.n ~= n or cache.b ~= b.AbsPath then
        local rows, at = 0, {}
        for i = 0, n - 1 do
            rows = rows + math.max(1, math.ceil(len(b:Line(i)) / WIDTH))
            at[i] = rows
        end
        cache = { n = n, b = b.AbsPath, at = at, rows = rows }
    end
    local function p(r) return math.ceil(r / PAGE) end
    return "^g help   " .. p(cache.at[y] or 1) .. "/" .. p(cache.rows)
end

function pdfdone(out)
    if out:find("%S") then micro.InfoBar():Error("pdf: " .. trim(out))
    else micro.InfoBar():Message("pdf ready") end
end

function pdf(bp)
    if not active(bp) then return false end
    if bp.Buf.Path == "" then
        micro.InfoBar():Error("save the script first")
        return true
    end
    bp:Save()
    local src = bp.Buf.AbsPath
    local dst = src:gsub("%.%w+$", "") .. ".pdf"
    micro.InfoBar():Message("pdf ...")
    shell.JobSpawn("/bin/sh", { "-c",
        -- paths are arguments, never part of the command; neutral cwd, private
        -- temp file, and dependencies frozen at a date
        'PATH="$HOME/.cargo/bin:$HOME/.local/bin:/opt/homebrew/bin:$PATH"; ' ..
        'cd / && d=$(mktemp -d) || exit 1; t=$d/pdf; trap \'rm -rf "$d"\' EXIT; ' ..
        -- the app does it better; without it, screenplain, which only knows
        -- @names at the margin
        'if command -v guion >/dev/null; then guion --pdf "$1" "$t"; else ' ..
        'sed "s/^ *@/@/" "$1" | uvx -q --exclude-newer 2026-12-27T00:00:00Z ' ..
        '--from screenplain==0.12.0 screenplain --format pdf > "$t"; fi ' ..
        '&& mv -f "$t" "$2" && ${GUION_OPEN:-open} "$2"',
        "sh", src, dst }, nil, nil, pdfdone)
    return true
end

-- open a page, swap to it from the other one, or (false) let ToggleHelp close it
local function sheet(bp, page, other)
    if not active(bp) and bp.Buf:GetName() ~= "Help " .. other then return false end
    bp:HelpCmd({ page })
    return true
end
function help(bp) return sheet(bp, "screenplay", "fountain") end
function markup(bp) return sheet(bp, "fountain", "screenplay") end

function init()
    micro.SetStatusInfoFn("screenplay.page")
    config.MakeCommand("format", function(bp) format(bp) end, config.NoComplete)
    config.MakeCommand("pdf", function(bp) pdf(bp) end, config.NoComplete)
end
