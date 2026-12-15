#!/usr/bin/env python3

# Copyright 2026 Mark Alan Boykin
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# SPDX-License-Identifier: MPL-2.0

"""Contracts may not import their hosts. Host crates may not depend on ports.
The toolkit's own checks now run in Cambium's scripts/check_port_boundaries.py.
The Graphshell application's checks run in Turnstone.
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tomllib
from functools import cache
from urllib.parse import urlsplit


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


def project(url: str | None) -> str:
    source = urlsplit((url or "").removeprefix("git+"))
    path = source.path.rstrip("/").removesuffix(".git")
    return f"{source.hostname}{path}".lower() if source.hostname else ""


@cache
def workspace_project(checkout: pathlib.Path) -> str:
    manifest = checkout / "Cargo.toml"
    if not manifest.is_file():
        return ""
    with manifest.open("rb") as file:
        workspace = tomllib.load(file).get("workspace", {})
    return project(workspace.get("package", {}).get("repository"))


def check_contracts(packages: list[dict]) -> None:
    # Evaluate the contract workspace separately. The host is allowed to
    # consume Cambium; the contracts beneath both are not.
    for package in packages:
        source = package["source"]
        if source and not source.startswith("git+"):
            continue
        manifest = pathlib.Path(package["manifest_path"]).resolve()
        owner = project(source or package.get("repository"))
        checkout = next((p for p in manifest.parents if (p / ".git").exists()), None)
        if not source:
            # Path aliases need not inherit repository metadata. A source
            # archive may have no .git marker; use its workspace root then.
            for directory in manifest.parents:
                workspace = workspace_project(directory)
                if workspace:
                    owner = workspace
                    checkout = checkout or directory
                    break
                if directory == checkout:
                    break
        if owner == "github.com/merely-made/cambium":
            fail(f"Graphshell contracts pull in Cambium: {manifest}")
        if is_beneath(manifest, ROOT) or (
            owner == "github.com/merely-made/graphshell"
            and (not checkout or not is_beneath(manifest, checkout / "crates"))
        ):
            fail(f"Graphshell contracts pull in a non-contract: {manifest}")


def main() -> None:
    contracts = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--all-features"],
        cwd=ROOT.parent,
    )
    check_contracts(json.loads(contracts)["packages"])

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

    print("Graphshell contract and host port boundaries passed")


if __name__ == "__main__":
    main()
