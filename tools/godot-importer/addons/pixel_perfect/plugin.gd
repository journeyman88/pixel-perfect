# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

@tool
extends EditorPlugin
## Adds "Import pixel-perfect manifest..." to Project > Tools.

const Importer := preload("importer.gd")
const MENU_ITEM := "Import pixel-perfect manifest..."

var _file_dialog: EditorFileDialog
var _message: AcceptDialog


func _enter_tree() -> void:
	_file_dialog = EditorFileDialog.new()
	_file_dialog.file_mode = EditorFileDialog.FILE_MODE_OPEN_FILE
	_file_dialog.access = EditorFileDialog.ACCESS_RESOURCES
	_file_dialog.add_filter("*.json", "pixel-perfect manifest")
	_file_dialog.file_selected.connect(_import)
	_message = AcceptDialog.new()
	_message.title = "pixel-perfect"
	# The EditorInterface singleton needs Godot 4.2; this works in every Godot 4.
	var base := get_editor_interface().get_base_control()
	base.add_child(_file_dialog)
	base.add_child(_message)
	add_tool_menu_item(MENU_ITEM, _choose_manifest)


func _exit_tree() -> void:
	remove_tool_menu_item(MENU_ITEM)
	_file_dialog.queue_free()
	_message.queue_free()


func _choose_manifest() -> void:
	_file_dialog.popup_centered_ratio(0.5)


func _import(manifest_path: String) -> void:
	var importer := Importer.new()
	var text := ""
	if importer.run(manifest_path):
		text = "%d files written to %s" % [importer.written.size(), importer.output_path]
	else:
		text = "\n".join(importer.errors)
		push_error("pixel-perfect: " + text)
	get_editor_interface().get_resource_filesystem().scan()
	# Deferred, so that the file dialog is closed by then.
	_show_message.call_deferred(text)


func _show_message(text: String) -> void:
	_message.dialog_text = text
	_message.popup_centered()
