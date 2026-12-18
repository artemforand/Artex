return {
  name = "demo",
  orientation = "portrait",
  start = "node1",
  vars = {
    { name = "score", value = 0 },
    { name = "player", value = "Аня" },
  },
  nodes = {
    {
      id = "node1", name = "node1", bg = "#1e1f26", script = "nodes/node1/node1.lua",
      elements = {
        { id = "text1", type = "text", x = 40, y = 80, w = 280, h = 50, color = "#ffffff", text = "Счёт: {score}" },
        { id = "text2", type = "text", x = 40, y = 140, w = 280, h = 30, color = "#8b90a0", text = "Игрок: {player}" },
        { id = "button1", type = "button", x = 80, y = 220, w = 200, h = 70, color = "#4f8cff", text = "+1", press = 0.9, script = "nodes/node1/button1.lua" },
        { id = "button2", type = "button", x = 80, y = 320, w = 200, h = 70, color = "#2ecc71", text = "Дальше", press = 0.85, script = "nodes/node1/button2.lua" },
      },
    },
    {
      id = "node2", name = "node2", bg = "#26201e", script = "nodes/node2/node2.lua",
      elements = {
        { id = "label", type = "text", x = 40, y = 80, w = 280, h = 50, color = "#ffffff", text = "Счёт в другой ноде: {score}" },
        { id = "back", type = "button", x = 80, y = 220, w = 200, h = 70, color = "#e74c3c", text = "Назад", press = 0.9 },
      },
    },
  },
}
