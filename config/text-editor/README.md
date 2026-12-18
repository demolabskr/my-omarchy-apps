# TXT file association

Install Mousepad with `omarchy pkg add mousepad` if needed, then set it as the default application for plain text files:

```bash
xdg-mime default org.xfce.mousepad.desktop text/plain
gsettings set org.xfce.mousepad.preferences.window opening-mode window
```

The opening mode creates a window for newly opened files, so an existing Mousepad window on another workspace does not receive the file as a background tab.

When using Dolphin, refresh the KDE application cache with `kbuildsycoca6 --noincremental`.

Verify that `xdg-mime query default text/plain` returns `org.xfce.mousepad.desktop` and `gsettings get org.xfce.mousepad.preferences.window opening-mode` returns `'window'`, then open a `.txt` file from the file manager.
