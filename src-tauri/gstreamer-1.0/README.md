# Tauri asset:// GStreamer plugin

`libgsttauriasset.so` is the prebuilt Tauri GStreamer source plugin that lets
WebKitGTK play `asset://` URLs. It is downloaded from:

https://github.com/tauri-apps/tauri-gstreamer-plugin/releases/tag/gst-plugin-tauri-v0.0.2

- File: `libgsttauriasset-x86_64.so` (renamed to `libgsttauriasset.so`)
- Version: `0.0.2-17eb91d+`
- License: MIT / Apache-2.0 (see the license files in this directory)

The application adds this directory to `GST_PLUGIN_PATH` at startup.
