-- Links in docs/*.md point to other markdown files in the repo. On skirmtak.com the guide and the comparison
-- are pages of their own; everything else goes to the file on GitHub.
local repo = "https://github.com/phendriksnl/skirmtak/blob/main/"
local pages = { ["GUIDE.md"] = "/guide/", ["COMPARISON.md"] = "/compare/" }

local function normalize(path)
  -- docs/X.md is the base; resolve ../ and ./
  local parts = {}
  for p in ("docs/" .. path):gmatch("[^/]+") do
    if p == ".." then table.remove(parts) elseif p ~= "." then table.insert(parts, p) end
  end
  return table.concat(parts, "/")
end

function Link(el)
  local t = el.target
  if t:match("^%a+:") or t:match("^#") or t:match("^/") then return el end
  local path, frag = t:match("^([^#]*)(#?.*)$")
  local full = normalize(path)
  local page = pages[full:gsub("^docs/", "")]
  if page and full:match("^docs/[^/]+$") then
    el.target = page .. frag
  else
    el.target = repo .. full .. frag
  end
  return el
end

-- the "English · Nederlands" line at the top of each doc
function Para(el)
  local s = pandoc.utils.stringify(el)
  if s:match("^English · Nederlands$") then return {} end
  return el
end
