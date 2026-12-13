# Tools

Examples of integration tools: each one shows how a separate program can use
what pixel-perfect writes, starting from the `manifest.json` of a render (see
its [schema](../schema/manifest.schema.json)).

They are not features of pixel-perfect. They are provided as is, with no
guarantee of support: they may change or be removed at any time. Use them as a
starting point for your own tools.

- [`atlas-packer`](atlas-packer/README.md) (Python): packs the images of a render
  into a texture atlas, described in TexturePacker's JSON format.
- [`godot-importer`](godot-importer/README.md) (GDScript): a Godot 4 plugin that
  turns a render into sprite frames and scenes.

The tools used to develop pixel-perfect itself are in
[`dev-tools/`](../dev-tools/).
