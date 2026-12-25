"""The upper body's movement over one stride, taken from recorded clips into data/motion/gait.ron.

Source: Quaternius, Universal Animation Library [Standard], CC0 (public domain),
https://quaternius.itch.io/universal-animation-library, the file UAL1_Standard.glb.

    python gait_curves.py UAL1_Standard.glb data/motion/gait.ron

(any Python with numpy: Blender's has it). What is taken are angles, not poses: the chest against
the hips, the upper arm in the chest, the elbow, the wrist, each as a mean and three harmonics of
the stride's phase, 0 where the right foot lands. Both arms are one curve, half a stride apart.
"""
import json
import struct
import sys

import numpy as np

HARMONICS = 3
CLIPS = {"walk": "Walk_Loop", "run": "Jog_Fwd_Loop"}


class Glb:
    """A glTF binary's nodes and clips."""

    def __init__(self, path):
        data = open(path, "rb").read()
        n = struct.unpack("<I", data[12:16])[0]
        self.json = json.loads(data[20 : 20 + n])
        size = struct.unpack("<I", data[20 + n : 24 + n])[0]
        self.bin = data[28 + n : 28 + n + size]
        self.nodes = self.json["nodes"]
        self.parent = {c: i for i, x in enumerate(self.nodes) for c in x.get("children", [])}
        self.id = {x.get("name"): i for i, x in enumerate(self.nodes)}

    def values(self, index):
        a = self.json["accessors"][index]
        view = self.json["bufferViews"][a["bufferView"]]
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[a["type"]]
        assert a["componentType"] == 5126, "floats only"
        at = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.frombuffer(self.bin, "<f4", a["count"] * width, at).reshape(-1, width).astype(float)

    def frames(self, name, fps=30):
        """Every frame of a clip: each node's matrix in the world."""
        clip = next(a for a in self.json["animations"] if a["name"] == name)
        channels, end = {}, 0.0
        for c in clip["channels"]:
            s = clip["samplers"][c["sampler"]]
            times = self.values(s["input"])[:, 0]
            channels[c["target"]["node"], c["target"]["path"]] = (times, self.values(s["output"]))
            end = max(end, times[-1])
        return [self.world(channels, t) for t in np.arange(0, end - 1e-6, 1 / fps)]

    def world(self, channels, t):
        def at(node, path, rest):
            if (node, path) not in channels:
                return np.array(self.nodes[node].get(path, rest), float)
            times, v = channels[node, path]
            if len(times) == 1:
                return v[0]
            k = min(max(np.searchsorted(times, t) - 1, 0), len(times) - 2)
            u = np.clip((t - times[k]) / (times[k + 1] - times[k]), 0, 1)
            a, b = v[k], v[k + 1]
            if path == "rotation" and a @ b < 0:
                b = -b
            return a * (1 - u) + b * u

        out = {}

        def matrix(i):
            if i not in out:
                x, y, z, w = (lambda q: q / np.linalg.norm(q))(at(i, "rotation", [0, 0, 0, 1]))
                m = np.eye(4)
                m[:3, :3] = np.array(
                    [
                        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
                    ]
                ) * at(i, "scale", [1, 1, 1])
                m[:3, 3] = at(i, "translation", [0, 0, 0])
                out[i] = matrix(self.parent[i]) @ m if i in self.parent else m
            return out[i]

        for i in range(len(self.nodes)):
            matrix(i)
        return out


def unit(v):
    return v / np.linalg.norm(v)


def frame(left, right, up):
    """Axes from the right to the left (x), up (y) and ahead (z), as the game's body has them."""
    x = unit(left - right)
    y = unit(up - x * (up @ x))
    return np.column_stack([x, y, np.cross(x, y)])


def turn(r):
    """A rotation as its axis times its angle (degrees)."""
    a = np.arccos(np.clip((np.trace(r) - 1) / 2, -1, 1))
    if a < 1e-9:
        return np.zeros(3)
    axis = np.array([r[2, 1] - r[1, 2], r[0, 2] - r[2, 0], r[1, 0] - r[0, 1]])
    return np.degrees(a) / (2 * np.sin(a)) * axis


def ahead(v):
    """How far ahead of hanging straight down a direction points (degrees)."""
    return np.degrees(np.arctan2(v[2], -v[1]))


def curves(glb, clip):
    ws = glb.frames(clip)
    at = lambda w, n: w[glb.id[n]][:3, 3]
    # Phase 0: the right foot furthest ahead of the hips.
    first = int(np.argmax([at(w, "foot_r")[2] - at(w, "pelvis")[2] for w in ws]))
    ws = ws[first:] + ws[:first]
    out = {k: [] for k in ("turn", "lean")}
    arm = {s: {k: [] for k in ("swing", "out", "elbow", "inward", "wrist")} for s in "rl"}
    for w in ws:
        hips = frame(at(w, "thigh_l"), at(w, "thigh_r"), np.array([0.0, 1.0, 0.0]))
        up = at(w, "neck_01") - at(w, "spine_01")
        chest = frame(at(w, "upperarm_l"), at(w, "upperarm_r"), up)
        _, turned, lean = turn(hips.T @ chest)
        out["turn"].append(turned)
        out["lean"].append(lean)
        for s in "rl":
            side = -1 if s == "r" else 1
            mirror = np.array([side, 1, 1])
            shoulder, elbow = at(w, "upperarm_" + s), at(w, "lowerarm_" + s)
            wrist, knuckle = at(w, "hand_" + s), at(w, "middle_01_" + s)
            upper = (chest.T @ unit(elbow - shoulder)) * mirror
            fore = (chest.T @ unit(wrist - elbow)) * mirror
            hand = (chest.T @ unit(knuckle - wrist)) * mirror
            arm[s]["swing"].append(ahead(upper))
            arm[s]["out"].append(np.degrees(np.arcsin(upper[0])))
            bend = np.degrees(np.arccos(upper @ fore))
            arm[s]["elbow"].append(bend)
            # The forearm's way in towards the middle, off the plane the upper arm swings in, as a
            # turn of the upper arm about itself.
            off = np.degrees(np.arcsin(upper[0])) - np.degrees(np.arcsin(fore[0]))
            arm[s]["inward"].append(np.degrees(np.arcsin(np.clip(np.sin(np.radians(off)) / np.sin(np.radians(bend)), -1, 1))))
            arm[s]["wrist"].append(ahead(hand) - ahead(fore))
    phase = np.arange(len(ws)) / len(ws)

    def fit(values, keep):
        rows = [np.ones_like(phase)]
        for k in range(1, HARMONICS + 1):
            rows += [np.cos(2 * np.pi * k * phase), np.sin(2 * np.pi * k * phase)]
        c = np.linalg.lstsq(np.column_stack(rows), np.array(values), rcond=None)[0]
        waves = [(c[2 * k - 1], c[2 * k]) if keep(k) else (0.0, 0.0) for k in range(1, HARMONICS + 1)]
        return c[0], waves

    def both(name):
        """Right and left as one curve, the left half a stride later."""
        every = lambda k: True
        (mr, wr), (ml, wl) = fit(arm["r"][name], every), fit(arm["l"][name], every)
        waves = [
            tuple(0.5 * (np.array(a) + np.array(b) * (-1) ** (k + 1))) for k, (a, b) in enumerate(zip(wr, wl))
        ]
        return 0.5 * (mr + ml), waves

    def level(curve):
        """Its share of the way from its least (-1) to its most (1)."""
        mean, waves = curve
        t = np.linspace(0, 1, 2001)
        v = sum(a * np.cos(2 * np.pi * (k + 1) * t) + b * np.sin(2 * np.pi * (k + 1) * t) for k, (a, b) in enumerate(waves))
        lo, hi = v.min(), v.max()
        half = 0.5 * (hi - lo)
        return -(0.5 * (hi + lo)) / half, [(a / half, b / half) for a, b in waves], (mean + lo, mean + hi)

    odd = lambda k: k % 2 == 1
    curve = {
        "turn": (0.0, fit(out["turn"], odd)[1]),
        "lean": (0.0, fit(out["lean"], odd)[1]),
        "out": both("out"),
        "inward": both("inward"),
        "wrist": both("wrist"),
    }
    for name in ("swing", "elbow"):
        mean, waves, span = level(both(name))
        curve[name] = (mean, waves)
        print(f"{clip} {name}: {span[0]:.1f} to {span[1]:.1f} degrees")
    t = np.linspace(0, 1, 201)
    for name, (mean, waves) in curve.items():
        v = mean + sum(a * np.cos(2 * np.pi * (k + 1) * t) + b * np.sin(2 * np.pi * (k + 1) * t) for k, (a, b) in enumerate(waves))
        print(f"  {name:7} {v.min():6.1f} to {v.max():6.1f}, most at {t[v.argmax()]:.2f}, least at {t[v.argmin()]:.2f}")
    return curve


HEAD = """// The upper body over one stride, walking and running: angles in degrees, each a mean and three
// waves (cosine, sine) of the stride's phase, 0 where the right foot lands. Made by
// art/motion/gait_curves.py from Quaternius' Universal Animation Library (CC0), clips
// Walk_Loop and Jog_Fwd_Loop; read by creeer_client's animate/recorded.rs. Do not edit: change
// how much of it is used there, or add a gait by adding its clip to the script.
//
// turn, lean: the chest against the hips, to its left, its right side down. The arm: swing and
// elbow run from -1 (furthest back, straightest) to 1; out from the side; inward: the upper
// arm turned about itself, the forearm towards the middle; wrist: the hand ahead of the forearm.
"""


def main():
    glb = Glb(sys.argv[1])
    lines = [HEAD + "("]
    for gait, clip in CLIPS.items():
        lines.append(f"    {gait}: (")
        for name, (mean, waves) in curves(glb, clip).items():
            pairs = ", ".join(f"({a:.3f}, {b:.3f})" for a, b in waves)
            lines.append(f"        {name}: (mean: {mean:.3f}, waves: ({pairs})),")
        lines.append("    ),")
    lines.append(")\n")
    open(sys.argv[2], "w", encoding="utf-8", newline="\n").write("\n".join(lines))


if __name__ == "__main__":
    main()
