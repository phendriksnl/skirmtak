-- Wireshark Lua dissector for SkirmTAK Ingest (UDP/TCP default port 9100/9101)
-- Decodes JSON ({"key":"...","value":"..."}) or key=value payloads.
-- Never share pcaps containing real tokens!

local ingest = Proto("skirmtak_ingest", "SkirmTAK Ingest")

local f_format = ProtoField.string("skirmtak_ingest.format", "Format")
local f_key    = ProtoField.string("skirmtak_ingest.key",    "Key")
local f_value  = ProtoField.string("skirmtak_ingest.value",  "Value")
local f_token  = ProtoField.string("skirmtak_ingest.token",  "Token present")

ingest.fields = { f_format, f_key, f_value, f_token }

function ingest.dissector(buf, pinfo, tree)
    local len = buf:len()
    if len == 0 then return end
    local text = buf():string():gsub("^%s+", ""):gsub("%s+$", "")
    pinfo.cols.protocol = "SkirmIngest"

    local st = tree:add(ingest, buf(), "SkirmTAK Ingest")
    local key, val, has_tok

    if text:sub(1, 1) == "{" then
        st:add(f_format, "JSON")
        key = text:match('"key"%s*:%s*"([^"]*)"')
        val = text:match('"value"%s*:%s*"([^"]*)"') or text:match('"value"%s*:%s*([%d%.%-]+)')
        has_tok = text:find('"token"%s*:') ~= nil
    else
        key, val = text:match("^([^=]+)=(.+)$")
        st:add(f_format, key and "key=value" or "plain")
        has_tok = false
    end

    if key then st:add(f_key, key) end
    if val then st:add(f_value, val) end
    st:add(f_token, has_tok and "yes (hidden)" or "no")
    pinfo.cols.info = string.format("%s = %s", key or "?", val or text:sub(1, 60))
end

local udp_table = DissectorTable.get("udp.port")
udp_table:add(9100, ingest)
local tcp_table = DissectorTable.get("tcp.port")
tcp_table:add(9101, ingest)
