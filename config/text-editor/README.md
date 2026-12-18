# TXT file association

Install Mousepad with `omarchy pkg add mousepad` if needed, then set it as the default application for plain text files:

```bash
xdg-mime default org.xfce.mousepad.desktop text/plain
```

When using Dolphin, refresh the KDE application cache with `kbuildsycoca6 --noincremental`.

Verify that `xdg-mime query default text/plain` returns `org.xfce.mousepad.desktop`, then open a `.txt` file from the file manager.
