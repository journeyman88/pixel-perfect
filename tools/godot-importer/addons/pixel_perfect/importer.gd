# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

@tool
extends RefCounted
## Turns the images listed in the manifest of a render into Godot resources.
##
## A static image becomes a scene with a Sprite2D. A frameCollection becomes a
## SpriteFrames and a scene with an AnimatedSprite2D that plays it.

## Directory of the generated files, next to the manifest.
const OUTPUT_DIRECTORY := "godot"

## What the names of the generated files start with, by collection.
const TYPES := {
	"sprites": "sprite",
	"flipbooks": "flipbook",
	"panels": "panel",
	"timelines": "timeline",
	"scenes": "scene",
	"sequences": "sequence",
}

## Why the last run failed.
var errors: PackedStringArray = []
## Paths of the files the last run wrote.
var written: PackedStringArray = []
## Where the last run wrote them.
var output_path := ""


## Imports the manifest at `manifest_path`, a `res://` path. Returns false, with
## the reasons in `errors`, if it failed. Every problem of the manifest and of
## its images is found before anything is written.
func run(manifest_path: String) -> bool:
	errors.clear()
	written.clear()
	var root := manifest_path.get_base_dir()
	output_path = root.path_join(OUTPUT_DIRECTORY)

	var entries := _read_entries(manifest_path)
	if not errors.is_empty():
		return false
	var names := _file_names(entries)
	# For each entry, its images: one if static, otherwise one per frame.
	var textures: Array[Array] = []
	for entry in entries:
		textures.append(_load_textures(entry, root))
	if not errors.is_empty():
		return false

	var error := DirAccess.make_dir_recursive_absolute(output_path)
	if error != OK:
		errors.append("%s: %s" % [output_path, error_string(error)])
		return false
	for i in entries.size():
		if entries[i]["kind"] == "static":
			_write_static(names[i], textures[i][0])
		else:
			_write_animation(names[i], entries[i]["frames"], textures[i])
	return errors.is_empty()


## Returns the `files` of the manifest, after checking the fields used here.
## Godot has no JSON Schema validator: this is not a full validation.
func _read_entries(manifest_path: String) -> Array:
	var text := FileAccess.get_file_as_string(manifest_path)
	if text.is_empty():
		errors.append("%s: cannot be read, or is empty" % manifest_path)
		return []
	var json := JSON.new()
	if json.parse(text) != OK:
		# Godot counts the lines from 0.
		var line := json.get_error_line() + 1
		errors.append("%s:%d: %s" % [manifest_path, line, json.get_error_message()])
		return []
	var manifest: Variant = json.data
	if not (manifest is Dictionary) or not (manifest.get("files") is Array):
		errors.append("%s: not a pixel-perfect manifest" % manifest_path)
		return []

	var entries: Array = manifest["files"]
	var animations: PackedStringArray = []
	for i in entries.size():
		if not _is_valid_entry(entries[i]):
			errors.append("%s: files[%d] is not valid" % [manifest_path, i])
		elif entries[i]["kind"] == "animation":
			animations.append(entries[i]["id"])
	if not animations.is_empty():
		errors.append(
			(
				"Render again with --single-frames: animations written as a single file "
				+ "cannot be imported (%s)" % ", ".join(animations)
			)
		)
	return entries


func _is_valid_entry(entry: Variant) -> bool:
	if not (entry is Dictionary) or not (entry.get("id") is String):
		return false
	# "/flipbooks/walk" gives ["", "flipbooks", "walk"].
	var parts: PackedStringArray = entry["id"].split("/", true, 2)
	if parts.size() != 3 or not parts[0].is_empty() or not TYPES.has(parts[1]):
		return false
	match entry.get("kind"):
		"static":
			return entry.get("path") is String
		"animation":
			return true
		"frameCollection":
			var frames: Variant = entry.get("frames")
			return frames is Array and not frames.is_empty() and frames.all(_is_valid_frame)
	return false


func _is_valid_frame(frame: Variant) -> bool:
	if not (frame is Dictionary) or not (frame.get("path") is String):
		return false
	var duration: Variant = frame.get("duration")
	return (
		duration is Dictionary
		and _is_positive(duration.get("num"))
		and _is_positive(duration.get("den"))
	)


func _is_positive(value: Variant) -> bool:
	return (value is float or value is int) and value >= 1


## Returns a file name, without extension, for each entry: "/flipbooks/walk"
## gives "flipbook_walk". They come from the ids, not from the paths, so they
## stay the same with --safe-build.
func _file_names(entries: Array) -> PackedStringArray:
	var names: PackedStringArray = []
	var ids := {}
	for entry in entries:
		var id: String = entry["id"]
		var parts := id.split("/", true, 2)
		var name := "%s_%s" % [TYPES[parts[1]], parts[2].validate_filename()]
		# Some file systems ignore the case.
		var key := name.to_lower()
		if ids.has(key):
			errors.append("%s and %s would both be written as %s" % [ids[key], id, name])
		ids[key] = id
		names.append(name)
	return names


func _load_textures(entry: Dictionary, root: String) -> Array:
	var paths := []
	if entry["kind"] == "static":
		paths.append(entry["path"])
	else:
		for frame in entry["frames"]:
			paths.append(frame["path"])
	var textures := []
	for path in paths:
		var full_path := root.path_join(path)
		var texture: Texture2D = null
		if ResourceLoader.exists(full_path):
			texture = load(full_path) as Texture2D
		if texture == null:
			errors.append("%s: missing, or not imported by Godot as a texture" % full_path)
		textures.append(texture)
	return textures


func _write_static(name: String, texture: Texture2D) -> void:
	var sprite := Sprite2D.new()
	sprite.texture = texture
	sprite.centered = false
	_write_scene(name, sprite)


func _write_animation(name: String, frames: Array, textures: Array) -> void:
	var sprite_frames := _sprite_frames(frames, textures)
	if not _save(sprite_frames, name + ".tres"):
		return
	var sprite := AnimatedSprite2D.new()
	sprite.sprite_frames = sprite_frames
	sprite.autoplay = "default"
	sprite.centered = false
	_write_scene(name, sprite)


## Godot shows a frame for `duration / speed` seconds. The speed is chosen so
## that every duration is a whole number, as small as possible: frames of 1/8,
## 1/8 and 1/4 s give a speed of 8 FPS and durations 1, 1 and 2.
func _sprite_frames(frames: Array, textures: Array) -> SpriteFrames:
	# The unit is the greatest common divisor of the durations. They are
	# fractions in lowest terms, so it is gcd(numerators) / lcm(denominators).
	var unit_num := 0
	var unit_den := 1
	for frame in frames:
		var den := int(frame["duration"]["den"])
		unit_num = _gcd(unit_num, int(frame["duration"]["num"]))
		@warning_ignore("integer_division")
		unit_den = unit_den / _gcd(unit_den, den) * den

	# A new SpriteFrames already has an empty animation called "default".
	var sprite_frames := SpriteFrames.new()
	sprite_frames.set_animation_speed("default", float(unit_den) / unit_num)
	sprite_frames.set_animation_loop("default", true)
	for i in frames.size():
		var num := int(frames[i]["duration"]["num"])
		var den := int(frames[i]["duration"]["den"])
		@warning_ignore("integer_division")
		var units := (num / unit_num) * (unit_den / den)
		sprite_frames.add_frame("default", textures[i], units)
	return sprite_frames


func _gcd(a: int, b: int) -> int:
	while b != 0:
		var rest := a % b
		a = b
		b = rest
	return a


func _write_scene(name: String, node: Node2D) -> void:
	node.name = name
	node.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	var scene := PackedScene.new()
	var error := scene.pack(node)
	node.free()
	if error != OK:
		errors.append("%s: %s" % [name, error_string(error)])
		return
	_save(scene, name + ".tscn")


func _save(resource: Resource, file_name: String) -> bool:
	var path := output_path.path_join(file_name)
	# Scenes then refer to the file, and loading it again gives the new version.
	resource.take_over_path(path)
	var error := ResourceSaver.save(resource, path)
	if error != OK:
		errors.append("%s: %s" % [path, error_string(error)])
		return false
	written.append(path)
	return true
