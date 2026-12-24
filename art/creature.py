"""The furry m whose arches are its eyebrows, and letters in the same fur, as a Blender scene.

Shapes are drawn like an SVG, y going down, with the m about 100 wide. Ten of those make one unit in
the scene, where z comes towards the camera. make.py renders it. The tier letters are in ranks.py."""
import math

import bpy  # first: it brings the next one
import bmesh
import numpy as np
from mathutils import Vector
from scipy.spatial import cKDTree

VIOLET = ("#3d0ab8", "#7a22ff", "#ae5eff", "#9036ff", "#de8fff")
WASHED = ("#2b2450", "#5d5288", "#8f86b2", "#6c6198", "#b2abcc")  # what's left of that at the bottom
GREY = ("#3b4257", "#8892ad", "#c3cbdd", "#9aa4be", "#dfe5f2")  # asleep
YELLOW = "#ffb60c"  # it's lit, so it comes out lighter
SLATE = "#323a50"

# The m: where its legs stand and end, how high an arch goes when it's raised and when it's lowered
# (left, right), how thick it is, its eyes, and how much of one each lid covers when it's asleep.
SHAPE = dict(legs=(11, 50, 89), feet=84, up=17, low=(38.5, 36.5), thick=9.5, eye=17.4, eyes=(30.5, 69.5), eye_y=59, eye_z=14, asleep=(0.56, 0.29))
# With less fur and bigger eyes, for when it's only a few pixels across.
TINY = dict(SHAPE, up=15.5, low=(37.5, 34), thick=9.9, eye=20.2, eyes=(29.5, 70.5), pupil=38, glint=0.27, long=0.34, asleep=(0.50, 0.25))
# How far up and across the outermost hairs of every pose go: left, top, width. With its hair up it needs
# more, but it stands in the same place.
FRAME, WIDER = (-3.5, -3.0, 107.0), (-21.0, -38.0, 142.0)

# Moods from which its hair stands up, and from which its eyes are wide open. At 1 its hair is on fire.
UP, AYE = 0.65, 7 / 8
# What its eyes do from AYE on: where each one is, how big it is and how big its pupils are. They start
# like the first and end up like the second.
AWAKE = dict(eyes=((30, 58, 19.5), (70, 58, 19.5)), pupil=33)
AGOG = dict(eyes=((25.5, 57, 27), (72.5, 60, 23)), pupil=18)


def row(xs, lengths, wide, z):
    return tuple((x, long, wide, z) for x, long in zip(xs, lengths))


# Its hair: the colors from the root to the tip, how much it shines by itself, how far tufts lean and turn up,
# and for each of them where it stands, how long and how wide it is and how far in front of the m. Few and
# big ones can still be made out when it's small.
PUNK = dict(
    colors=((0.0, "#5a12d8"), (0.3, "#a41cf0"), (0.65, "#ff2f92"), (1.0, "#ff8ac4")), glow=0.1, lean=0.15, turn=0.1,
    tufts=row((8, 18, 29, 40, 52, 63, 74, 85, 94), (0.8, 1.25, 1.6, 1.35, 1.35, 1.65, 1.6, 1.25, 0.8), 0.6, -0.15)
    + row((13, 24, 35, 46, 57, 68, 80), (0.6, 0.85, 0.95, 0.8, 0.9, 0.95, 0.8), 0.48, 0.35),
)
CHARGED = dict(
    colors=((0.0, "#4a10d0"), (0.3, "#6a35ff"), (0.6, "#2f9bff"), (1.0, "#8dfaff")), glow=0.35, lean=0.1, turn=0.05,
    tufts=row((2, 12, 23, 34, 45, 55, 66, 77, 88, 98), (0.9, 1.6, 2.1, 2.4, 2.2, 2.3, 2.4, 2.1, 1.6, 0.9), 0.62, -0.25)
    + row((7, 18, 29, 40, 50, 60, 71, 82, 93), (0.7, 1.1, 1.35, 1.2, 1.0, 1.2, 1.35, 1.1, 0.7), 0.5, 0.35),
)
ABLAZE = dict(
    colors=((0.0, "#5a12d8"), (0.22, "#b41ee0"), (0.5, "#ff2f7d"), (0.8, "#ff7a1a"), (1.0, "#ffc02e")), glow=0.3, lean=0.8, turn=0.24,
    tufts=((3, 1.16, 0.7, -0.3), (17, 2.15, 0.85, -0.2), (33, 3.3, 1.0, -0.3), (52, 3.8, 1.1, -0.25), (71, 3.14, 1.0, -0.3), (87, 1.98, 0.8, -0.2),
           (97, 1.07, 0.6, -0.3), (9, 0.99, 0.6, 0.35), (25, 1.57, 0.7, 0.45), (42, 1.9, 0.75, 0.4), (61, 1.82, 0.75, 0.45), (79, 1.49, 0.68, 0.4),
           (92, 0.91, 0.55, 0.35)),
)
# Lightning around it when it's charged, a picture after the other: where each bolt is, how big it is and
# how it's turned.
BOLTS = (
    ((-8, 10, 1.35, 0.5), (106, 7, 1.25, -0.55)),
    ((-10, 27, 1.05, 0.9), (103, -9, 1.2, -0.2)),
    ((-3, -9, 1.25, 0.15), (107.5, 25, 1.05, -1.0)),
    ((50, -21, 1.1, 0.25), (-10, 40, 0.75, 1.2), (110, 40, 0.75, -1.2)),
)

# ---------------------------------------------------------------- the scene

def begin(width, height, across, middle, samples=64, wall=None):
    """An empty scene, seen straight on: `across` wide, centred on `middle`."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine, s.cycles.device, s.cycles.samples = "CYCLES", "CPU", samples
    s.cycles.use_adaptive_sampling, s.cycles.adaptive_threshold = True, 0.012
    s.cycles.use_denoising, s.cycles.denoiser = True, "OPENIMAGEDENOISE"
    s.cycles.max_bounces, s.cycles.sample_clamp_indirect = 10, 6
    s.cycles.caustics_reflective = s.cycles.caustics_refractive = False
    s.cycles_curves.shape = "RIBBONS"
    s.render.resolution_x, s.render.resolution_y = width, height
    s.render.film_transparent = wall is None
    s.render.image_settings.file_format, s.render.image_settings.color_mode = "PNG", "RGBA"
    s.view_settings.view_transform = "Standard"
    s.world = bpy.data.worlds.new("sky")
    s.world.use_nodes = True
    camera = bpy.data.cameras.new("camera")
    camera.type, camera.ortho_scale = "ORTHO", across / 10
    s.camera = add(bpy.data.objects.new("camera", camera))
    x, y, _ = place(middle)
    s.camera.location = (x, y, 60)
    lights(s, "#fff2dc" if wall else "#e9e4ff")
    if wall:
        hang_on(wall)


def render(path):
    s = bpy.context.scene
    s.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)


def render_eyes(path):
    """The same picture with only the eyeballs in it, white on black: where pupils may be painted."""
    s = bpy.context.scene
    for m in bpy.data.materials:
        nodes, links = m.node_tree.nodes, m.node_tree.links
        glow = nodes.new("ShaderNodeEmission")
        glow.inputs[0].default_value = (1, 1, 1, 1)
        glow.inputs[1].default_value = float(m.name.startswith("eye"))
        links.new(glow.outputs[0], next(n for n in nodes if n.type == "OUTPUT_MATERIAL").inputs[0])
    for o in s.objects:
        o.hide_render = o.hide_render or o.type == "LIGHT"
    s.world.use_nodes, s.world.color = False, (0, 0, 0)
    s.cycles.max_bounces, s.cycles.samples, s.cycles.use_denoising = 0, 64, False
    s.view_settings.view_transform = "Raw"
    render(path)


def lights(s, sky, strength=0.6):
    """Sunlight, so a word is lit the same as one letter. Eyes reflect none of it but the main one."""
    for name, towards, power, color, wide in (
        ("key", (9, -13, -18), 2.6, "#ffffff", 12),
        ("fill", (-15, 5, -15), 0.72, "#ffd9f2", 30),
        ("rim", (-1, -17, -4), 1.1, "#ffffff", 20),
    ):
        sun = bpy.data.lights.new(name, "SUN")
        sun.energy, sun.color, sun.angle = power, rgb(color)[:3], math.radians(wide)
        o = add(bpy.data.objects.new(name, sun))
        o.rotation_euler = Vector(towards).to_track_quat("-Z", "Y").to_euler()
        o.visible_glossy = name == "key"
    nodes, links = s.world.node_tree.nodes, s.world.node_tree.links
    back = nodes.get("Background") or nodes.new("ShaderNodeBackground")
    out = nodes.get("World Output") or nodes.new("ShaderNodeOutputWorld")
    links.new(back.outputs[0], out.inputs[0])
    ray, dim = nodes.new("ShaderNodeLightPath"), nodes.new("ShaderNodeMapRange")
    back.inputs[0].default_value = rgb(sky)
    dim.inputs[3].default_value, dim.inputs[4].default_value = strength, 0.1
    links.new(ray.outputs["Is Glossy Ray"], dim.inputs[0])
    links.new(dim.outputs[0], back.inputs[1])


def hang_on(color, bounce="#ff9fce"):
    """A wall behind it. The light it throws back is pink: yellow would dull the violet."""
    m = material("wall", color, 0.6, 0.2)
    nodes, links = m.node_tree.nodes, m.node_tree.links
    links.new(mixed(nodes, links, nodes.new("ShaderNodeLightPath").outputs["Is Diffuse Ray"], color, bounce), shader(m).inputs["Base Color"])
    mesh, g = bpy.data.meshes.new("wall"), 300
    mesh.from_pydata([(-g, -g, 0), (g, -g, 0), (g, g, 0), (-g, g, 0)], [], [(0, 1, 2, 3)])
    mesh.materials.append(m)
    add(bpy.data.objects.new("wall", mesh)).visible_glossy = False


# ---------------------------------------------------------------- small helpers

def add(o):
    bpy.context.scene.collection.objects.link(o)
    return o


def place(p, z=0.0):
    p = np.asarray(p, float)
    return np.stack([(p[..., 0] - 50) / 10, (50 - p[..., 1]) / 10, np.full(p.shape[:-1], z / 10)], -1)


def rgb(code):
    c = [int(code[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c) + (1.0,)


def shader(m):
    return next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")


def material(name, color, rough, shine=0.5):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = shader(m)
    b.inputs["Base Color"].default_value = rgb(color)
    b.inputs["Roughness"].default_value, b.inputs["Specular IOR Level"].default_value = rough, shine
    return m


def mixed(nodes, links, by, a, b):
    """Color a or b, or something in between."""
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    links.new(by, mix.inputs["Factor"])
    for socket, c in zip([i for i in mix.inputs if i.type == "RGBA"], (a, b)):
        if isinstance(c, str):
            socket.default_value = rgb(c)
        else:
            links.new(c, socket)
    return next(o for o in mix.outputs if o.type == "RGBA")


def fur_material(root, middle, tip, middle2, tip2):
    """Dark at the root and light at the tip. Every hair is somewhere between the two mixtures."""
    m = material("fur", middle, 0.42, 0.35)
    nodes, links = m.node_tree.nodes, m.node_tree.links
    b, hair = shader(m), nodes.new("ShaderNodeHairInfo")
    b.inputs["Sheen Weight"].default_value, b.inputs["Sheen Tint"].default_value = 0.2, rgb("#e6ccff")

    def ramp(*colors):
        r = nodes.new("ShaderNodeValToRGB")
        ends = r.color_ramp.elements
        ends[0].position, ends[0].color, ends[1].position, ends[1].color = 0.0, rgb(colors[0]), 1.0, rgb(colors[2])
        ends.new(0.5).color = rgb(colors[1])
        links.new(hair.outputs["Intercept"], r.inputs[0])
        return r.outputs[0]

    links.new(mixed(nodes, links, hair.outputs["Random"], ramp(root, middle, tip), ramp(root, middle2, tip2)), b.inputs["Base Color"])
    return m


def ball(name, at, r, m):
    mesh, b = bpy.data.meshes.new(name), bmesh.new()
    bmesh.ops.create_uvsphere(b, u_segments=160, v_segments=80, radius=r)
    b.to_mesh(mesh)
    b.free()
    mesh.materials.append(m)
    for p in mesh.polygons:
        p.use_smooth = True
    o = add(bpy.data.objects.new(name, mesh))
    o.location = at
    return o


# ---------------------------------------------------------------- lines

def line(a, b, n):
    t = np.linspace(0, 1, n)[:, None]
    return np.array(a) * (1 - t) + np.array(b) * t


def arc(middle, rx, ry, start, end, n):
    """Angles in degrees, clockwise from the right."""
    t = np.radians(np.linspace(start, end, n))
    return np.stack([middle[0] + rx * np.cos(t), middle[1] + ry * np.sin(t)], -1)


def join(*parts):
    out = [parts[0]]
    for p in parts[1:]:
        out.append(p[1:] if np.allclose(p[0], out[-1][-1]) else p)
    return np.concatenate(out)


class Tube:
    """Part of a letter: the line along its middle and how thick it is around that. `rest` is the same
    line in the pose where its hairs are dealt out, so each stays where it grows when an arch moves."""

    def __init__(self, line_, thick, rest=None, closed=False):
        self.line, self.rest = (place(p, 9.5) for p in (line_, line_ if rest is None else rest))
        self.r, self.closed = thick / 10, closed
        self.far = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(self.rest, axis=0), axis=1))])
        self.size = self.far[-1] * self.r

    def at(self, far, line_):
        """The points this far along, and which way it goes there."""
        def on(u):
            return np.stack([np.interp(np.clip(u, 0, self.far[-1]), self.far, line_[:, k]) for k in range(3)], -1)

        way = on(far + 0.08) - on(far - 0.08)
        return on(far), way / np.maximum(np.linalg.norm(way, axis=1), 1e-9)[:, None]

    def skin(self, m):
        curve = bpy.data.curves.new("skin", "CURVE")
        curve.dimensions, curve.bevel_depth, curve.bevel_resolution = "3D", self.r * 0.94, 6
        points = self.line[:-1] if self.closed else self.line
        s = curve.splines.new("POLY")
        s.points.add(len(points) - 1)
        s.use_cyclic_u = self.closed
        for p, at in zip(s.points, points):
            p.co = (*at, 1)
        curve.materials.append(m)
        add(bpy.data.objects.new("skin", curve))
        if not self.closed:
            for end in (0, -1):
                ball("skin", self.line[end], self.r * 0.94, m)


# ---------------------------------------------------------------- fur

DOWN = np.array([0, -1, 0.0])


def roots(tube, count, rng):
    """Where hairs grow, the same at rest, which way is out, and which way the coat lies there. It lies
    downhill, and on top of an arch it fans out."""
    ends = 0 if tube.closed else 4 * math.pi * tube.r**2
    side = 2 * math.pi * tube.size
    n = int(count * side / (side + ends))
    far, turn = rng.random(n) * tube.far[-1], rng.random(n) * 2 * math.pi

    def on(line_):
        p, way = tube.at(far, line_)
        across = np.stack([-way[:, 1], way[:, 0], np.zeros(n)], -1)
        out = np.cos(turn)[:, None] * across + np.sin(turn)[:, None] * np.array([0, 0, 1.0])
        return p + out * tube.r, out, way

    p, out, way = on(tube.line)
    parts = [(p, on(tube.rest)[0], out, -way * np.tanh(way[:, 1:2] * 1.9))]
    for end, sign in ((0, -1), (-1, 1)) if ends else ():
        v = rng.normal(size=(int((count - n) / 2), 3))
        v /= np.linalg.norm(v, axis=1)[:, None]
        away = tube.at(np.array([0.0 if end == 0 else tube.far[-1]]), tube.line)[1][0] * sign
        v -= 2 * np.minimum(v @ away, 0)[:, None] * away
        parts.append((tube.line[end] + v * tube.r, tube.rest[end] + v * tube.r, v, falling(v)))
    return [np.concatenate(k) for k in zip(*parts)]


def falling(out):
    """Straight down along the skin, and nowhere on the very top."""
    way = DOWN - out * (out @ DOWN)[:, None]
    return way * np.tanh(np.linalg.norm(way, axis=1) * 1.9)[:, None]


def swirl(p, fine, seed):
    """Smooth noise: neighbours lean the same way."""
    rng, out = np.random.default_rng(seed), np.zeros_like(p)
    for k in range(5):
        out += np.sin(p @ (rng.normal(size=(3, 3)) * fine * (1 + k * 0.6)).T + rng.uniform(0, 6.28, 3)) / (1 + k * 0.5)
    return out / 2.2


def strands(p, rest, out, lie, long, rng, points, up=0.8, along=0.5, fall=0.3, wild=0.2, messy=0.1):
    """Each hair leaves the skin, lies down with the coat and gives in to gravity."""
    big, small = swirl(rest, 0.8, 2), swirl(rest, 3.6, 3)
    first = out * up + lie * along * 0.7 + big * wild * 0.6 + small * wild * 0.4 + rng.normal(size=p.shape) * messy
    last = out * up * 0.28 + lie * along + DOWN * fall + big * wild + small * wild * 0.8 + rng.normal(size=p.shape) * messy
    hairs, at = np.empty((len(p), points, 3)), p - out * 0.03
    hairs[:, 0] = at
    for k in range(1, points):
        way = first + (last - first) * k / (points - 1)
        at = at + way / np.linalg.norm(way, axis=1)[:, None] * (long / (points - 1))[:, None]
        hairs[:, k] = at
    return hairs


def grow(hairs, thin, m, dice):
    n, points = hairs.shape[:2]
    if not n:
        return
    h = bpy.data.hair_curves.new("fur")
    h.add_curves([points] * n)
    h.position_data.foreach_set("vector", hairs.astype("f").reshape(-1))
    taper = 1 - 0.82 * np.linspace(0, 1, points) ** 1.7
    radius = h.attributes.get("radius") or h.attributes.new("radius", "FLOAT", "POINT")
    radius.data.foreach_set("value", (thin * np.tile(taper, n) * np.repeat(0.75 + 0.5 * dice, points)).astype("f"))
    h.materials.append(m)
    add(bpy.data.objects.new("fur", h))


def coat(tubes, count, long, thin, m, rng, short=None, locks=0, points=8, **how):
    """One layer of fur. With `locks`, hairs lean a little towards one of that many of them."""
    whole = sum(t.size for t in tubes)
    p, rest, out, lie = (np.concatenate(k) for k in zip(*(roots(t, int(count * t.size / whole), rng) for t in tubes)))
    n, dice = len(p), rng.random(len(p))
    long = long * (0.7 + 0.5 * rng.random(n)) * (1 + 0.22 * swirl(rest, 1.0, 8)[:, 0])
    if short is not None:
        long = long * short(p, out)
    hairs = strands(p, rest, out, lie, long, rng, points, **how)
    if locks:
        lead = rng.choice(n, locks, replace=False)
        near = cKDTree(np.hstack([rest[lead], out[lead] * 0.25])).query(np.hstack([rest, out * 0.25]))[1]
        pull = (np.linspace(0, 1, points) ** 1.15 * 0.26)[None, :, None]
        hairs = hairs * (1 - pull) + hairs[lead][near] * pull
    hairs[:, 1:, 2] = np.maximum(hairs[:, 1:, 2], 0.02)  # not through the wall
    seen = out[:, 2] > -0.35
    grow(hairs[seen], thin, m, dice[seen])


def fluff(tubes, density, long, m, rng, short=None):
    """The whole coat, for as much skin as an m has: undercoat, coat, and a few strays that soften the edge."""
    how = dict(up=0.82, along=0.72, fall=0.62, wild=0.24, messy=0.13)
    size = density * sum(t.size for t in tubes) / 14.5
    coat(tubes, int(230_000 * size), long * 0.56, 0.0105, m, rng, short, points=6, messy=0.1, up=0.8, along=0.5, fall=0.3, wild=0.2)
    coat(tubes, int(494_000 * size), long, 0.0082, m, rng, short, locks=int(4200 * size / density), **how)
    coat(tubes, int(9_000 * size), long * 1.17, 0.0057, m, rng, short, **{**how, "messy": 0.32, "up": 1.1})


def clear(tubes, least=0.4, reach=0.95, soft=0.45):
    """Cuts hairs short where they'd grow into another part of the letter, to keep its holes open."""
    r = np.concatenate([np.full(len(t.line), t.r) for t in tubes])
    lines = cKDTree(np.concatenate([t.line for t in tubes]))

    def short(p, out):
        keep = np.ones(len(p))
        for step in (0.5, 1.0):
            d, i = lines.query(p + out * reach * step + DOWN * 0.12)
            keep = np.minimum(keep, least + (1 - least) * np.clip((d - r[i]) / soft / step, 0, 1))
        return keep

    return short


# ---------------------------------------------------------------- hair that stands up

def lit_material(name, colors, glow):
    """Goes through these colors along each hair, and shines a little by itself."""
    m = material(name, colors[1][1], 0.45, 0.3)
    nodes, links = m.node_tree.nodes, m.node_tree.links
    b, ramp = shader(m), nodes.new("ShaderNodeValToRGB")
    stops = ramp.color_ramp.elements
    for stop, (at, color) in zip((stops[0], stops[1]), (colors[0], colors[-1])):
        stop.position, stop.color = at, rgb(color)
    for at, color in colors[1:-1]:
        stops.new(at).color = rgb(color)
    links.new(nodes.new("ShaderNodeHairInfo").outputs["Intercept"], ramp.inputs[0])
    for socket in ("Base Color", "Emission Color"):
        links.new(ramp.outputs[0], b.inputs[socket])
    b.inputs["Emission Strength"].default_value = glow
    return m


def tuft(base, out, long, wide, lean, turn, rng, hairs, wave=0.0, sway=0.0, points=12, thin=0.025):
    """Hairs that start in a circle and meet at the tip. It leaves along `out`, leans to a side by `lean` and
    turns up by `turn` of its length. `wave` is how far it is in its flickering, from 0 to 1 and around again."""
    t = np.linspace(0, 1, points)
    s = t[None, :, None]
    side, up = np.array([out[1], -out[0], 0.0]), np.array([0, long, 0.0])
    blow = side * long * lean
    k, around = np.sqrt(rng.random(hairs)), rng.random(hairs) * 2 * math.pi
    off = (side * (k * np.cos(around))[:, None] + np.array([0, 0, 0.7]) * (k * np.sin(around))[:, None]) * wide
    # where a hair starts, two points that pull at it, and where it ends
    p = (off, off * 1.12 + out * long * 0.42 + blow * 0.34, off * 0.42 + out * long * 0.75 - blow * 0.1 + up * turn * 0.42,
         out * long * 0.98 + blow * 0.16 + up * turn + rng.normal(size=(hairs, 3)) * thin)
    path = base + sum(q[:, None] * w for q, w in zip(p, ((1 - s) ** 3, 3 * s * (1 - s) ** 2, 3 * s**2 * (1 - s), s**3)))
    # a wave runs up a flame, and is widest at its tip
    path = path + side * long * sway * s * np.sin(2 * math.pi * (wave - s * 0.7))
    # some hairs stop on the way, which makes it thin at the end
    far = t * (1 - rng.random(hairs) ** 2.2 * 0.62)[:, None] * (points - 1)
    before, n = np.clip(far.astype(int), 0, points - 2), np.arange(hairs)[:, None]
    part = (far - before)[..., None]
    return path[n, before] * (1 - part) + path[n, before + 1] * part, rng.random(hairs)


def crest(c, tops, look, rng, size=1.0, at=0.0, hairs=1700):
    """Tufts along the top of the m, whose arches are this high. `at` is how far it is in its flickering."""
    (a, b, d), half = c["legs"], 0.6
    reach = (b - a - half) / 2 + c["thick"] + 3  # from the middle of an arch to where its fur ends
    middles = (((a + b - half) / 2, tops[0] + (b - a) / 2), ((b + d + half) / 2, tops[1] + (d - b) / 2))
    flicker, all_, dice = np.random.default_rng(11), [], []
    for i, (x, long, wide, z) in enumerate(look["tufts"]):
        high = min((y - math.sqrt(reach**2 - (x - m) ** 2) for m, y in middles if abs(x - m) < reach), default=60)
        y = high + 6 + max(z, 0) * 4
        out = np.array([x - 50, 96 - y, 0.0])
        out /= np.linalg.norm(out)
        lean = look["lean"] * (1 if i % 2 else -0.75) * (0.8 + 0.4 * rng.random())
        wave, calm = at + flicker.random(), 1.0
        if look is ABLAZE:
            calm = 1 + 0.12 * math.sin(2 * math.pi * wave)
        path, d_ = tuft(place((x, y), 9.5 + 10 * z), out, long * size * calm, wide, lean, look["turn"], rng, hairs, wave, 0.11 if look is ABLAZE else 0.0)
        all_.append(path)
        dice.append(d_)
    hairs = np.concatenate(all_)
    hairs[:, :, 2] = np.maximum(hairs[:, :, 2], 0.02)
    grow(hairs, 0.014, lit_material("crest", look["colors"], look["glow"]), np.concatenate(dice))


def lightning(bolts):
    m = material("bolt", "#35d9ff", 0.3)
    shader(m).inputs["Emission Color"].default_value, shader(m).inputs["Emission Strength"].default_value = rgb("#35d9ff"), 0.75
    for x, y, size, turn in bolts:
        b, mesh, (at, up, _) = bmesh.new(), bpy.data.meshes.new("bolt"), place((x, y))
        way = np.array([[math.cos(turn), -math.sin(turn)], [math.sin(turn), math.cos(turn)]]) * size
        zigzag = [way @ p for p in ((0.15, 1), (-0.55, -0.1), (-0.08, -0.1), (-0.3, -1), (0.6, 0.22), (0.1, 0.22), (0.5, 1))]
        front = bmesh.ops.extrude_face_region(b, geom=[b.faces.new([b.verts.new((at + p[0], up + p[1], 1.6)) for p in zigzag])])
        bmesh.ops.translate(b, verts=[v for v in front["geom"] if isinstance(v, bmesh.types.BMVert)], vec=(0, 0, 0.14))
        b.to_mesh(mesh)
        b.free()
        mesh.materials.append(m)
        add(bpy.data.objects.new("bolt", mesh))


# ---------------------------------------------------------------- the m

def pose(mood, nay, mayhaps, aye):
    return nay + (mayhaps - nay) * mood * 2 if mood < 0.5 else mayhaps + (aye - mayhaps) * min((mood - 0.5) / (AYE - 0.5), 1)


def between(a, b, part):
    return tuple(x + (y - x) * part for x, y in zip(a, b))


def frame(mood):
    return WIDER if mood > UP else FRAME


def coat_of(mood):
    """The less it likes something, the less color it has."""
    part = 0.9 * max(1 - mood * 2, 0) ** 1.2

    def mix(a, b):
        return "#" + "".join(f"{round(int(a[i : i + 2], 16) * (1 - part) + int(b[i : i + 2], 16) * part):02x}" for i in (1, 3, 5))

    return tuple(mix(a, b) for a, b in zip(VIOLET, WASHED))


def arches(left, right, c):
    """The m as two tubes, side by side in the middle leg."""
    (a, b, d), foot = c["legs"], c["feet"]
    r, half = (b - a) / 2, 0.6
    return (
        join(line((a, foot), (a, left + r), 24), arc(((a + b - half) / 2, left + r), r - half / 2, r - half / 2, 180, 360, 60), line((b - half, left + r), (b - half, foot), 28)),
        join(line((b + half, foot), (b + half, right + r), 28), arc(((b + d + half) / 2, right + r), r - half / 2, r - half / 2, 180, 360, 60), line((d, right + r), (d, foot), 24)),
    )


def eye(i, at, r, look, size, glint):
    """A glossy white ball. `look` is where its pupil points, or None for no pupil."""
    m = material(f"eye {i}", "#ffffff", 0.12)
    b = shader(m)
    b.inputs["Coat Weight"].default_value, b.inputs["Coat Roughness"].default_value = 1, 0.02
    o = ball(f"eye {i}", at, r, m)
    if look is None:
        return
    nodes, links = m.node_tree.nodes, m.node_tree.links
    where, unit, dot, edge = (nodes.new("ShaderNode" + n) for n in ("TexCoord", "VectorMath", "VectorMath", "MapRange"))
    unit.operation, dot.operation = "NORMALIZE", "DOT_PRODUCT"
    dot.inputs[1].default_value = Vector(look).normalized()
    c = math.cos(math.radians(size))
    edge.inputs[1].default_value, edge.inputs[2].default_value = c - 0.004, c + 0.004
    links.new(where.outputs["Object"], unit.inputs[0])
    links.new(unit.outputs[0], dot.inputs[0])
    links.new(dot.outputs["Value"], edge.inputs[0])
    links.new(mixed(nodes, links, edge.outputs[0], "#ffffff", "#120c22"), b.inputs["Base Color"])
    # A lamp that only this eye reflects makes the glint, up and to the side in the pupil.
    x, y = look[0] * 0.55 + 0.09, look[1] * 0.55 + 0.285
    out = Vector((x, y, math.sqrt(1 - x * x - y * y)))
    back, away = 2 * out.z * out - Vector((0, 0, 1)), 24.0
    lamp = bpy.data.lights.new("glint", "AREA")
    lamp.shape, lamp.size = "DISK", 2 * away * math.tan(2 * math.asin(glint / 2))
    lamp.energy = 60 * math.pi * math.pi * (lamp.size / 2) ** 2
    l = add(bpy.data.objects.new("glint", lamp))
    l.location = Vector(at) + out * r + back * away
    l.rotation_euler = (-back).to_track_quat("-Z", "Y").to_euler()
    l.visible_diffuse = False
    l.light_linking.receiver_collection = bpy.data.collections.new("glint")
    l.light_linking.receiver_collection.objects.link(o)


def lid(at, r, shut, tilt, density, long, skin, fur, rng, bow=12, lower=False):
    """A furry shell over an eye. It covers this much of it, its edge leans by `tilt` and bows by `bow` degrees."""
    n = int(300_000 * density)
    v, dice, more = rng.normal(size=(n, 3)), rng.random(n), rng.random(n)
    layers = [np.random.default_rng(int(rng.integers(1 << 30))) for _ in range(2)]
    if shut < 0.02:
        return
    a, b = math.radians(tilt), math.radians(bow)
    out = np.array([math.sin(a), math.cos(a) * math.cos(b), math.sin(b)]) * (-1 if lower else 1)
    cut = r * (1 - 2 * shut)
    shell = ball("lid", at, r * 1.05, skin)
    mesh = bmesh.new()
    mesh.from_mesh(shell.data)
    bmesh.ops.bisect_plane(mesh, geom=mesh.verts[:] + mesh.edges[:] + mesh.faces[:], plane_co=Vector(out) * cut, plane_no=Vector(out), clear_inner=True)
    mesh.to_mesh(shell.data)
    mesh.free()
    v /= np.linalg.norm(v, axis=1)[:, None]
    above = v @ out * r * 1.05 - cut
    edge = np.clip(above / (r * 0.55), 0, 1)
    seen = (above > 0) & (v[:, 2] > -0.35)
    way = DOWN - v * (v @ DOWN)[:, None]
    way /= np.maximum(np.linalg.norm(way, axis=1), 0.3)[:, None]
    grain = v * 2.2 + np.array([at[0], 3, 0])
    for k, (upto, l, how) in enumerate(((0.33, 0.24, dict(up=0.8, along=0.4, fall=0.2, messy=0.22)), (1.0, long, dict(up=0.8 if lower else 0.42, along=1.05, fall=0.45, messy=0.13)))):
        l = l * (0.6 + 0.6 * dice) * ((0.3 + 0.7 * edge) if lower else (0.55 + 0.45 * edge))
        hairs = strands(np.asarray(at) + v * r * 1.05, grain, v, way, l, layers[k], 8, wild=0.3, **how)
        pick = seen & (more < upto)
        grow(hairs[pick], 0.01, fur, dice[pick])


def creature(mood=0.5, look=(0.56, -0.03, 0.83), asleep=False, density=1.0, c=SHAPE, seed=4, at=0.0):
    """0 is nay, a half is mayhaps, AYE is aye, and at 1 its hair is on fire. `at` is how far into its flames
    or lightning it is, from 0 to 1 and around again."""
    rng = np.random.default_rng(seed)
    colors = GREY if asleep else coat_of(mood)
    skin, fur, long = material("skin", colors[0], 0.9), fur_material(*colors), c.get("long", 0.46)
    mood = 0.0 if asleep else mood
    wide_open, wow = mood >= AYE, max(mood - AYE, 0) / (1 - AYE)
    (left, right), up = c["low"], c["up"]
    tops = pose(mood, left, left - 1, up), pose(mood, right, up, up)
    now, rest = arches(*tops, c), arches(left - 1, up, c)
    tubes = [Tube(n, c["thick"], r) for n, r in zip(now, rest)]
    for t in tubes:
        t.skin(skin)
    eyes, pupil = [(x, c["eye_y"], c["eye"]) for x in c["eyes"]], c.get("pupil", 35)
    if wide_open:
        eyes = [between(a, b, wow) for a, b in zip(AWAKE["eyes"], AGOG["eyes"])]
        pupil = AWAKE["pupil"] + (AGOG["pupil"] - AWAKE["pupil"]) * wow
    eyes = [(place((x, y), c["eye_z"]), r / 10) for x, y, r in eyes]

    def short(p, out):
        keep = np.ones(len(p))
        for e, _ in eyes:  # inside an arch, over its eye
            to = np.clip(((e - p)[:, :2] * out[:, :2]).sum(1) / 2.2, 0, 1)
            keep *= np.where(abs(p[:, 0] - e[0]) < 2 + 0.4 * wide_open, 1 - (0.45 + 0.15 * wide_open) * to, 1)
        return keep

    fluff(tubes, density, long * (1.2 if wide_open and not wow else 1), fur, rng, short)
    if wow:  # it catches fire as it goes
        crest(c, tops, ABLAZE, rng, wow, at)
    elif wide_open:
        crest(c, tops, CHARGED, rng, 1 + 0.07 * math.sin(at * 40))
        lightning(BOLTS[round(at * len(BOLTS)) % len(BOLTS)])
    elif mood > UP:
        crest(c, tops, PUNK, rng, min(0.8 + (mood - UP) * 2, 1.1))
    for i, (at_, r) in enumerate(eyes):
        if asleep:
            ball("shut", at_, r * 0.99, material("dark", "#120c22", 0.9))
            upper, lower = c["asleep"]
            lid(at_, r, upper, 0, density, 0.34, skin, fur, rng, 30)
            lid(at_, r, lower, 0, density, 0.22, skin, fur, rng, 30, True)
            continue
        eye(i, at_, r, look, pupil, c.get("glint", 0.2))
        shut, tilt = ((0.47, 0.40, 0), (5, 5, 0)) if i == 0 else ((0.44, 0, 0), (-5, 0, 0))
        lid(at_, r, pose(mood, *shut), pose(mood, *tilt), density, 0.34, skin, fur, rng)


# ---------------------------------------------------------------- the rest of the word

TOP, FOOT, TALL, DEEP, THICK = 38.5, 84.0, 14.0, 117.0, 8.6


def alphabet():
    """For each letter its lines, whether each is a ring, and how wide it is."""
    middle, half = (TOP + FOOT) / 2, (FOOT - TOP) / 2
    bowl = (arc((19, middle), 19, half, 0, 360, 121), True)
    return dict(
        a=([bowl, (line((38, TOP), (38, FOOT), 40), False)], 38),
        y=([(join(line((0, TOP), (0, FOOT - 18), 26), arc((18, FOOT - 18), 18, 18, 180, 0, 50)), False),
            (join(line((36, TOP), (36, DEEP - 18), 50), arc((18, DEEP - 18), 18, 18, 0, 140, 40)), False)], 36),
        h=([(line((0, TALL), (0, FOOT), 60), False),
            (join(arc((18.5, TOP + 18.5), 18.5, 18.5, 180, 360, 50), line((37, TOP + 18.5), (37, FOOT), 24)), False)], 37),
        p=([bowl, (line((0, TOP), (0, DEEP), 60), False)], 38),
        s=([(join(arc((15.5, TOP + half / 2 + 0.2), 15.5, half / 2 + 0.2, 332, 90, 60), arc((15.5, FOOT - half / 2 - 0.2), 15.5, half / 2 + 0.2, 270, 512, 60)), False)], 31),
    )


CLOSER = dict(ay=0.5, yh=2.5, ap=2.5, ps=-2.5)


def letters(text="ayhaps", colors=VIOLET, density=1.0, gap=9.5, seed=5):
    """The letters that follow the m, standing on the same line. Returns where the last one ends."""
    rng = np.random.default_rng(seed)
    skin, fur, shapes = material("skin", colors[0], 0.9), fur_material(*colors), alphabet()
    x = SHAPE["legs"][2] + SHAPE["thick"]
    for before, letter in zip("m" + text, text):
        lines, wide = shapes[letter]
        x += gap + CLOSER.get(before + letter, 0) + THICK
        tubes = [Tube(l + np.array([x, 0]), THICK * (0.93 if letter == "s" else 1), closed=ring) for l, ring in lines]
        for t in tubes:
            t.skin(skin)
        fluff(tubes, density, 0.42, fur, rng, clear(tubes))
        x += wide + THICK
    return x
