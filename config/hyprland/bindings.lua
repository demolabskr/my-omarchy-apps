-- Open the file manager in the configured downloads folder.
o.rebind("SUPER + SHIFT + F", "File manager", { launch = [[sh -c 'if [ -d "${OMARCHY_DOWNLOADS_DIR:-$HOME/Downloads}" ]; then exec "$HOME/.local/bin/dolphin-compact" "${OMARCHY_DOWNLOADS_DIR:-$HOME/Downloads}"; fi; exec "$HOME/.local/bin/dolphin-compact"']] })
o.rebind("SUPER + ALT + SHIFT + F", "File manager (cwd)", { launch = [[sh -c 'exec "$HOME/.local/bin/dolphin-compact" "$(omarchy-cmd-terminal-cwd)"']] })

-- Screen recording options.
o.bind("CTRL + ALT + 1", "Screen recording: no audio", "omarchy-capture-screenrecording")
o.bind("CTRL + ALT + 2", "Screen recording: desktop audio", "omarchy-capture-screenrecording --with-desktop-audio")
o.bind("CTRL + ALT + 3", "Screen recording: desktop and microphone audio", "omarchy-capture-screenrecording --with-desktop-audio --with-microphone-audio")
o.bind("CTRL + ALT + 4", "Screen recording: desktop, microphone and webcam", "omarchy-capture-screenrecording-with-webcam")
o.bind("CTRL + ALT + 5", "Screen recording: microphone only", "omarchy-capture-screenrecording --with-microphone-audio")
