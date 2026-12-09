# Wrong invalid code

Rows of different widths, marked with the code of an unknown character:

<!-- invalid: PP-000015 -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [255, 0, 0] }
sprites:
  - id: s
    _palette: p
    lines: ["rr", "r"]
```

A valid worksheet marked invalid:

<!-- invalid: PP-000011 -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [255, 0, 0] }
sprites:
  - id: s
    _palette: p
    lines: ["rr", "rr"]
```
