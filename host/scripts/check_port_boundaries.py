#!/usr/bin/env python3

# Copyright 2026 Mark Alan Boykin
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# SPDX-License-Identifier: MPL-2.0

"""Host crates may not depend on ports, including in dev-dependencies.
The toolkit's own checks now run in Cambium's scripts/check_port_boundaries.py.
The Graphshell application's checks run in Turnstone.
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys


ROOT = pathlib.Path(__file__).resolve().parents[1]
CRATES = (ROOT / "crates").resolve()
PORTS = (ROOT / "ports").resolve()


def fail(message: str) -> None:
    print(f"port boundary failed: {message}", file=sys.stderr)
    raise SystemExit(1)


def is_beneath(path: pathlib.Path, parent: pathlib.Path) -> bool:
    try:
        path.resolve().relative_to(parent)
    except ValueError:
        return False
    return True


def main() -> None:
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=ROOT,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if result.returncode != 0:
        fail(f"cargo metadata failed:\n{result.stderr}")

    packages = json.loads(result.stdout)["packages"]
    for package in packages:
        manifest = pathlib.Path(package["manifest_path"]).resolve()
        if not is_beneath(manifest, CRATES):
            continue
        for dependency in package["dependencies"]:
            path = dependency.get("path")
            if path is None or not is_beneath(pathlib.Path(path), PORTS):
                continue
            # Every kind, dev-dependencies included: an example or test that
            # mounts a product surface lives with that product (Mark, 2026-10-26).
            fail(
                f"{manifest.relative_to(ROOT)} depends on port package "
                f"{dependency['name']} at {pathlib.Path(path).relative_to(ROOT)}"
            )

    print("Host port dependency boundary passed")


if __name__ == "__main__":
    main()
