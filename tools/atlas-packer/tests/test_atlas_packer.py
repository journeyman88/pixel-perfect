# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

"""Tests on the golden renders of pixel-perfect, so no build is needed."""

import json
import shutil
import subprocess
from itertools import combinations
from pathlib import Path

import pytest
from PIL import Image

from atlas_packer import manifest
from atlas_packer.atlas import milliseconds
from atlas_packer.cli import main

REPOSITORY = Path(__file__).parents[3]
GOLDEN = REPOSITORY / "tests" / "golden"


@pytest.fixture(autouse=True)
def pixel_perfect_not_installed(monkeypatch):
    """The tests do not depend on the pixel-perfect of the machine, if any."""
    monkeypatch.setattr(shutil, "which", lambda _: None)


def run(source: Path, output: Path, *options: str) -> tuple[Image.Image, dict]:
    assert main([str(source), "-o", str(output), *options]) == 0
    description = json.loads((output / "atlas.json").read_text(encoding="utf-8"))
    with Image.open(output / "atlas.png") as image:
        return image.convert("RGBA"), description


def write_manifest(directory: Path, files: list[dict]) -> Path:
    path = directory / "manifest.json"
    path.write_text(json.dumps({"options": {}, "files": files}), encoding="utf-8")
    return path


def static(name: str, path: str, width: int = 1, height: int = 1) -> dict:
    return {
        "id": name,
        "kind": "static",
        "path": path,
        "width": width,
        "height": height,
    }


def install(monkeypatch, outcome: bytes | Exception) -> list[list[str]]:
    """Simulates an installed pixel-perfect; returns the commands it receives."""
    commands = []

    def fake_run(command, **_):
        commands.append(command)
        if isinstance(outcome, Exception):
            raise outcome
        return subprocess.CompletedProcess(command, 0, stdout=outcome)

    monkeypatch.setattr(shutil, "which", lambda name: f"/bin/{name}")
    monkeypatch.setattr(subprocess, "run", fake_run)
    return commands


def test_schema_comes_from_the_installed_pixel_perfect(monkeypatch):
    commands = install(monkeypatch, b'{"title": "installed"}')
    assert manifest.schema() == {"title": "installed"}
    assert commands == [["/bin/pixel-perfect", "schema", "manifest"]]


@pytest.mark.parametrize(
    "outcome",
    [
        subprocess.CalledProcessError(2, "pixel-perfect"),
        subprocess.TimeoutExpired("pixel-perfect", 10),
        PermissionError(),
        b"not JSON",
    ],
)
def test_bundled_schema_if_pixel_perfect_cannot_print_it(outcome, monkeypatch):
    install(monkeypatch, outcome)
    assert manifest.schema() == json.loads(manifest.BUNDLED_SCHEMA.read_bytes())


def test_bundled_schema_if_pixel_perfect_is_not_installed():
    assert manifest.schema() == json.loads(manifest.BUNDLED_SCHEMA.read_bytes())


def test_bundled_schema_is_the_one_of_the_repository():
    original = REPOSITORY / "schema" / "manifest.schema.json"
    assert manifest.BUNDLED_SCHEMA.read_bytes() == original.read_bytes()


@pytest.mark.parametrize(
    "golden", ["animation-frames", "animation-frames-webp", "scene"]
)
def test_every_image_is_in_the_atlas_unchanged(golden, tmp_path):
    source = GOLDEN / golden / "manifest.json"
    atlas, description = run(source, tmp_path)

    expected = {}
    for entry in json.loads(source.read_text(encoding="utf-8"))["files"]:
        if entry["kind"] == "static":
            expected[entry["id"]] = entry["path"]
        else:
            names = [f"{entry['id']}/{f['index']}" for f in entry["frames"]]
            assert description["animations"][entry["id"]] == names
            expected |= zip(names, (f["path"] for f in entry["frames"]), strict=True)

    assert description["frames"].keys() == expected.keys()
    for name, path in expected.items():
        r = description["frames"][name]["frame"]
        packed = atlas.crop((r["x"], r["y"], r["x"] + r["w"], r["y"] + r["h"]))
        with Image.open(source.parent / path) as image:
            original = image.convert("RGBA")
        assert packed.size == original.size
        assert packed.tobytes() == original.tobytes(), name


@pytest.mark.parametrize(
    "options, padding", [([], 2), (["--padding", "0"], 0), (["--padding", "7"], 7)]
)
def test_padding_separates_the_images_but_not_the_border(options, padding, tmp_path):
    source = GOLDEN / "animation-frames" / "manifest.json"
    atlas, description = run(source, tmp_path, *options)
    rects = [f["frame"] for f in description["frames"].values()]
    gaps = []
    for a, b in combinations(rects, 2):
        dx = max(a["x"] - (b["x"] + b["w"]), b["x"] - (a["x"] + a["w"]))
        dy = max(a["y"] - (b["y"] + b["h"]), b["y"] - (a["y"] + a["h"]))
        gaps.append(max(dx, dy))
    assert min(gaps) == padding
    assert min(r["x"] for r in rects) == min(r["y"] for r in rects) == 0
    size = (max(r["x"] + r["w"] for r in rects), max(r["y"] + r["h"] for r in rects))
    assert atlas.size == size
    assert description["meta"]["size"] == {"w": size[0], "h": size[1]}


def test_frames_have_the_texturepacker_fields(tmp_path):
    source = GOLDEN / "animation-frames" / "manifest.json"
    _, description = run(source, tmp_path)
    lamp = description["frames"]["/panels/lamp"]
    assert lamp == {
        "frame": {"x": lamp["frame"]["x"], "y": lamp["frame"]["y"], "w": 4, "h": 4},
        "rotated": False,
        "trimmed": False,
        "spriteSourceSize": {"x": 0, "y": 0, "w": 4, "h": 4},
        "sourceSize": {"w": 4, "h": 4},
    }
    sparkle = description["animations"]["/flipbooks/sparkle"]
    assert [description["frames"][f]["duration"] for f in sparkle] == [125, 125, 250]


def test_rounded_durations_keep_the_length_of_the_loop():
    frames = [{"duration": {"num": 1, "den": 60}}] * 60
    durations = milliseconds(frames)
    assert sum(durations) == 1000
    assert set(durations) == {16, 17}


def test_same_input_gives_the_same_files(tmp_path):
    source = GOLDEN / "animation-frames" / "manifest.json"
    run(source, tmp_path / "a")
    run(source, tmp_path / "b")
    for name in ("atlas.png", "atlas.json"):
        first, second = ((tmp_path / d / name).read_bytes() for d in "ab")
        assert first == second


def fails(source: Path, directory: Path, capsys) -> str:
    """Runs the packer, which must fail without writing; returns the error."""
    output = directory / "atlas"
    assert main([str(source), "-o", str(output)]) == 1
    assert not output.exists()
    return capsys.readouterr().err


def test_animation_in_a_single_file_is_an_error(tmp_path, capsys):
    error = fails(GOLDEN / "animation" / "manifest.json", tmp_path, capsys)
    assert "/flipbooks/sparkle" in error
    assert "--single-frames" in error


def test_invalid_manifest_is_an_error(tmp_path, capsys):
    source = write_manifest(tmp_path, [{"id": "/sprites/a", "kind": "static"}])
    assert "$.files[0]: 'path' is a required property" in fails(
        source, tmp_path, capsys
    )
    source.write_text("{", encoding="utf-8")
    assert "not valid JSON" in fails(source, tmp_path, capsys)
    source.unlink()
    assert "manifest.json" in fails(source, tmp_path, capsys)


def test_image_problems_are_errors(tmp_path, capsys):
    source = write_manifest(tmp_path, [static("/sprites/a", "a.png")])
    assert "a.png: cannot read the image" in fails(source, tmp_path, capsys)
    Image.new("RGBA", (2, 3)).save(tmp_path / "a.png")
    assert "is 2x3, but the manifest says 1x1" in fails(source, tmp_path, capsys)


def test_nothing_to_pack_is_an_error(tmp_path, capsys):
    assert "no images" in fails(write_manifest(tmp_path, []), tmp_path, capsys)


def test_names_that_collide_are_an_error(tmp_path, capsys):
    Image.new("RGBA", (1, 1)).save(tmp_path / "a.png")
    second = {"num": 1, "den": 1}
    animated = {
        "id": "/flipbooks/a",
        "kind": "frameCollection",
        "width": 1,
        "height": 1,
        "frames": [{"index": 0, "path": "a.png", "duration": second}],
        "loop": second,
    }
    # A static flipbook may be called "a/0", like the first frame of "a".
    source = write_manifest(tmp_path, [animated, static("/flipbooks/a/0", "a.png")])
    assert "/flipbooks/a/0" in fails(source, tmp_path, capsys)


@pytest.mark.parametrize("value", ["-1", "1.5", "x"])
def test_invalid_padding_is_a_usage_error(value, tmp_path):
    with pytest.raises(SystemExit) as e:
        main(
            [str(tmp_path / "manifest.json"), "-o", str(tmp_path), f"--padding={value}"]
        )
    assert e.value.code == 2
