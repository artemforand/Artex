taps, releases, moves, begans, endeds, moveds, cancelleds, touch_listeners, touch_starts, touch_focus, waiting, processes = {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}
_global_paths = {}
orientation = { set = _orient }
screen = { w = 720, h = 1280 }
math.round = math.round or function(x) if x >= 0 then return math.floor(x + 0.5) else return math.ceil(x - 0.5) end end
math.clamp = math.clamp or function(v, lo, hi) if v < lo then return lo elseif v > hi then return hi else return v end end
math.lerp = math.lerp or function(a, b, t) return a + (b - a) * t end
_fps, _dt, _time = 0, 0, 0

local rawload = load
function load(chunk, ...)
  if type(chunk) == "string" then chunk = _pp(chunk) end
  return rawload(chunk, ...)
end
local _load = load

function print(...)
  local t = table.pack(...)
  for i = 1, t.n do t[i] = tostring(t[i]) end
  _log(table.concat(t, " ", 1, t.n))
end

local smt = getmetatable("")
smt.__add = function(a, b)
  local x, y = tonumber(a), tonumber(b)
  if x and y then return x + y end
  return tostring(a) .. tostring(b)
end
smt.__mul = function(a, b)
  local x, y = tonumber(a), tonumber(b)
  if x and y then return x * y end
  if type(a) == "string" and math.type(b) == "integer" then return a:rep(b) end
  if type(b) == "string" and math.type(a) == "integer" then return b:rep(a) end
  error("нельзя умножить " .. type(a) .. " на " .. type(b), 2)
end

local function resume(co, list)
  local ok, t = coroutine.resume(co)
  if not ok then error(t, 0) end
  if coroutine.status(co) ~= "dead" then list[#list + 1] = { co = co, t = t or 0 } end
end
function _spawn(f) resume(coroutine.create(f), waiting) end
function wait(s) coroutine.yield(s or 0) end

-- load_resources("load"): читает картинки проекта по одной за кадр, в переменной — проценты 0..100
function load_resources(var)
  local list = _images()
  _G[var] = 0
  wait(0)
  for i, path in ipairs(list) do
    _preload(path)
    wait(0)
    _G[var] = math.floor(i * 100 / #list)
  end
  _G[var] = 100
  wait(0)
end

-- ===== Перехват значений и сигналы (как в Godot) =====
-- watch("score", function(new, old) ... end)       — сеттер глобальной переменной
-- el:watch("x", fn)  /  el:connect("x_changed", fn) — изменение свойства элемента (из Lua и от движка)
-- el:connect("pressed" | "moved" | "released" | имя, fn), el:emit(имя, ...), events:connect/emit — свои сигналы
-- el:bind("value", "hp")                            — связать свойство элемента с глобальной переменной
local watched, sigs, pwatch, jpoll = {}, {}, {}, {}
_node_vars = {}
local installed = false

local function fireall(list, ...)
  local n = #list
  if n == 0 then return end
  local args = table.pack(...)
  for i = 1, n do
    local fn = list[i]
    if fn then _spawn(function() fn(table.unpack(args, 1, args.n)) end) end
  end
end

local function install()
  if installed then return end
  installed = true
  local mt = getmetatable(_G) or {}
  local old_index, old_newindex = mt.__index, mt.__newindex
  mt.__index = function(t, k)
    local w = watched[k]
    if w then return w.v end
    local nv = _node_vars[k]
    if nv ~= nil then return nv end
    if type(old_index) == "function" then return old_index(t, k) end
    if old_index then return old_index[k] end
  end
  mt.__newindex = function(t, k, v)
    local w = watched[k]
    if not w then
      if _node_vars[k] ~= nil or (type(k) == "string" and k:sub(1, 2) == "n_") then
        _node_vars[k] = v
        return
      end
      if old_newindex then
        if type(old_newindex) == "function" then return old_newindex(t, k, v) end
        old_newindex[k] = v
        return
      end
      rawset(t, k, v)
      return
    end
    local old = w.v
    w.v = v
    if _node_vars[k] ~= nil or (type(k) == "string" and k:sub(1, 2) == "n_") then
      _node_vars[k] = v
    end
    if v ~= old and not w.busy then
      w.busy = true
      local ok, err = pcall(fireall, w.list, v, old)
      w.busy = false
      if not ok then error(err, 0) end
    end
  end
  setmetatable(_G, mt)
end
install()

function _node_set(k, v)
  _node_vars[k] = v
  local w = watched[k]
  if w then
    local old = w.v
    w.v = v
    if v ~= old and not w.busy then
      w.busy = true
      local ok, err = pcall(fireall, w.list, v, old)
      w.busy = false
      if not ok then error(err, 0) end
    end
  end
end

function watch(name, fn)
  if type(name) ~= "string" then error("watch: имя переменной — строка", 2) end
  if type(fn) ~= "function" then error("watch: вторым аргументом нужна функция(новое, старое)", 2) end
  install()
  local w = watched[name]
  if not w then
    local cur = rawget(_G, name)
    if cur == nil then cur = _node_vars[name] end
    w = { v = cur, list = {} }
    watched[name] = w
    rawset(_G, name, nil)
  end
  w.list[#w.list + 1] = fn
  return fn
end

function unwatch(name, fn)
  local w = watched[name]
  if not w then return end
  if fn == nil then
    w.list = {}
  else
    for i = #w.list, 1, -1 do
      if w.list[i] == fn then table.remove(w.list, i) end
    end
  end
  if #w.list == 0 then
    rawset(_G, name, w.v)
    watched[name] = nil
  end
end

function _mark_global(p)
  _global_paths[p] = true
end

local function prune_non_global(tbl)
  for k in pairs(tbl) do
    if not _global_paths[k] then tbl[k] = nil end
  end
end

function _reset_watch()
  for name, w in pairs(watched) do
    if _node_vars[name] == nil and not (type(name) == "string" and name:sub(1, 2) == "n_") then
      rawset(_G, name, w.v)
    end
  end
  watched = {}
  prune_non_global(sigs)
  prune_non_global(pwatch)
  prune_non_global(jpoll)
  prune_non_global(taps)
  prune_non_global(releases)
  prune_non_global(moves)
  prune_non_global(begans)
  prune_non_global(endeds)
  prune_non_global(moveds)
  prune_non_global(cancelleds)
  prune_non_global(touch_listeners)
  prune_non_global(processes)
  touch_starts, touch_focus = {}, {}
  onBegan, onEnded, onMoved, onCancelled = nil, nil, nil, nil
  _node_vars = {}
  if _tr_reset then _tr_reset() end
end

local function sig_connect(path, h, sig, fn)
  if type(sig) ~= "string" then error("connect: имя сигнала — строка", 3) end
  if type(fn) ~= "function" then error("connect: вторым аргументом нужна функция", 3) end
  local prop = sig:match("^(.+)_changed$")
  if prop and h then
    local t = pwatch[path]
    if not t then t = { h = h, props = {} }; pwatch[path] = t end
    local p = t.props[prop]
    if not p then
      local cur = _get_h(h, prop, path)
      if cur == nil then error("connect: у элемента нет свойства «" .. prop .. "»", 3) end
      p = { last = cur, list = {} }
      t.props[prop] = p
    end
    p.list[#p.list + 1] = fn
    return fn
  end
  local s = sigs[path]
  if not s then s = { h = h, l = {} }; sigs[path] = s end
  local list = s.l[sig]
  if not list then list = {}; s.l[sig] = list end
  list[#list + 1] = fn
  if h and (sig == "moved" or sig == "released") and not jpoll[path] then
    jpoll[path] = { h = h, dx = _get_h(h, "dx", path), dy = _get_h(h, "dy", path), act = _get_h(h, "active", path) }
  end
  return fn
end

local function sig_disconnect(path, sig, fn)
  local prop = type(sig) == "string" and sig:match("^(.+)_changed$")
  local list
  if prop and pwatch[path] and pwatch[path].props[prop] then
    list = pwatch[path].props[prop].list
  elseif sigs[path] then
    list = sigs[path].l[sig]
  end
  if not list then return end
  if fn == nil then
    for i = #list, 1, -1 do list[i] = nil end
  else
    for i = #list, 1, -1 do
      if list[i] == fn then table.remove(list, i) end
    end
  end
end

local function sig_emit(path, sig, ...)
  local s = sigs[path]
  local list = s and s.l[sig]
  if list then fireall(list, ...) end
end

events = {
  connect = function(_, sig, fn) return sig_connect("_events", nil, sig, fn) end,
  on = function(_, sig, fn) return sig_connect("_events", nil, sig, fn) end,
  disconnect = function(_, sig, fn) sig_disconnect("_events", sig, fn) end,
  emit = function(_, sig, ...) sig_emit("_events", sig, ...) end,
}

local readonly = { dx = true, dy = true, power = true, angle = true, active = true, on_floor = true, on_wall = true, on_ceiling = true, id = true, name = true, type = true }

local function sig_bind(el, prop, var, mode)
  if type(prop) ~= "string" or type(var) ~= "string" then error("bind: нужны имена свойства и переменной", 3) end
  mode = mode or (readonly[prop] and "out" or "both")
  if mode == "in" or mode == "both" then
    if readonly[prop] then error("bind: свойство «" .. prop .. "» только для чтения", 3) end
    if _G[var] ~= nil then el[prop] = _G[var] elseif mode == "both" then _G[var] = el[prop] end
    watch(var, function(v) el[prop] = v end)
  end
  if mode == "out" or mode == "both" then
    _G[var] = el[prop]
    el:watch(prop, function(v) _G[var] = v end)
  end
end

local function poll_watchers()
  if next(pwatch) == nil and next(jpoll) == nil then return end
  local q
  for path, t in pairs(pwatch) do
    for prop, p in pairs(t.props) do
      local cur = _get_h(t.h, prop, path)
      if cur ~= p.last then
        q = q or {}
        q[#q + 1] = { p.list, cur, p.last }
        p.last = cur
      end
    end
  end
  for path, j in pairs(jpoll) do
    local dx, dy, act = _get_h(j.h, "dx", path), _get_h(j.h, "dy", path), _get_h(j.h, "active", path)
    local s = sigs[path]
    if s then
      if (dx ~= j.dx or dy ~= j.dy) and s.l.moved then
        q = q or {}
        q[#q + 1] = { s.l.moved, dx, dy }
      end
      if j.act and not act and s.l.released then
        q = q or {}
        q[#q + 1] = { s.l.released }
      end
    end
    j.dx, j.dy, j.act = dx, dy, act
  end
  if q then
    for i = 1, #q do fireall(q[i][1], q[i][2], q[i][3]) end
  end
end

function _update(dt)
  if _tr_update then _tr_update(dt) end
  if #waiting > 0 then
    local list = waiting
    waiting = {}
    for i = 1, #list do
      local w = list[i]
      w.t = w.t - dt
      if w.t <= 0 then resume(w.co, waiting) else waiting[#waiting + 1] = w end
    end
  end
  if _process then _process(dt) end
  if _progess then _progess(dt) end
  for _, fn in pairs(processes) do
    fn(dt)
  end
  poll_watchers()
end

local function wrap(path, kind, h)
  return setmetatable({}, {
    __index = function(_, k)
      if k == "_h" then return h end
      if k == "path" then return path end
      if k == "kind" then return kind end
      if k == "connect" or k == "on" then return function(_, sig, fn) return sig_connect(path, h, sig, fn) end end
      if k == "disconnect" then return function(_, sig, fn) sig_disconnect(path, sig, fn) end end
      if k == "emit" then return function(_, sig, ...) sig_emit(path, sig, ...) end end
      if k == "addListener" or k == "AddListener" or k == "addEventListener" or k == "AddEventListener" then
        return function(me, ev, fn)
          if type(ev) ~= "string" then error("addListener: имя события — строка", 2) end
          if type(fn) ~= "function" and type(fn) ~= "table" then
            error("addListener: вторым аргументом нужна функция или таблица", 2)
          end
          if ev == "touch" or ev == "tap" then
            local list = touch_listeners[path]
            if not list then list = {}; touch_listeners[path] = list end
            list[#list + 1] = { ev = ev, fn = fn, target = me }
            return fn
          end
          return sig_connect(path, kind == "elem" and h or nil, ev, fn)
        end
      end
      if k == "removeListener" or k == "RemoveListener" or k == "removeEventListener" or k == "RemoveEventListener" then
        return function(_, ev, fn)
          if ev == "touch" or ev == "tap" then
            local list = touch_listeners[path]
            if not list then return end
            for i = #list, 1, -1 do
              if list[i].ev == ev and (fn == nil or list[i].fn == fn) then
                table.remove(list, i)
              end
            end
            return
          end
          sig_disconnect(path, ev, fn)
        end
      end
      if k == "setFocus" then
        return function(me, id)
          if id == false then
            for tid, f in pairs(touch_focus) do
              if f.path == path then touch_focus[tid] = nil end
            end
            return
          end
          touch_focus[id or 0] = me
        end
      end
      if k == "releaseFocus" then
        return function(_, id)
          if id ~= nil then
            touch_focus[id] = nil
          else
            for tid, f in pairs(touch_focus) do
              if f.path == path then touch_focus[tid] = nil end
            end
          end
        end
      end
      if kind == "node" then
        if k == "go" then return function(_, fx) go(path, fx) end end
        if k == "get" then return function(_, name) return ready(path .. "/" .. name) end end
        if k == "create" then return function(_, ek, x, y, w, h, ex) return create(ek, x, y, w, h, ex) end end
      else
        if k == "node" then return ready((path:gsub("/[^/]*$", ""))) end
        if k == "move_and_slide" then return function(_, dx, dy) return _move_slide(h, dx, dy) end end
        if k == "is_on_floor" then return function() return _get_h(h, "on_floor", path) end end
        if k == "is_on_wall" then return function() return _get_h(h, "on_wall", path) end end
        if k == "is_on_ceiling" then return function() return _get_h(h, "on_ceiling", path) end end
        if k == "clone" then return function(me, x, y) return clone(me, x, y) end end
        if k == "watch" then return function(_, prop, fn) return sig_connect(path, h, tostring(prop) .. "_changed", fn) end end
        if k == "unwatch" then return function(_, prop, fn) sig_disconnect(path, tostring(prop) .. "_changed", fn) end end
        if k == "bind" then return function(me, prop, var, mode) sig_bind(me, prop, var, mode) end end
        if k == "set_texture" then return function(me, tex) me.texture = tex return me end end
        if k == "show" then return function(me) me.visible = true return me end end
        if k == "hide" then return function(me) me.visible = false return me end end
        if k == "play" then return function(me) _sound_el(h, "play") return me end end
        if k == "stop" then return function(me) _sound_el(h, "stop") return me end end
        if k == "transition" then return function(me, params) return transition.to(me, params) end end
        if k == "move_toward" then
          return function(me, tgt, step)
            local tx, ty = type(tgt) == "table" and tgt.x or tgt, type(tgt) == "table" and tgt.y or step
            local s = type(tgt) == "table" and (step or 4) or 4
            local dx, dy = tx - me.x, ty - me.y
            local d = math.sqrt(dx * dx + dy * dy)
            if d <= s or d < 0.0001 then me.x, me.y = tx, ty return true end
            me.x, me.y = me.x + dx / d * s, me.y + dy / d * s
            return false
          end
        end
        if k == "look_at" then
          return function(me, tx, ty)
            local px = type(tx) == "table" and (tx.x + tx.w * 0.5) or tx
            local py = type(tx) == "table" and (tx.y + tx.h * 0.5) or ty
            me.rotation = math.deg(math.atan(py - (me.y + me.h * 0.5), px - (me.x + me.w * 0.5)))
          end
        end
        if k == "collides" then return function(_, other) return other and _collides(h, other._h) or false end end
        if k == "collides_group" then
          return function(_, grp)
            local ch, cp = _collides_grp(h, grp)
            if ch then return wrap(cp, "elem", ch) end
            return nil
          end
        end
        if k == "destroy" then
          return function()
            processes[path] = nil
            taps[path] = nil
            releases[path] = nil
            moves[path] = nil
            begans[path] = nil
            endeds[path] = nil
            moveds[path] = nil
            cancelleds[path] = nil
            touch_listeners[path] = nil
            if transition and transition.cancel then transition.cancel(path) end
            _destroy(h)
          end
        end
      end
      return _get_h(h, k, path)
    end,
    __newindex = function(_, k, v)
      if k == "onTap" then taps[path] = v
      elseif k == "onRelease" then releases[path] = v
      elseif k == "onTouchMove" then moves[path] = v
      elseif k == "onBegan" then begans[path] = v
      elseif k == "onEnded" then endeds[path] = v
      elseif k == "onMoved" then moveds[path] = v
      elseif k == "onCancelled" then cancelleds[path] = v
      elseif k == "_process" or k == "_progess" then processes[path] = v
      else
        local t = pwatch[path]
        local p = t and t.props[k]
        if p then
          _set_h(h, k, v)
          local new = _get_h(h, k, path)
          if new ~= p.last then
            local old = p.last
            p.last = new
            fireall(p.list, new, old)
          end
        else
          _set_h(h, k, v)
        end
      end
    end })
end

function ready(p)
  local full, kind, h = _norm(p)
  if not full then error("нет объекта: " .. tostring(p), 2) end
  return wrap(full, kind, h)
end
node, get_node = ready, ready
function exists(p) return _norm(p) ~= nil end

function spawn(tpl, x, y)
  local th = type(tpl) == "table" and tpl._h or nil
  if not th then
    local _, _, h = _norm(tostring(tpl))
    th = h
  end
  if not th then error("spawn: не найден шаблон", 2) end
  local ch, cp = _spawn_el(th, x, y)
  if not ch then return nil end
  return wrap(cp, "elem", ch)
end

function clone(el, x, y)
  if type(el) == "string" then el = ready(el) end
  if type(el) ~= "table" or not el._h then error("clone: ожидался элемент", 2) end
  return spawn(el, x or el.x, y or el.y)
end

function create(kind, x, y, w, h, extra)
  local ch, cp = _create_el(kind or "rect", x, y, w, h, extra)
  if not ch then return nil end
  return wrap(cp, "elem", ch)
end
create_elem = create

function destroy(el)
  if type(el) == "table" and el._h then
    processes[el.path] = nil
    taps[el.path] = nil
    releases[el.path] = nil
    moves[el.path] = nil
    begans[el.path] = nil
    endeds[el.path] = nil
    moveds[el.path] = nil
    cancelleds[el.path] = nil
    touch_listeners[el.path] = nil
    if transition and transition.cancel then transition.cancel(el.path) end
    _destroy(el._h)
  end
end

function group(name)
  local raw = _group(name)
  local out = {}
  for i = 1, #raw, 2 do
    out[#out + 1] = wrap(raw[i + 1], "elem", raw[i])
  end
  return out
end

function distance(a, b)
  local dx = (a.x + a.w * 0.5) - (b.x + b.w * 0.5)
  local dy = (a.y + a.h * 0.5) - (b.y + b.h * 0.5)
  return math.sqrt(dx * dx + dy * dy)
end

function angle(a, b)
  return math.atan((b.y + b.h * 0.5) - (a.y + a.h * 0.5), (b.x + b.w * 0.5) - (a.x + a.w * 0.5))
end

camera = setmetatable({ shake = function(p, t) _cam_shake(p or 8, t or 0.2) end }, {
  __index = function(_, k)
    local v, path = _cam_get(k)
    if k == "target" and v then return wrap(path, "elem", v) end
    return v
  end,
  __newindex = function(_, k, v)
    if k == "target" and type(v) == "table" then v = v._h end
    _cam_set(k, v)
  end
})

-- preload("res/images/hero2.png") или preload({ "a.png", "b.png" }): прочитать картинки заранее (смена текстуры без подвисаний)
function preload(p)
  if type(p) == "table" then
    for _, v in ipairs(p) do _preload(v) end
  else
    _preload(p)
  end
end

function play_sound(p) _sound(p) end
function play_music(p, vol) _music("play", p, vol or 1.0) end
function stop_music() _music("stop", "", 0) end
function music_volume(vol) _music("volume", "", vol or 1.0) end

function particles(x, y, col, count) _particles(x, y, col or "#ffcc33", count or 12) end
function particles_ex(opts)
  if type(opts) ~= "table" then return end
  _particles_ex(opts)
end
function particles_preset(x, y, style, col)
  col = col or "#ffcc33"
  if style == "fountain" then
    _particles_ex({ x = x, y = y, color = col, count = 20, speed_min = 160, speed_max = 300, angle = -math.pi / 2, spread = 0.7, gravity = 460, drag = 0.6, size = 6, end_size = 1, life = 0.9 })
  elseif style == "smoke" then
    _particles_ex({ x = x, y = y, color = col, count = 14, speed_min = 30, speed_max = 90, angle = -math.pi / 2, spread = 1.2, gravity = -70, drag = 1.5, size = 8, end_size = 18, life = 1.1 })
  elseif style == "snow" then
    _particles_ex({ x = x, y = y, color = col, count = 18, speed_min = 25, speed_max = 75, angle = math.pi / 2, spread = 0.9, gravity = 30, drag = 0.5, size = 4, end_size = 3, life = 1.6 })
  elseif style == "square" then
    _particles_ex({ x = x, y = y, color = col, count = 16, speed_min = 90, speed_max = 240, gravity = 260, drag = 2.0, size = 7, end_size = 0, life = 0.65, shape = "square" })
  else
    _particles_ex({ x = x, y = y, color = col, count = 18, speed_min = 80, speed_max = 260, drag = 3.5, size = 7, end_size = 0, life = 0.55 })
  end
end

function clamp(v, mn, mx) if v < mn then return mn elseif v > mx then return mx else return v end end
function lerp(a, b, t) return a + (b - a) * t end
function sign(x) return x > 0 and 1 or (x < 0 and -1 or 0) end
function approach(cur, target, step)
  if cur < target then return math.min(cur + step, target) end
  if cur > target then return math.max(cur - step, target) end
  return target
end
function rand(a, b)
  if a == nil then return math.random() end
  if b == nil then return math.random() * a end
  return a + math.random() * (b - a)
end
function irand(a, b) return math.random(a, b) end
function chance(p) return math.random() < (p > 1 and p / 100 or p) end
function choose(...)
  local t = table.pack(...)
  if t.n == 0 then return nil end
  return t[math.random(1, t.n)]
end

-- ===== Плавные переходы (easing + transition) =====
local pow, sin, cos, pi, sqrt, abs = math.pow, math.sin, math.cos, math.pi, math.sqrt, math.abs
easing = {
  linear = function(t) return t end,
  inQuad = function(t) return t * t end,
  outQuad = function(t) return t * (2 - t) end,
  inOutQuad = function(t) return t < 0.5 and 2 * t * t or -1 + (4 - 2 * t) * t end,
  inCubic = function(t) return t * t * t end,
  outCubic = function(t) t = t - 1; return t * t * t + 1 end,
  inOutCubic = function(t) return t < 0.5 and 4 * t * t * t or (t - 1) * (2 * t - 2) * (2 * t - 2) + 1 end,
  inQuart = function(t) return t * t * t * t end,
  outQuart = function(t) t = t - 1; return 1 - t * t * t * t end,
  inOutQuart = function(t) if t < 0.5 then return 8 * t * t * t * t end; t = t - 1; return 1 - 8 * t * t * t * t end,
  inSine = function(t) return 1 - cos(t * pi * 0.5) end,
  outSine = function(t) return sin(t * pi * 0.5) end,
  inOutSine = function(t) return 0.5 * (1 - cos(pi * t)) end,
  inExpo = function(t) return t <= 0 and 0 or pow(2, 10 * (t - 1)) end,
  outExpo = function(t) return t >= 1 and 1 or 1 - pow(2, -10 * t) end,
  inOutExpo = function(t)
    if t <= 0 then return 0 elseif t >= 1 then return 1 end
    if t < 0.5 then return 0.5 * pow(2, 20 * t - 10) end
    return 1 - 0.5 * pow(2, -20 * t + 10)
  end,
  inBack = function(t) local s = 1.70158; return t * t * ((s + 1) * t - s) end,
  outBack = function(t) local s = 1.70158; t = t - 1; return t * t * ((s + 1) * t + s) + 1 end,
  inOutBack = function(t)
    local s = 1.70158 * 1.525
    t = t * 2
    if t < 1 then return 0.5 * (t * t * ((s + 1) * t - s)) end
    t = t - 2
    return 0.5 * (t * t * ((s + 1) * t + s) + 2)
  end,
  inElastic = function(t)
    if t <= 0 then return 0 elseif t >= 1 then return 1 end
    return -pow(2, 10 * t - 10) * sin((t * 10 - 10.75) * (2 * pi / 3))
  end,
  outElastic = function(t)
    if t <= 0 then return 0 elseif t >= 1 then return 1 end
    return pow(2, -10 * t) * sin((t * 10 - 0.75) * (2 * pi / 3)) + 1
  end,
  outBounce = function(t)
    local n1, d1 = 7.5625, 2.75
    if t < 1 / d1 then return n1 * t * t
    elseif t < 2 / d1 then t = t - 1.5 / d1; return n1 * t * t + 0.75
    elseif t < 2.5 / d1 then t = t - 2.25 / d1; return n1 * t * t + 0.9375
    else t = t - 2.625 / d1; return n1 * t * t + 0.984375 end
  end,
}
easing.inBounce = function(t) return 1 - easing.outBounce(1 - t) end
easing.inOutBounce = function(t)
  return t < 0.5 and (1 - easing.outBounce(1 - 2 * t)) * 0.5 or (1 + easing.outBounce(2 * t - 1)) * 0.5
end

local active_tr = {}
local tr_meta_keys = {
  time = true, sec = true, duration = true, delay = true,
  transition = true, easing = true,
  onStart = true, onComplete = true, onUpdate = true,
  iterations = true, repeats = true, reflect = true, yoyo = true,
  tag = true, delta = true,
}

local function parse_hex_color(s)
  if type(s) ~= "string" then return nil end
  local h = s:match("^#([0-9a-fA-F]+)$")
  if not h then return nil end
  if #h == 3 or #h == 4 then
    local r = tonumber(h:sub(1,1)..h:sub(1,1), 16)
    local g = tonumber(h:sub(2,2)..h:sub(2,2), 16)
    local b = tonumber(h:sub(3,3)..h:sub(3,3), 16)
    local a = #h == 4 and tonumber(h:sub(4,4)..h:sub(4,4), 16) or 255
    return { r, g, b, a }
  elseif #h == 6 or #h == 8 then
    local r = tonumber(h:sub(1,2), 16)
    local g = tonumber(h:sub(3,4), 16)
    local b = tonumber(h:sub(5,6), 16)
    local a = #h == 8 and tonumber(h:sub(7,8), 16) or 255
    return { r, g, b, a }
  end
  return nil
end

local function fmt_hex_color(c, has_a)
  local r = math.floor(clamp(c[1] + 0.5, 0, 255))
  local g = math.floor(clamp(c[2] + 0.5, 0, 255))
  local b = math.floor(clamp(c[3] + 0.5, 0, 255))
  local a = math.floor(clamp(c[4] + 0.5, 0, 255))
  if has_a or a < 255 then return string.format("#%02x%02x%02x%02x", r, g, b, a) end
  return string.format("#%02x%02x%02x", r, g, b)
end

local function resolve_easing(e)
  if type(e) == "function" then return e end
  if type(e) == "string" and easing[e] then return easing[e] end
  return easing.linear
end

local function apply_tr_props(tr, k)
  local tgt = tr.target
  for _, p in ipairs(tr.props) do
    if p.color then
      local s, e = p.start, p.finish
      tgt[p.key] = fmt_hex_color({
        s[1] + (e[1] - s[1]) * k,
        s[2] + (e[2] - s[2]) * k,
        s[3] + (e[3] - s[3]) * k,
        s[4] + (e[4] - s[4]) * k,
      }, p.has_a)
    else
      tgt[p.key] = p.start + (p.finish - p.start) * k
    end
  end
end

function _tr_reset()
  for i = #active_tr, 1, -1 do
    local p = active_tr[i].path
    if not (p and _global_paths[p]) then
      table.remove(active_tr, i)
    end
  end
end

function _tr_update(dt)
  if #active_tr == 0 then return end
  dt = dt or 0.016
  local i = 1
  while i <= #active_tr do
    local tr = active_tr[i]
    if tr.cancelled then
      table.remove(active_tr, i)
    elseif tr.paused then
      i = i + 1
    else
      local step = dt
      if tr.delay > 0 then
        tr.delay = tr.delay - step
        if tr.delay > 0 then
          i = i + 1
          goto next_tr
        end
        step = -tr.delay
        tr.delay = 0
      end
      if not tr.started then
        tr.started = true
        for _, p in ipairs(tr.props) do
          if p.start == nil then
            if p.color then
              p.start = parse_hex_color(tr.target[p.key]) or { 255, 255, 255, 255 }
            else
              local cur = tonumber(tr.target[p.key]) or 0
              p.start = cur
              if tr.delta then p.finish = cur + p.finish end
            end
          end
        end
        if tr.onStart then _spawn(function() tr.onStart(tr.target) end) end
      end
      tr.elapsed = tr.elapsed + step
      local raw = math.min(tr.elapsed / tr.time, 1)
      local u = tr.dir == -1 and (1 - raw) or raw
      local k = tr.ease(u)
      apply_tr_props(tr, k)
      if tr.onUpdate then tr.onUpdate(tr.target, k) end
      if raw >= 1 then
        if tr.iterations <= 0 or tr.iter < tr.iterations then
          tr.iter = tr.iter + 1
          tr.elapsed = 0
          if tr.reflect then tr.dir = -tr.dir end
          i = i + 1
        else
          tr.done = true
          table.remove(active_tr, i)
          if tr.onComplete then _spawn(function() tr.onComplete(tr.target) end) end
        end
      else
        i = i + 1
      end
    end
    ::next_tr::
  end
end

local function make_tr(target, params, is_from)
  if type(target) == "string" then target = ready(target) end
  if type(target) ~= "table" then error("transition: ожидался объект или путь", 3) end
  params = params or {}
  local sec = math.max(tonumber(params.time or params.sec or params.duration) or 0.3, 0.001)
  local delay = math.max(tonumber(params.delay) or 0, 0)
  local ease = resolve_easing(params.transition or params.easing)
  local iters = tonumber(params.iterations or params.repeats)
  if iters == nil then iters = 1 end
  local reflect = not not (params.reflect or params.yoyo)
  local delta = not not params.delta
  local props = {}
  for k, v in pairs(params) do
    if not tr_meta_keys[k] then
      local hc = parse_hex_color(v)
      if hc then
        local cur = parse_hex_color(target[k]) or { 255, 255, 255, 255 }
        local has_a = type(v) == "string" and (#v == 5 or #v == 9)
        if is_from then
          target[k] = v
          props[#props + 1] = { key = k, color = true, has_a = has_a, start = hc, finish = cur }
        else
          props[#props + 1] = { key = k, color = true, has_a = has_a, start = delay == 0 and cur or nil, finish = hc }
        end
      elseif type(v) == "number" then
        local cur = tonumber(target[k]) or 0
        if is_from then
          local sv = delta and (cur + v) or v
          target[k] = sv
          props[#props + 1] = { key = k, start = sv, finish = cur }
        else
          local fv = (delay == 0 and delta) and (cur + v) or v
          props[#props + 1] = { key = k, start = delay == 0 and cur or nil, finish = fv }
        end
      end
    end
  end
  local tr = {
    _is_tr = true,
    target = target,
    path = target.path,
    props = props,
    time = sec,
    delay = delay,
    elapsed = 0,
    ease = ease,
    iterations = iters,
    iter = 1,
    dir = 1,
    reflect = reflect,
    delta = delta,
    tag = params.tag,
    onStart = params.onStart,
    onComplete = params.onComplete,
    onUpdate = params.onUpdate,
    paused = false,
    cancelled = false,
    started = false,
    done = false,
  }
  function tr:cancel() self.cancelled = true end
  function tr:pause() self.paused = true end
  function tr:resume() self.paused = false end
  active_tr[#active_tr + 1] = tr
  return tr
end

local function match_tr(tr, what)
  if what == nil then return true end
  if type(what) == "table" then
    if what._is_tr then return tr == what end
    return tr.target == what or (what.path and tr.path == what.path)
  elseif type(what) == "string" then
    return tr.tag == what or tr.path == what
  end
  return false
end

transition = {
  to = function(target, params) return make_tr(target, params, false) end,
  from = function(target, params) return make_tr(target, params, true) end,
  moveTo = function(target, params) return make_tr(target, params, false) end,
  scaleTo = function(target, params) return make_tr(target, params, false) end,
  fadeIn = function(target, params)
    local p = {}
    if params then for k, v in pairs(params) do p[k] = v end end
    p.alpha = 1
    return make_tr(target, p, false)
  end,
  fadeOut = function(target, params)
    local p = {}
    if params then for k, v in pairs(params) do p[k] = v end end
    p.alpha = 0
    return make_tr(target, p, false)
  end,
  cancel = function(what)
    for i = #active_tr, 1, -1 do
      if match_tr(active_tr[i], what) then
        active_tr[i].cancelled = true
        table.remove(active_tr, i)
      end
    end
  end,
  pause = function(what)
    for i = 1, #active_tr do
      if match_tr(active_tr[i], what) then active_tr[i].paused = true end
    end
  end,
  resume = function(what)
    for i = 1, #active_tr do
      if match_tr(active_tr[i], what) then active_tr[i].paused = false end
    end
  end,
}

function tween(el, prop, target, sec, ease, onComplete)
  local p = { time = sec or 0.3, easing = ease, onComplete = onComplete }
  p[prop] = target
  return transition.to(el, p)
end

function after(sec, fn) _spawn(function() wait(sec) fn() end) end
function every(sec, fn) _spawn(function() while true do wait(sec) fn() end end) end

function _run(code, name, full)
  local _self = ready(full)
  local env = setmetatable({
    self = _self,
    AddListener = function(ev, fn) return _self:addListener(ev, fn) end,
    addListener = function(ev, fn) return _self:addListener(ev, fn) end,
    RemoveListener = function(ev, fn) return _self:removeListener(ev, fn) end,
    removeListener = function(ev, fn) return _self:removeListener(ev, fn) end,
  }, {
    __index = _G,
    __newindex = function(_, k, v)
      if k == "onTap" then taps[full] = v
      elseif k == "onRelease" then releases[full] = v
      elseif k == "onTouchMove" then moves[full] = v
      elseif k == "onBegan" then begans[full] = v
      elseif k == "onEnded" then endeds[full] = v
      elseif k == "onMoved" then moveds[full] = v
      elseif k == "onCancelled" then cancelleds[full] = v
      elseif k == "_process" or k == "_progess" then processes[full] = v
      else _G[k] = v end
    end })
  _spawn(assert(_load(code, name, "t", env)))
end
function _node(code, name)
  _spawn(function()
    local fn = assert(_load(code, name, "t"))
    fn()
    if type(_ready) == "function" then _ready() end
  end)
end

function _run_inst(code, name, prefix, ovr, src_name)
  local anchor = ready(prefix)
  local key = anchor.path -- канонический путь: по нему движок ищет обработчики
  local env = {}
  if ovr then
    for k, v in pairs(ovr) do env[k] = v end
  end
  env.self = anchor
  env.AddListener = function(ev, fn) return anchor:addListener(ev, fn) end
  env.addListener = env.AddListener
  env.RemoveListener = function(ev, fn) return anchor:removeListener(ev, fn) end
  env.removeListener = env.RemoveListener
  env.ready = function(p)
    if type(p) == "string" then
      if exists(prefix .. "_" .. p) then
        return ready(prefix .. "_" .. p)
      end
      local scene, elem = p:match("^res/nodes/([^/]+)/([^/]+)$")
      if not scene then scene, elem = p:match("^res:/([^/]+)/([^/]+)$") end
      if scene and elem and (scene == src_name or scene == anchor.source) and exists(prefix .. "_" .. elem) then
        return ready(prefix .. "_" .. elem)
      end
    end
    return ready(p)
  end
  env.get_node = env.ready
  env.node = env.ready
  setmetatable(env, {
    __index = _G,
    __newindex = function(t, k, v)
      if k == "onTap" then taps[key] = v
      elseif k == "onRelease" then releases[key] = v
      elseif k == "onTouchMove" then moves[key] = v
      elseif k == "onBegan" then begans[key] = v
      elseif k == "onEnded" then endeds[key] = v
      elseif k == "onMoved" then moveds[key] = v
      elseif k == "onCancelled" then cancelleds[key] = v
      elseif k == "_process" or k == "_progess" then processes[key] = v
      else rawset(t, k, v) end
    end
  })
  _spawn(function()
    local fn = assert(_load(code, name, "t", env))
    fn()
    if type(env._ready) == "function" then env._ready() end
  end)
end
local _stage = {
  setFocus = function(_, target, id)
    if target == nil or target == false then
      if id ~= nil then
        touch_focus[id] = nil
      else
        touch_focus = {}
      end
      return
    end
    if type(target) == "string" then target = ready(target) end
    touch_focus[id or 0] = target
  end,
}
display = display or {}
display.getCurrentStage = function() return _stage end

local function add_listener_at(path, target, h, ev, fn)
  if type(ev) ~= "string" then error("AddListener: имя события — строка", 3) end
  if type(fn) ~= "function" and type(fn) ~= "table" then
    error("AddListener: вторым аргументом нужна функция или таблица", 3)
  end
  if ev == "touch" or ev == "tap" then
    local list = touch_listeners[path]
    if not list then list = {}; touch_listeners[path] = list end
    list[#list + 1] = { ev = ev, fn = fn, target = target }
    return fn
  end
  return sig_connect(path, h, ev, fn)
end

local function remove_listener_at(path, ev, fn)
  if ev == "touch" or ev == "tap" then
    local list = touch_listeners[path]
    if not list then return end
    for i = #list, 1, -1 do
      if list[i].ev == ev and (fn == nil or list[i].fn == fn) then
        table.remove(list, i)
      end
    end
    return
  end
  sig_disconnect(path, ev, fn)
end

function AddListener(ev, fn) return add_listener_at("_global", nil, nil, ev, fn) end
addListener = AddListener
function RemoveListener(ev, fn) remove_listener_at("_global", ev, fn) end
removeListener = RemoveListener
Runtime = Runtime or {
  addEventListener = function(_, ev, fn) return AddListener(ev, fn) end,
  removeEventListener = function(_, ev, fn) RemoveListener(ev, fn) end,
  addListener = function(_, ev, fn) return AddListener(ev, fn) end,
  removeListener = function(_, ev, fn) RemoveListener(ev, fn) end,
}

local function make_touch_event(path, phase, x, y, dx, dy, id, sx, sy, target)
  local tid = id or 0
  if phase == "began" then
    touch_starts[tid] = { x = x, y = y }
  end
  local st = touch_starts[tid]
  local xs = st and st.x or x
  local ys = st and st.y or y
  if not target and path and path ~= "" then
    local ok, obj = pcall(ready, path)
    if ok then target = obj end
  end
  return {
    name = "touch",
    phase = phase,
    x = x,
    y = y,
    xStart = xs,
    yStart = ys,
    dx = dx or 0,
    dy = dy or 0,
    id = tid,
    screenX = sx or x,
    screenY = sy or y,
    time = _time or 0,
    target = target,
  }
end

local function call_event_cb(cb, ev, stop_on_nil)
  local fn = cb
  local self_arg
  if type(cb) == "table" then
    fn = cb[ev.name]
    if type(fn) ~= "function" then return false end
    self_arg = cb
  elseif type(cb) ~= "function" then
    return false
  end
  local co = coroutine.create(function()
    if self_arg then return fn(self_arg, ev) end
    return fn(ev)
  end)
  local ok, res = coroutine.resume(co)
  if not ok then error(res, 0) end
  if coroutine.status(co) ~= "dead" then
    waiting[#waiting + 1] = { co = co, t = res or 0 }
    return true
  end
  if stop_on_nil then
    return res ~= false
  end
  return res == true
end

local function run_touch_listeners(path, ev_name, ev)
  local list = touch_listeners[path]
  if not list or #list == 0 then return false end
  local snap = {}
  for i = 1, #list do
    if list[i].ev == ev_name then snap[#snap + 1] = list[i] end
  end
  local used = false
  for i = 1, #snap do
    local item = snap[i]
    if item and item.fn then
      ev.target = item.target or ev.target
      if call_event_cb(item.fn, ev, false) then
        used = true
      end
    end
  end
  return used
end

function _tap(full, x, y, sx, sy)
  local f = taps[full]
  local s = sigs[full]
  local list = s and s.l.pressed
  local used = false
  if f then _spawn(f) used = true end
  if list and #list > 0 then fireall(list) used = true end
  local tl = touch_listeners[full]
  if tl and #tl > 0 then
    local ok, tgt = pcall(ready, full)
    local ev = { name = "tap", x = x or 0, y = y or 0, screenX = sx or x or 0, screenY = sy or y or 0, numTaps = 1, time = _time or 0, target = ok and tgt or nil }
    if run_touch_listeners(full, "tap", ev) then used = true end
  end
  return used
end

function _touch_began(full, x, y, id, sx, sy)
  local ev = make_touch_event(full, "began", x, y, 0, 0, id, sx, sy)
  local f = begans[full]
  local s = sigs[full]
  local list = s and s.l.touch_began
  local used = false
  if f and call_event_cb(f, ev, true) then used = true end
  if list and #list > 0 then fireall(list, ev) used = true end
  if run_touch_listeners(full, "touch", ev) then used = true end
  return used
end

function _release(full, x, y, id, sx, sy)
  local ev = make_touch_event(full, "ended", x, y, 0, 0, id, sx, sy)
  local f = releases[full]
  local fe = endeds[full]
  local s = sigs[full]
  local list = s and s.l.released
  local list2 = s and s.l.touch_ended
  local used = false
  if f then _spawn(function() f(x, y, id) end) used = true end
  if fe and call_event_cb(fe, ev, true) then used = true end
  if list and #list > 0 then fireall(list, x, y, id) used = true end
  if list2 and #list2 > 0 then fireall(list2, ev) used = true end
  if run_touch_listeners(full, "touch", ev) then used = true end
  return used
end

function _touch_cancelled(full, x, y, dx, dy, id, sx, sy)
  local ev = make_touch_event(full, "cancelled", x, y, dx, dy, id, sx, sy)
  local fc = cancelleds[full]
  local s = sigs[full]
  local list = s and s.l.touch_cancelled
  local used = false
  if fc and call_event_cb(fc, ev, true) then used = true end
  if list and #list > 0 then fireall(list, ev) used = true end
  if run_touch_listeners(full, "touch", ev) then used = true end
  return used
end

function _touch_move(full, x, y, dx, dy, id, sx, sy)
  local ev = make_touch_event(full, "moved", x, y, dx, dy, id, sx, sy)
  local f = moves[full]
  local fm = moveds[full]
  local s = sigs[full]
  local list = s and s.l.touch_moved
  local used = false
  if f then _spawn(function() f(x, y, dx, dy, id) end) used = true end
  if fm and call_event_cb(fm, ev, true) then used = true end
  if list and #list > 0 then fireall(list, ev) used = true end
  if run_touch_listeners(full, "touch", ev) then used = true end
  return used
end

function _touch_focus_get(id)
  local f = touch_focus[id or 0]
  return f and f.path or nil
end

function _touch_end_id(id)
  local tid = id or 0
  touch_starts[tid] = nil
  touch_focus[tid] = nil
end

function _touch_global(phase, node_path, x, y, dx, dy, id, sx, sy)
  local ev = make_touch_event(node_path, phase, x, y, dx, dy, id, sx, sy)
  local used = false
  if run_touch_listeners("_global", "touch", ev) then used = true end
  if node_path and node_path ~= "" then
    if run_touch_listeners(node_path, "touch", ev) then used = true end
  end
  if phase == "began" and type(onBegan) == "function" then
    if call_event_cb(onBegan, ev, true) then used = true end
  elseif phase == "moved" and type(onMoved) == "function" then
    if call_event_cb(onMoved, ev, true) then used = true end
  elseif phase == "ended" and type(onEnded) == "function" then
    if call_event_cb(onEnded, ev, true) then used = true end
  elseif phase == "cancelled" and type(onCancelled) == "function" then
    if call_event_cb(onCancelled, ev, true) then used = true end
  end
  return used
end


-- Интернет / HTTP-запросы (асинхронно, не замораживают игру)
local _http_cbs = {}
http = {
  last_response = "",
  last_status = 0,
  last_error = "",
}

function _http_done(id, status, body)
  http.last_status = tonumber(status) or 0
  if http.last_status >= 200 and http.last_status < 400 then
    http.last_response = tostring(body or "")
    http.last_error = ""
  else
    http.last_response = tostring(body or "")
    http.last_error = tostring(body or ("HTTP " .. tostring(http.last_status)))
  end
  local cb = _http_cbs[id]
  _http_cbs[id] = nil
  if type(cb) == "function" then
    cb(http.last_response, http.last_status, http.last_error)
  end
end

function http.get(url, cb)
  local id = _http_req("GET", tostring(url or ""), "", "")
  if type(cb) == "function" then _http_cbs[id] = cb end
  return id
end

function http.post(url, body, cb, content_type)
  local id = _http_req("POST", tostring(url or ""), tostring(body or ""), tostring(content_type or "application/json; charset=utf-8"))
  if type(cb) == "function" then _http_cbs[id] = cb end
  return id
end

function http.request(method, url, body, cb, content_type)
  local id = _http_req(string.upper(tostring(method or "GET")), tostring(url or ""), tostring(body or ""), tostring(content_type or "application/json; charset=utf-8"))
  if type(cb) == "function" then _http_cbs[id] = cb end
  return id
end

-- помощники для блоков: объект из «=выражения» (имя или сам объект) и булево из любого значения
function _pn_tg(v)
  if type(v) == "string" then return ready(v) end
  return v
end

function _pn_bool(v)
  return v ~= false and v ~= nil and v ~= 0 and v ~= "false" and v ~= "0" and v ~= ""
end
