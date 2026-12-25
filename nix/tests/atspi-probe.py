# SPDX-FileCopyrightText: 2026 Sébastien Celles
# SPDX-License-Identifier: MIT

"""Read a ManyUI window over AT-SPI as a screen reader does (the approach of
DiskMap's NixOS accessibility VM test).

Usage, in the user's session bus:
  atspi-probe dump              every node of every frame, as JSON
  atspi-probe has ROLE REGEX    exit 0 if a node matches; print it

ROLE is an AT-SPI role name ("level bar", "image", "panel", ...) or "*";
REGEX is searched in the node's name. Each node gives its role, name,
description, states, attributes, interfaces, extents (screen and window)
and, with the Value interface, its current, minimum and maximum values.
"""

import json
import math
import re
import sys

import pyatspi


def frames():
    desktop = pyatspi.Registry.getDesktop(0)
    for app in desktop:
        if app is None:
            continue
        for child in app:
            if child is not None and child.getRoleName() == "frame":
                yield child


def walk(node, depth=0):
    yield node, depth
    for child in node:
        if child is not None:
            yield from walk(child, depth + 1)


def number(value):
    """JSON keeps no infinity: f64::MIN and MAX are finite, written as is."""
    if isinstance(value, float) and not math.isfinite(value):
        return str(value)
    return value


def describe(node):
    attributes = dict(
        pair.split(":", 1) for pair in (node.getAttributes() or []) if ":" in pair
    )
    entry = {
        "role": node.getRoleName(),
        "name": node.name,
        "description": node.description,
        "states": sorted(pyatspi.stateToString(s) for s in node.getState().getStates()),
        "attributes": attributes,
        "interfaces": sorted(node.get_interfaces()),
        "children": node.childCount,
    }
    try:
        component = node.queryComponent()
        for key, coords in (("screen", pyatspi.DESKTOP_COORDS), ("window", pyatspi.WINDOW_COORDS)):
            e = component.getExtents(coords)
            entry[key] = [e.x, e.y, e.width, e.height]
    except NotImplementedError:
        pass
    try:
        value = node.queryValue()
        entry["value"] = {
            "current": number(value.currentValue),
            "min": number(value.minimumValue),
            "max": number(value.maximumValue),
        }
    except NotImplementedError:
        entry["value"] = None
    return entry


def find(role, pattern):
    regex = re.compile(pattern)
    for frame in frames():
        for node, _ in walk(frame):
            if (role == "*" or node.getRoleName() == role) and regex.search(node.name or ""):
                return node
    return None


def main(argv):
    command = argv[1]
    if command == "dump":
        out = []
        for frame in frames():
            for node, depth in walk(frame):
                entry = describe(node)
                entry["depth"] = depth
                out.append(entry)
        print(json.dumps(out, ensure_ascii=False, indent=1))
        return 0
    if command == "has":
        node = find(argv[2], argv[3])
        if node is None:
            return 1
        print(json.dumps(describe(node), ensure_ascii=False))
        return 0
    sys.exit(f"unknown command {command}")


if __name__ == "__main__":
    sys.exit(main(sys.argv))
