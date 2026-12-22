-- Wireshark Lua dissector for SkirmTAK / ATAK CoT over TCP (port 8088)
-- Supports XML <event ...> and TAK Protocol v1 framing (0xBF <varint> <protobuf>).
-- Install: copy to ~/.local/lib/wireshark/plugins/ (Linux/macOS) or %APPDATA%\Wireshark\plugins\ (Windows).

local cot = Proto("skirmtak_cot", "SkirmTAK CoT")

local f_framing  = ProtoField.string("skirmtak_cot.framing",  "Framing")
local f_uid      = ProtoField.string("skirmtak_cot.uid",      "UID")
local f_type     = ProtoField.string("skirmtak_cot.type",     "CoT Type")
local f_meaning  = ProtoField.string("skirmtak_cot.meaning",  "Meaning")
local f_callsign = ProtoField.string("skirmtak_cot.callsign", "Callsign")
local f_team     = ProtoField.string("skirmtak_cot.team",     "Team")
local f_lat      = ProtoField.string("skirmtak_cot.lat",      "Latitude")
local f_lon      = ProtoField.string("skirmtak_cot.lon",      "Longitude")
local f_raw      = ProtoField.string("skirmtak_cot.raw",      "Payload")

cot.fields = { f_framing, f_uid, f_type, f_meaning, f_callsign, f_team, f_lat, f_lon, f_raw }

local function meaning(t)
    if not t then return "unknown" end
    if t == "b-t-f" then return "GeoChat" end
    if t:sub(1, 5) == "b-a-o" then return "Emergency / broadcast" end
    if t == "t-x-d-d" then return "Delete item" end
    if t:find("%-U%-C%-I") then return "Infantry" end
    if t:find("%-U%-C%-R") then return "Recon" end
    if t:find("%-U%-C%-A") then return "Armor" end
    if t:find("%-U%-S%-M") then return "Medic" end
    if t:find("%-U%-C%-H") then return "HQ" end
    if t:find("%-A%-M%-F%-Q") then return "Drone / UAV" end
    if t:sub(1, 3) == "a-f" then return "Friendly" end
    if t:sub(1, 3) == "a-h" then return "Hostile" end
    if t:sub(1, 3) == "a-n" then return "Neutral" end
    if t:sub(1, 3) == "a-u" then return "Unknown" end
    return t
end

function cot.dissector(buf, pinfo, tree)
    local len = buf:len()
    if len == 0 then return end
    pinfo.cols.protocol = "CoT"

    local st = tree:add(cot, buf(), "SkirmTAK / ATAK CoT")
    local first = buf(0, 1):uint()
    if first == 0xBF then
        st:add(f_framing, "TAK Protocol v1 (protobuf)")
        pinfo.cols.info = "TAK Protocol v1 protobuf (" .. len .. " B)"
        return
    end

    local text = buf():string()
    st:add(f_framing, "XML")
    local uid = text:match('uid="([^"]+)"')
    local ctype = text:match('type="([^"]+)"')
    local cs = text:match('callsign="([^"]+)"')
    local team = text:match('<__group[^>]*name="([^"]+)"')
    local lat = text:match('lat="([^"]+)"')
    local lon = text:match('lon="([^"]+)"')

    if uid then st:add(f_uid, uid) end
    if ctype then
        st:add(f_type, ctype)
        st:add(f_meaning, meaning(ctype))
    end
    if cs then st:add(f_callsign, cs) end
    if team then st:add(f_team, team) end
    if lat then st:add(f_lat, lat) end
    if lon then st:add(f_lon, lon) end
    st:add(f_raw, text:sub(1, 512))

    pinfo.cols.info = string.format("%s %s %s", meaning(ctype), cs or uid or "", team and ("[" .. team .. "]") or "")
end

local tcp_table = DissectorTable.get("tcp.port")
tcp_table:add(8088, cot)
