#!/usr/bin/env bash
set -euo pipefail

desktop_id=XnView.desktop
types=(
  image/png image/jpeg image/gif image/webp image/bmp image/tiff
  image/svg+xml image/x-icon image/x-tga image/x-portable-pixmap
  image/x-portable-graymap image/x-portable-bitmap image/x-xbitmap
  image/x-xpixmap image/heif image/heic image/avif image/jxl image/vnd.adobe.photoshop
)

if ! command -v xnviewmp >/dev/null; then
  echo 'Install xnviewmp before setting the default image viewer.' >&2
  exit 1
fi

# Register XnView for formats missing from its desktop entry as well.
for mime_type in "${types[@]}"; do
  gio mime "$mime_type" "$desktop_id" >/dev/null
done
