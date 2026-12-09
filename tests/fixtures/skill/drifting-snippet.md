# Drifting snippet

A sprite without `id`: the schema requires one.

```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [255, 0, 0] }
sprites:
  - _palette: p
    lines: ["r"]
```

A fragment is not validated, even if it is not a worksheet:

<!-- fragment -->
```yaml
lines: ["r"]
```
