# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

"""Reads and validates the manifest of a render."""

import json
import shutil
import subprocess
from importlib import resources
from pathlib import Path
from typing import Any

from jsonschema import Draft202012Validator

from . import PackError

# A copy of schema/manifest.schema.json, for when pixel-perfect is not installed.
BUNDLED_SCHEMA = resources.files(__package__) / "manifest.schema.json"


def schema() -> dict[str, Any]:
    """Returns the manifest schema of the installed pixel-perfect.

    Without a `pixel-perfect` in the PATH, or if it cannot print the schema (for
    example because it is too old), returns the bundled copy.
    """
    if program := shutil.which("pixel-perfect"):
        try:
            result = subprocess.run(
                [program, "schema", "manifest"],
                capture_output=True,
                check=True,
                timeout=10,
            )
            return json.loads(result.stdout)
        except (OSError, subprocess.SubprocessError, ValueError):
            pass
    return json.loads(BUNDLED_SCHEMA.read_text(encoding="utf-8"))


def load(path: Path) -> dict[str, Any]:
    """Returns the manifest at `path`, checked to be one that can be packed."""
    try:
        manifest = json.loads(path.read_text(encoding="utf-8"))
    except OSError as e:
        raise PackError(f"{path}: {e.strerror}") from e
    except ValueError as e:
        raise PackError(f"{path}: not valid JSON: {e}") from e

    validator = Draft202012Validator(schema())
    problems = [
        f"{path}: {e.json_path}: {e.message}" for e in validator.iter_errors(manifest)
    ]
    if problems:
        raise PackError("\n".join(problems))

    animations = [f["id"] for f in manifest["files"] if f["kind"] == "animation"]
    if animations:
        raise PackError(
            f"{path}: animations written as a single file cannot be packed: "
            f"{', '.join(animations)}; render again with --single-frames"
        )
    return manifest
