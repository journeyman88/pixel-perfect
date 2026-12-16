## MODIFIED Requirements

### Requirement: Export selection
The engine SHALL render the resources listed in `exports`, or, when `exports` is
absent, every resource of every collection except palettes.

Only the root worksheet's `exports` SHALL count; the `exports` of imported
files SHALL be ignored. The resources of the worksheet SHALL be its own and
those it imports (see the worksheet-imports capability): an imported resource
SHALL be exported when `exports` is absent, MAY be listed in `exports` or
named by `--id`, and SHALL be written exactly as a local resource with the
same id and content. Resources of imported files that the worksheet does not
import SHALL never be rendered, nor named by `--id`.

With one or more `--id <pointer>` options, the engine SHALL instead render
exactly the resources they name, ignoring `exports`, as if the worksheet's
`exports` listed those pointers: what is written and how SHALL be the same as
for that `exports` list. A pointer SHALL have the form `/<collection>/<id>`,
with `<collection>` one of `sprites`, `flipbooks`, `panels`, `timelines`,
`scenes` and `sequences` and a non-empty `<id>` (everything after the second
`/`, as in `exports`); any other form SHALL be a usage error (exit code 2). A
pointer given more than once SHALL count once. A pointer that names no
resource of the worksheet SHALL be reported as `PP-00003E`
(`export/unknown-id`), with the pointer in the message, and the render SHALL
fail before writing anything (exit code 1). The files of resources not
selected SHALL be left untouched, and `manifest.json` SHALL list only the
selected resources.

With `--format png`,
sprites, static panels and static scenes SHALL be written as PNG, and
flipbooks, timelines, sequences and animated panels and scenes (see the
composition capability) SHALL be written as APNG (see the apng-export
capability), with the `.png` extension and the same output paths, even when the
animation has a single frame. With `--format webp`, the same resources SHALL be
written as static and animated WebP respectively (see the webp-export
capability), with the `.webp` extension and the same output paths. With
`--single-frames`, the animated resources SHALL instead be written as frame
collections (see the single-frame-export capability), and the static ones SHALL
be written as without the flag.

#### Scenario: Explicit exports
- **WHEN** `exports` is `["/sprites/hero"]` and the worksheet also defines sprite `coin`
- **THEN** only `sprites/hero.png` is written

#### Scenario: Implicit exports
- **WHEN** `exports` is absent and the worksheet defines two sprites, a static panel and a flipbook
- **THEN** both sprites and the panel are written as PNG, the flipbook is written as APNG, and no notice is printed

#### Scenario: Selection on the command line
- **WHEN** `pixel-perfect render art.yaml -o out --id /sprites/dog --id /sprites/eagle` runs on a worksheet with sprites `dog`, `eagle` and `cat`
- **THEN** only `out/sprites/dog.png` and `out/sprites/eagle.png` are written, `manifest.json` lists exactly `/sprites/dog` and `/sprites/eagle`, and the exit code is 0

#### Scenario: Selection overrides exports
- **WHEN** `exports` is `["/sprites/hero"]` and the worksheet is rendered with `--id /sprites/coin`
- **THEN** only `sprites/coin.png` is written

#### Scenario: Other files untouched by a selection
- **WHEN** a worksheet with sprites `hero` and `coin` is rendered, then rendered again with `--id /sprites/coin`
- **THEN** `sprites/hero.png` keeps its content and modification time

#### Scenario: Unknown pointer
- **WHEN** the worksheet is rendered with `--id /sprites/dragon` and defines no sprite `dragon`
- **THEN** a `PP-00003E` (`export/unknown-id`) error names `/sprites/dragon`, no file is written, and the exit code is 1

#### Scenario: Malformed pointer
- **WHEN** the worksheet is rendered with `--id sprites/hero` or `--id /palettes/main`
- **THEN** a usage error is printed and the exit code is 2

#### Scenario: Id containing a slash
- **WHEN** sprite `ui/button` is rendered with `--id /sprites/ui/button --safe-build`
- **THEN** only that sprite is written, and the manifest maps `/sprites/ui/button` to its hashed file

#### Scenario: Static panel and scene
- **WHEN** `exports` is `["/panels/stage", "/scenes/night"]` and both are static
- **THEN** `panels/stage.png` and `scenes/night.png` are written with the panel and scene sizes

#### Scenario: Animated resources
- **WHEN** `exports` contains `/flipbooks/spin`, `/timelines/walk` and `/scenes/night`, and `night` has a `_timeline` layer
- **THEN** `flipbooks/spin.png`, `timelines/walk.png` and `scenes/night.png` are written as APNG with the flipbook, panel and scene sizes

#### Scenario: Animated resources as WebP
- **WHEN** the same exports are rendered with `--format webp`
- **THEN** `flipbooks/spin.webp`, `timelines/walk.webp` and `scenes/night.webp` are written as animated WebP, and a static panel would be written as a static WebP

#### Scenario: Animated resources as single frames
- **WHEN** the same exports are rendered with `--single-frames`
- **THEN** `flipbooks/spin/`, `timelines/walk/` and `scenes/night/` each contain one PNG per frame, and none of them is an APNG

#### Scenario: Implicit export of a sequence
- **WHEN** `exports` is absent and the worksheet defines scene `night` and sequence `flicker` over it
- **THEN** `scenes/night.png` and `sequences/flicker.png` are both written, the sequence as APNG

#### Scenario: Implicit export of imported resources
- **WHEN** `exports` is absent, the worksheet defines sprite `owl` and imports `/sprites/moon` and `/palettes/night`
- **THEN** `sprites/owl.png` and `sprites/moon.png` are written, and nothing is written for the palette

#### Scenario: Non-imported resources not exported
- **WHEN** `exports` is absent and the worksheet imports only `/sprites/moon` from a file that also defines sprite `sun`
- **THEN** `sprites/sun.png` is not written

#### Scenario: Exports of an imported file ignored
- **WHEN** the root worksheet has `exports: ["/sprites/owl"]` and an imported file has `exports: ["/sprites/moon"]`
- **THEN** only `sprites/owl.png` is written

#### Scenario: Selecting an imported resource
- **WHEN** the worksheet imports `/scenes/night` and is rendered with `--id /scenes/night`
- **THEN** only `scenes/night.png` is written

#### Scenario: Same pixels as a local copy
- **WHEN** a sprite is rendered once imported and once copied into the worksheet with the same id
- **THEN** both renders write byte-identical image files and an identical `manifest.json`
