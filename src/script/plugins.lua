-- Плагины: папки res/plugins/<имя> с info.json и .lua файлами
local loaded = {}
-- своя копия: пользователь может назвать переменную "load"
local loadchunk = load

local function field(json, key)
  return json:match('"' .. key .. '"%s*:%s*"([^"]*)"')
end

function plugin(path)
  local name = tostring(path):match("plugins/([^/]+)/?$") or tostring(path)
  if loaded[name] then return loaded[name] end
  local dir = "res/plugins/" .. name .. "/"
  local info = res.read(dir .. "info.json")
  if not info then error("плагин не найден: " .. name, 2) end
  local kind = field(info, "type") or "lua"
  if kind ~= "lua" then error("плагин " .. name .. ": тип " .. kind .. " пока не поддерживается", 2) end

  local env = setmetatable({}, { __index = _G })
  local modules = {}
  -- include("util") подключает util.lua из папки плагина
  function env.include(file)
    file = file:gsub("%.lua$", "")
    if modules[file] ~= nil then return modules[file] end
    local code = res.read(dir .. file .. ".lua")
    if not code then error("плагин " .. name .. ": нет файла " .. file .. ".lua", 2) end
    local chunk, err = loadchunk(code, "=plugins/" .. name .. "/" .. file .. ".lua", "t", env)
    if not chunk then error(err, 0) end
    modules[file] = true
    local result = chunk()
    if result ~= nil then modules[file] = result end
    return modules[file]
  end

  local result = env.include(field(info, "entry") or "main")
  loaded[name] = type(result) == "table" and result or env
  return loaded[name]
end
