"""The levels of League's challenges as badges, as a Blender scene: a cut stone in a frame. The higher the
level, the better what it's made of and the more blades it has. One unit is as in creature.py, and the middle
of the stone is at 50, 60. make.py renders them."""
import math

import bpy  # first: it brings the next one
import bmesh
import numpy as np
from mathutils import Euler

from creature import add, material, shader
from ranks import colors, shine

FRAME = (-5.0, 0.0, 110.0, 100.0)  # what's in a picture: left, top, width and height
MIDDLE = (0.0, -1.0)
WIDE, HIGH = 2.3, 2.75  # half of the stone
TILT = -14


def metal(low, middle, top):
    return dict(low=low, middle=middle, top=top)


def stone(dark, middle, light, glow=0.12):
    return dict(dark=dark, middle=middle, light=light, glow=glow)


STEEL, GOLD = metal("#4c5566", "#98a4b6", "#f4f8ff"), metal("#a85c00", "#f7a80c", "#ffe78c")
# The stone, the frame, the blades, and for each blade on one side: where it starts, which way it points in
# degrees up from the side, how long and how wide it is. Then the same for those on top.
LEVELS = dict(
    none=dict(stone=stone("#0b0620", "#150b30", "#24164c", 0.0), frame=metal("#2c2148", "#47396e", "#6f609c")),
    iron=dict(stone=stone("#2c2f35", "#50555e", "#7d848f", 0.0), frame=metal("#24272d", "#484d56", "#868e9a")),
    bronze=dict(stone=stone("#5c2c12", "#a65a2c", "#e89a66", 0.05), frame=metal("#4a2210", "#97552f", "#eaa87a")),
    silver=dict(stone=stone("#5b6a7e", "#9fb0c4", "#eef5fc", 0.05), frame=metal("#4a5464", "#94a2b4", "#f2f7fc"), side=((1.9, 28, 2.5, 0.85),)),
    gold=dict(stone=stone("#c05a00", "#ffb414", "#ffe98a", 0.15), frame=GOLD, side=((1.6, 38, 3.0, 0.95),)),
    platinum=dict(stone=stone("#06685f", "#14c0a2", "#9cf7e2", 0.15), frame=metal("#3f7d82", "#a5d6d0", "#f4fffd"), side=((1.6, 48, 3.3, 0.95), (1.9, 12, 2.6, 0.85))),
    diamond=dict(stone=stone("#0f34b8", "#2f7cff", "#a9dcff", 0.2), frame=STEEL, blades=metal("#1c49cc", "#5c9fff", "#e6f4ff"), side=((1.5, 55, 3.7, 1.0), (1.9, 24, 3.2, 0.95), (1.9, -10, 2.3, 0.75))),
    master=dict(stone=stone("#5209b8", "#a838ff", "#ecb2ff", 0.25), frame=metal("#3f1880", "#8a48d4", "#e8c4ff"), side=((1.3, 62, 4.0, 1.05), (1.7, 34, 3.7, 1.0), (1.9, 4, 2.9, 0.85)), top=((0, 2.3, 0.8),)),
    grandmaster=dict(stone=stone("#8f0626", "#ff2a40", "#ffaa98", 0.3), frame=metal("#241e2e", "#564e68", "#c2b8da"), blades=metal("#7c0a20", "#e82a42", "#ffab98"), side=((1.2, 66, 4.6, 1.1), (1.6, 42, 4.3, 1.05), (1.9, 17, 3.05, 0.95), (1.8, -12, 2.5, 0.75)), top=((-16, 2.2, 0.7), (16, 2.2, 0.7), (0, 2.8, 0.9))),
    challenger=dict(stone=stone("#0672b4", "#1fc8f6", "#c4fbff", 0.4), frame=GOLD, blades=GOLD, side=((1.1, 70, 4.9, 1.15), (1.5, 49, 4.8, 1.15), (1.8, 28, 3.45, 1.05), (1.9, 6, 2.85, 0.9), (1.7, -18, 2.4, 0.75)), top=((-20, 2.5, 0.75), (20, 2.5, 0.75), (0, 3.2, 1.0))),
)


def faceted(name, points, faces, m):
    """Flat faces, as if cut."""
    mesh, b = bpy.data.meshes.new(name), bmesh.new()
    mesh.from_pydata([tuple(map(float, p)) for p in points], [], faces)
    mesh.materials.append(m)
    # whichever way around they were drawn, they look out
    b.from_mesh(mesh)
    bmesh.ops.recalc_face_normals(b, faces=b.faces)
    b.to_mesh(mesh)
    b.free()
    o = add(bpy.data.objects.new(name, mesh))
    o.location = (*MIDDLE, 0)
    o.rotation_euler = Euler((math.radians(TILT), 0, 0))
    return o


def by_light(name, dark, middle, light, rough, glow, metallic=0.0):
    """Every face has the color of the light it gets, so they can be told apart when it's small."""
    m = material(name, middle, rough, 0.6)
    b, tree = shader(m), m.node_tree
    where, turned, part, ramp = (tree.nodes.new("ShaderNode" + n) for n in ("NewGeometry", "VectorMath", "MapRange", "ValToRGB"))
    turned.operation = "DOT_PRODUCT"
    turned.inputs[1].default_value = (-0.45, 0.72, 0.53)
    part.inputs[1].default_value, part.inputs[2].default_value = -0.35, 1.0
    colors(ramp, ((0.0, dark), (0.55, middle), (1.0, light)))
    for a, to in ((where.outputs["True Normal"], turned.inputs[0]), (turned.outputs["Value"], part.inputs[0]), (part.outputs[0], ramp.inputs[0]), (ramp.outputs[0], b.inputs["Base Color"]), (ramp.outputs[0], b.inputs["Emission Color"])):
        tree.links.new(a, to)
    b.inputs["Emission Strength"].default_value, b.inputs["Metallic"].default_value = glow, metallic
    b.inputs["Coat Weight"].default_value, b.inputs["Coat Roughness"].default_value = 0.3 if rough < 0.4 else 0.0, 0.05
    return m


def ring(k, z, half=False):
    """The outline of the stone at another size: its corners, or halfway between them."""
    corners = np.array([(0, HIGH), (WIDE, 0), (0, -HIGH), (-WIDE, 0)], float)
    if half:
        corners = (corners + np.roll(corners, -1, 0)) / 2
    return [(x * k, y * k, z) for x, y in corners]


def badge(level):
    """In an empty scene."""
    shine()
    for sun in bpy.data.lights:
        sun.energy *= 0.78  # their colors already say how much light each face gets
    how, rough = LEVELS[level], 0.75 if level in ("none", "iron") else 0.3
    s, f = how["stone"], how["frame"]
    # the stone: a table, with facets down to its edge
    points = ring(1, 0.1) + ring(0.8, 0.85, True) + ring(0.52, 1.15) + [(0, 0, 1.3)]
    faces = []
    for i in range(4):
        j = (i + 1) % 4
        faces += [(i, 4 + i, j), (i, 8 + i, 4 + i), (j, 4 + i, 8 + j), (4 + i, 8 + i, 8 + j), (8 + i, 12, 8 + j)]
    faceted("stone", points, faces, by_light("stone", s["dark"], s["middle"], s["light"], 0.1 if rough < 0.4 else rough, s["glow"]))
    # around it the frame, going up from the outside and down again to the stone
    steps = [(1.36, -0.75), (1.36, 0.15), (1.24, 0.72), (1.12, 0.72), (0.98, 0.1)]
    points = [p for k, z in steps for p in ring(k, z)]
    faces = [(4 * a + i, 4 * (a + 1) + i, 4 * (a + 1) + (i + 1) % 4, 4 * a + (i + 1) % 4) for a in range(len(steps) - 1) for i in range(4)]
    faceted("frame", points, faces, by_light("frame", f["low"], f["middle"], f["top"], rough, 0.06, 0.35))
    b = how.get("blades", f)
    steel = by_light("blades", b["low"], b["middle"], b["top"], rough, 0.1, 0.25)
    for n, (up, turn, long, wide) in enumerate(how.get("side", ())):
        for side in (1, -1):
            a = math.radians(turn)
            blade((side * (WIDE * 1.02 - abs(math.sin(a)) * 0.5), up * 0.55 * (1 if turn > 0 else -1) if turn else 0.0), (side * math.cos(a), math.sin(a)), long, wide, -0.3 - 0.16 * n, steel)
    for n, (turn, long, wide) in enumerate(how.get("top", ())):
        a = math.radians(90 - turn)
        blade((math.cos(a) * 0.4, HIGH * 1.02), (math.cos(a), math.sin(a)), long, wide, -0.2 + 0.1 * n, steel)


def blade(at, way, long, wide, z, m):
    """It starts there and gets narrower that way, with a ridge down its middle."""
    at, way = np.array(at, float), np.array(way, float)
    across = np.array([-way[1], way[0]])
    flat = [at - across * wide * 0.32, at + across * wide * 0.32, at + way * long * 0.34 + across * wide * 0.5, at + way * long, at + way * long * 0.34 - across * wide * 0.5]
    n = len(flat)
    ridge = [(*(at + way * long * 0.02), z + 0.42), (*(at + way * long * 0.36), z + 0.5)]
    points = [(*p, z) for p in flat] + [(*p, z - 0.5) for p in flat] + ridge
    low, high = 2 * n, 2 * n + 1
    faces = [(0, low, 1), (1, low, high, 2), (2, high, 3), (3, high, 4), (4, high, low, 0)]
    faces += [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
    faceted("blade", points, faces, m)
