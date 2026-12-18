import os, sys, math
from PIL import Image, ImageDraw
root = sys.argv[1]; with_imgs = sys.argv[2] == "1"
p = os.path.join(root, "project"); os.makedirs(p + "/res/images", exist_ok=True) if False else None
os.makedirs(p + "/images", exist_ok=True); os.makedirs(p + "/nodes/node1", exist_ok=True)
open(p + "/.standalone", "w").write("1")
els = []
if with_imgs:
    for i in range(3):
        im = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
        d.ellipse((20, 20, 1004, 1004), fill=(50 + i * 60, 120, 220 - i * 50, 255)); im.save(p + f"/images/s{i}.png")
    bg = Image.new("RGB", (1080, 1920), (40, 90, 60)); bg.save(p + "/images/bg.png")
    els.append('{ id = "bg", type = "image", x = 0, y = 0, w = 360, h = 640, text = "res/images/bg.png" },')
    for i in range(3):
        els.append(f'{{ id = "s{i}", type = "image", x = {10+i*50}, y = {100+i*120}, w = 220, h = 220, text = "res/images/s{i}.png" }},')
els.append('{ id = "t", type = "text", x = 20, y = 20, w = 300, h = 40, text = "fps {_fps}" },')
open(p + "/project.lua", "w").write('return { name="project", orientation="portrait", start="node1", vars={}, nodes={ { id="node1", name="node1", bg="#1e1f26", script="nodes/node1/node1.lua", elements={' + "\n".join(els) + '} } } }')
open(p + "/nodes/node1/node1.lua", "w").write('')
