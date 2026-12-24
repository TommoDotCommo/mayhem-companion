"""The letters of the tiers as solid things, as a Blender scene. The better the tier, the better what
they're made of: cracked stone, concrete, plastic, gold, lava, and S+ is on fire. A few words are made of the
same. One unit is as in creature.py, and a letter's middle is at 50, 50. make.py renders them."""
import math
from pathlib import Path

import bpy  # first: it brings the next one
import numpy as np
from mathutils import Euler, Matrix, Vector

from creature import add, grow, lit_material, material, mixed, rgb, shader, tuft

FONT = Path(__file__).resolve().parent.parent / "assets/fonts/BricolageGrotesque-ExtraBold.ttf"
TIERS = ("S+", "S", "A", "B", "C", "D", "F")
WORDS = dict(victory="Victory", defeat="Defeat", versus="VS")
SIZE = 9.2  # of the type, in units
# What's in a letter's picture: left, top, width and height. There's more above it than below, for the flames.
FRAME = (-5.0, -12.0, 110.0, 100.0)
# Flames on S+: where each stands, how long and how wide it is, and how far in front of the middle.
FLAMES = (
    (-3.8, 0.68, 0.35, 0.1), (-3.1, 1.28, 0.42, -0.2), (-2.2, 2.02, 0.5, 0.05), (-1.2, 1.55, 0.46, -0.2), (-0.35, 0.95, 0.36, 0.1),
    (1.15, 0.5, 0.22, 0.1), (1.65, 0.6, 0.24, -0.05), (2.1, 0.8, 0.28, 0.05), (2.65, 1.4, 0.36, -0.1), (3.4, 0.7, 0.26, 0.05), (3.85, 0.5, 0.22, 0.1),
)


def shine():
    """Something for them to reflect: a bright band above, and dark below."""
    tree = bpy.context.scene.world.node_tree
    nodes, links = tree.nodes, tree.links
    nodes.clear()
    out, sky, where, part, up, ramp = (nodes.new("ShaderNode" + n) for n in ("OutputWorld", "Background", "TexCoord", "SeparateXYZ", "MapRange", "ValToRGB"))
    up.inputs[1].default_value = -1
    colors(ramp, ((0.0, "#1a0f33"), (0.42, "#3b2a66"), (0.5, "#8d7cc4"), (0.56, "#ffffff"), (0.68, "#ffffff"), (0.74, "#8f86b8"), (1.0, "#cfc4ff")))
    sky.inputs[1].default_value = 0.75
    for a, b in ((where.outputs["Generated"], part.inputs[0]), (part.outputs["Y"], up.inputs[0]), (up.outputs[0], ramp.inputs[0]), (ramp.outputs[0], sky.inputs[0]), (sky.outputs[0], out.inputs[0])):
        links.new(a, b)


def solid(text, m, space=0.94, deep=0.85, soft=0.13, tilt=-23):
    """The text, in the middle of the scene. It leans back, so the edge under it can be seen."""
    curve = bpy.data.curves.new("rank", "FONT")
    curve.body, curve.font, curve.size, curve.space_character = text, bpy.data.fonts.load(str(FONT), check_existing=True), SIZE, space
    curve.extrude, curve.bevel_depth, curve.bevel_resolution, curve.resolution_u, curve.offset = deep, soft, 5, 24, -soft * 0.55
    o = add(bpy.data.objects.new("rank", curve))
    bpy.context.view_layer.update()
    low, high = np.array(o.bound_box).min(0), np.array(o.bound_box).max(0)
    mesh = bpy.data.meshes.new_from_object(o.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    bpy.data.objects.remove(o)
    mesh.transform(Matrix.Translation(Vector((-(low[0] + high[0]) / 2, -(low[1] + high[1]) / 2, 0))))
    mesh.materials.clear()
    mesh.materials.append(m)
    o = add(bpy.data.objects.new("rank", mesh))
    o.rotation_euler = Euler((math.radians(tilt), 0, 0))
    bpy.context.view_layer.update()
    return o


def burn(o, at):
    """Flames along the top of it. `at` is how far they are in their flickering."""
    rng, flicker, hairs, dice = np.random.default_rng(7), np.random.default_rng(5), [], []
    back = o.matrix_world.inverted()
    for i, (x, long, wide, z) in enumerate(FLAMES):
        # from above, the first there is of the letter
        top = next(y for y in np.arange(4.5, -4.5, -0.05) if o.ray_cast(back @ Vector((x, y, 9)), back.to_3x3() @ Vector((0, 0, -1)))[0])
        out = np.array([x * 0.06, 1, 0]) / math.hypot(x * 0.06, 1)
        wave = at + flicker.random()
        path, d = tuft(np.array([x, top - 0.18, 0.4 + z]), out, long * (1 + 0.14 * math.sin(2 * math.pi * wave)), wide, 0.75 if i % 2 else -0.6, 0.17, rng, 900, wave, 0.12, thin=0.012)
        hairs.append(path)
        dice.append(d)
    grow(np.concatenate(hairs), 0.011, lit_material("blaze", ((0.0, "#ff2f7d"), (0.35, "#ff5a3c"), (0.7, "#ff9a1e"), (1.0, "#ffe05a")), 0.5), np.concatenate(dice))


# ---------------------------------------------------------------- what they're made of

class Made:
    """A material and what's needed to give it a pattern."""

    def __init__(self, color, rough, shine=0.5, coat=0.0):
        self.m = material("rank", color, rough, shine)
        self.b = shader(self.m)
        self.b.inputs["Coat Weight"].default_value, self.b.inputs["Coat Roughness"].default_value = coat, 0.04

    def node(self, kind, *links_, **values):
        n = self.m.node_tree.nodes.new("ShaderNode" + kind)
        for name, v in values.items():
            n.inputs[name].default_value = v
        for socket, to in links_:
            self.link(socket, n.inputs[to])
        return n

    def link(self, a, b):
        self.m.node_tree.links.new(a, b)

    def ramp(self, by, stops):
        r = self.node("ValToRGB", (by, 0))
        colors(r, stops)
        return r.outputs[0]

    def height(self, stops):
        """Colors from the foot of a capital to its top."""
        up = self.node("SeparateXYZ", (self.node("TexCoord").outputs["Object"], 0)).outputs["Y"]
        part = self.node("MapRange", (up, 0))
        part.inputs[1].default_value, part.inputs[2].default_value = -3.3, 3.3
        return self.ramp(part.outputs[0], stops)

    def cracks(self, scale, width, where):
        """0 in a crack, 1 away from it."""
        at = self.node("Mapping", (self.node("TexCoord").outputs["Object"], 0), Location=(where, where * 2, 0)).outputs[0]
        bent = self.node("VectorMath", (self.node("TexNoise", (at, 0), Scale=1.4).outputs["Color"], 0), (at, 2))
        bent.operation, bent.inputs[1].default_value = "MULTIPLY_ADD", (0.7, 0.7, 0.7)
        cell = self.node("TexVoronoi", (bent.outputs[0], "Vector"), Scale=scale)
        cell.feature = "DISTANCE_TO_EDGE"
        part = self.node("MapRange", (cell.outputs["Distance"], 0))
        part.inputs[1].default_value, part.inputs[2].default_value = 0.0, width
        return part.outputs[0]

    def rough_up(self, by, much):
        self.link(self.node("Bump", (by, "Height"), Strength=much, Distance=0.12).outputs[0], self.b.inputs["Normal"])

    def paint(self, color, glow=0.0):
        self.link(color, self.b.inputs["Base Color"])
        if glow:
            self.link(color, self.b.inputs["Emission Color"])
            self.b.inputs["Emission Strength"].default_value = glow
        return self.m


def colors(ramp, stops):
    ends = ramp.color_ramp.elements
    for end, (at, color) in zip((ends[0], ends[1]), (stops[0], stops[-1])):
        end.position, end.color = at, rgb(color)
    for at, color in stops[1:-1]:
        ends.new(at).color = rgb(color)


def stone(light, dark, crack, scale, width, where):
    s = Made(light, 0.95, 0.15)
    grain = s.node("TexNoise", (s.node("TexCoord").outputs["Object"], 0), Scale=1.6, Detail=8).outputs[0]
    gap = s.cracks(scale, width, where)
    uneven = s.node("Math", (grain, 0), (gap, 2))
    uneven.operation, uneven.inputs[1].default_value = "MULTIPLY_ADD", 0.35
    s.rough_up(uneven.outputs[0], 0.9)
    return s.paint(mixed(s.m.node_tree.nodes, s.m.node_tree.links, gap, crack, s.ramp(grain, ((0.3, dark), (0.65, light)))))


def plastic(low, middle, top, rough, coat):
    p = Made(middle, rough, 0.5, coat)
    return p.paint(p.height(((0.0, low), (0.55, middle), (1.0, top))))


def gold():
    """As on old game boxes, with a hard horizon across the middle."""
    g = Made("#ffc31f", 0.22, 0.6, 1.0)
    return g.paint(g.height(((0.01, "#e08a00"), (0.21, "#ffc21a"), (0.4, "#fff2a8"), (0.475, "#fffbe0"), (0.49, "#a65a00"), (0.62, "#e69400"), (0.82, "#ffd23c"), (0.99, "#fff6c0"))), 0.12)


def lava(hot=0.0):
    """Bright in front, with a dark crust around it, or the gaps in an S fill up when it's small. `hot` is how
    much it glows, from 0 to 1."""
    l = Made("#ff6b1a", 0.5, 0.4)
    nodes, links = l.m.node_tree.nodes, l.m.node_tree.links
    gap = l.cracks(0.42, 0.085 + 0.075 * hot, 1.1)
    l.rough_up(gap, 0.6)
    plate = l.node("MapRange", (gap, 0))
    plate.inputs[1].default_value = 0.35
    front = mixed(nodes, links, plate.outputs[0], l.ramp(gap, ((0.0, "#fff0a0"), (0.25, "#ffb020"), (0.6, "#ff5a1a"), (1.0, "#c22a08"))), l.height(((0.0, "#c8170a"), (0.5, "#ff3d10"), (1.0, "#ff7a1a"))))
    crust = l.ramp(gap, ((0.0, "#ff8a1a"), (0.3, "#b2300a"), (0.7, "#6e160a"), (1.0, "#4a0d08")))
    ahead = l.node("MapRange", (l.node("SeparateXYZ", (l.node("TexCoord").outputs["Normal"], 0)).outputs["Z"], 0))
    ahead.inputs[1].default_value, ahead.inputs[2].default_value = 0.25, 0.75
    return l.paint(mixed(nodes, links, ahead.outputs[0], crust, front), 0.4 + 0.5 * hot)


def fire():
    f = Made("#ff5a3c", 0.25, 0.5, 1.0)
    return f.paint(f.height(((0.0, "#ff1f7a"), (0.45, "#ff5a3c"), (0.75, "#ffa01e"), (1.0, "#ffe066"))), 0.45)


def rank(tier, at=0.0):
    """The letter of a tier, in an empty scene. `at` is how far S+ is in its flames, and how hot S is."""
    shine()
    made = {
        "S+": fire, "S": lambda: lava(at), "A": gold,
        "B": lambda: plastic("#4f9a1c", "#7cc92e", "#b6ee5a", 0.22, 1.0),
        "C": lambda: plastic("#2f95ff", "#2f95ff", "#4aa6ff", 0.55, 0.0),
        "D": lambda: stone("#9aa0ac", "#6d727e", "#3a3d47", 0.25, 0.02, 0.4),
        "F": lambda: stone("#e0555b", "#a83940", "#3a1018", 0.42, 0.045, 1.7),
    }[tier]
    o = solid(tier, made())
    if tier == "S+":
        burn(o, at)


def word(name, density, room=0.35):
    """A word, in a picture that's just big enough for it and has this many pixels for each unit."""
    shine()
    made = dict(victory=gold, defeat=lambda: stone("#b5474c", "#7a2a30", "#2a0c12", 0.5, 0.05, 1.7), versus=lava)[name]
    o = solid(WORDS[name], made(), space=1.03)
    corners = np.array([o.matrix_world @ Vector(c) for c in o.bound_box])
    low, high = corners.min(0) - room, corners.max(0) + room
    s = bpy.context.scene
    s.render.resolution_x, s.render.resolution_y = (round((high[k] - low[k]) * density) for k in (0, 1))
    s.camera.data.ortho_scale = high[0] - low[0]
    s.camera.location = ((low[0] + high[0]) / 2, (low[1] + high[1]) / 2, 60)
