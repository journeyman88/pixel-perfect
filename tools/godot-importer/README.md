# godot-importer

An example of how to use the `manifest.json` of a pixel-perfect render in a game
engine: a plugin for Godot 4 that turns the images into sprite frames and
scenes, with the exact durations of the manifest.

Like every tool in this directory, it is provided as is: see the
[README](../README.md).

## Usage

It is written for Godot 4, and was tried with Godot 4.8.

1. Copy `addons/pixel_perfect/` into the `addons/` directory of your project and
   enable the plugin in **Project > Project Settings > Plugins**. To try it out,
   open this directory as a project instead: there it is already enabled.
2. Render into the project with `--single-frames`, so that each frame of an
   animation is an image of its own. For example, from this directory:

   ```sh
   pixel-perfect render ../../examples/animation.yaml -o out --single-frames
   ```

3. Go back to Godot, which imports the images by itself.
4. Choose **Project > Tools > Import pixel-perfect manifest...** and open the
   `manifest.json` of the render.

After rendering again, repeat the last two steps.

## Output

The files are written to `godot/`, next to the manifest:

| Manifest entry | Files |
|---|---|
| `static`, such as `/sprites/hero` | `sprite_hero.tscn`, a scene with a `Sprite2D` |
| `frameCollection`, such as `/flipbooks/walk` | `flipbook_walk.tres`, a `SpriteFrames`, and `flipbook_walk.tscn`, a scene with an `AnimatedSprite2D` that plays it in a loop |

- Names come from the `id`s of the manifest, not from the paths, so they stay
  the same with `--safe-build`. Characters that a file name cannot have become
  `_`. If two names end up the same, nothing is written.
- The scenes use the `Nearest` texture filter, so pixels stay sharp. Their origin
  is the top-left corner, as in the worksheet.
- The frames are in the animation `default`. Godot shows each one for its
  duration divided by the speed of the animation: the plugin picks the speed that
  makes every duration a whole number. Frames of 1/8, 1/8 and 1/4 s become 1, 1
  and 2 at 8 FPS.
- Importing again overwrites these files. Do not edit them: use them in scenes
  of your own.

## Limits

- An animation written as a single file (`kind` `animation`) is an error: render
  again with `--single-frames`.
- Only the fields the plugin uses are checked, because Godot has no JSON Schema
  validator.
- Files of resources that are no longer in the manifest are not deleted.
- Each animation has a `SpriteFrames` of its own: the manifest does not say which
  ones belong to the same character.
