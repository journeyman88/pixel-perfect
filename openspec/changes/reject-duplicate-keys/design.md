## Context

`input::parse` turns each format into a `serde_json::Value`, and everything
after it (schema, model, engine rules) sees only that value. An object there
holds one value per key, so a repeated key has to be found before or during
the conversion:

| Format | Same key twice | Keys that become equal in the data model |
|---|---|---|
| JSON | last value kept, silently | cannot happen |
| YAML | syntax error from the parser | last value kept, silently (`0` and `"0"`) |
| TOML | syntax error from the parser | cannot happen |

`import` loads the original worksheet with the same function before editing it.

## Goals / Non-Goals

**Goals:**
- No value written in a worksheet is dropped silently.
- Every repeated key is reported in one run.

**Non-Goals:**
- Changing the errors of the YAML and TOML parsers for a repeated key.
- Uniqueness of `id` and `char`: already checked (`PP-00000C`, `PP-000010`).
- Repeated keys in `manifest.json`, which the engine writes itself.
- An option to accept repeated keys.

## Decisions

### 1. A conversion error with its own code
The new code is `PP-000044`, `conversion/duplicate-key`. JSON allows repeated
keys in its grammar (RFC 8259 only says that names SHOULD be unique), so the
file does parse. What fails is the conversion to a data model with one value
per key, as for the other `conversion` codes. The YAML case is the same
problem and gets the same code.

Alternative: report JSON as `PP-000003` (`syntax/json`), closer to what YAML
and TOML do. Rejected: the file is valid JSON, the fix is different from that
of a syntax error, and the YAML case would still need a code.

### 2. The location is the pointer of the key
The pointer names the object and the key, for example `/sprites` or
`/sprites/3/_palette`, and the message is
`key "sprites" is defined more than once in this object`. A key repeated three
times in one object gives one error.

Alternative: the line and column of the second key, as for syntax errors.
`serde_json` gives a position only to an error that stops parsing, so just the
first repeated key would be reported. Finding all the positions would need a
scanner of our own.

### 3. JSON: a second read that only looks at keys
`parse_json` keeps its call to `serde_json::from_str`. When it succeeds, a
second read of the same text with a small serde visitor follows the pointer,
remembers the keys of each object and records the repeated ones; it builds no
values. Syntax errors, numbers and the resulting value therefore stay as they
are today.

Alternative: one visitor that builds the `Value` and checks the keys. It saves
a read, but takes over the conversion of numbers from `serde_json`, for a file
that takes far less time to parse than to render.

### 4. YAML: check on insertion
`yaml_to_json` already converts each key to a string. Before inserting it, it
checks whether the object has it, and records the error if so.

### 5. A repeated key stops loading before the schema
Like the other conversion errors, it is returned by `input::parse`, so the
schema is not checked: one of the values is missing from the data, and the
errors found there could be misleading. In YAML, repeated keys are reported
together with the other conversion errors.

## Risks / Trade-offs

- [Worksheets that loaded before are now rejected] → Intended: part of their
  content was being ignored. The message names the key to fix.
- [Under a repeated list, a pointer such as `/sprites/0/id` can refer to either
  copy] → The repeated list is reported too, and fixing it removes the
  ambiguity.
- [The same mistake has different codes in JSON and in YAML or TOML] → The
  parsers stop at the first repeated key and do not say which kind of error it
  is, other than in their text. The skill's `references/diagnostics.md` covers
  both.
