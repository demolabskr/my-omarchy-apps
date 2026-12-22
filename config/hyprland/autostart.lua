-- Use the legacy app restore only when Encore login restoration is unavailable.
o.exec_on_start([[if ! command -v encore >/dev/null || [ ! -x "${XDG_CONFIG_HOME:-$HOME/.config}/omarchy/hooks/post-boot.d/post-boot-restore.sh" ]; then "$HOME/.local/bin/omarchy-restore-open-apps"; fi]])

-- Keep Cliamp available without opening a terminal window.
o.exec_on_start("$HOME/.local/bin/cliamp-dock --background")
