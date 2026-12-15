# Copyright 2026 Mark Alan Boykin
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
# SPDX-License-Identifier: MPL-2.0

"""Regression tests for the all-feature contract graph."""

from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from check_port_boundaries import ROOT, check_contracts


class ContractTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.checkout = Path(temp.name).resolve() / "renamed"
        self.checkout.mkdir()
        (self.checkout / ".git").touch()  # Also covers a linked worktree.

    def reject(self, package, reason):
        message = StringIO()
        with redirect_stderr(message), self.assertRaises(SystemExit):
            check_contracts([package])
        self.assertIn(reason, message.getvalue())

    def test_only_the_top_level_crates_are_contracts(self):
        source = "git+https://github.com/merely-made/graphshell.git?branch=main#123"
        check_contracts([dict(source=source, manifest_path=self.checkout / "crates/hest/Cargo.toml")])
        self.reject(dict(source=source, manifest_path=self.checkout / "host/crates/mod/Cargo.toml"),
                    "non-contract")
        self.reject(dict(source=None, manifest_path=ROOT / "ports/product/Cargo.toml"),
                    "non-contract")

    def test_cambium_git_and_aliased_path_without_package_repository(self):
        url = "https://github.com/merely-made/cambium"
        manifest = self.checkout / "crates/cambium/alias/Cargo.toml"
        self.reject(dict(source=f"git+{url}.git?branch=main#123", manifest_path=manifest),
                    "pull in Cambium")
        (self.checkout / "Cargo.toml").write_text(
            f'[workspace.package]\nrepository = "{url}"\n', encoding="utf-8"
        )
        self.reject(dict(source=None, manifest_path=manifest), "pull in Cambium")

    def test_unrelated_host_path_is_allowed(self):
        check_contracts([dict(source=None, manifest_path=self.checkout / "host/crates/lib/Cargo.toml")])


if __name__ == "__main__":
    unittest.main()
