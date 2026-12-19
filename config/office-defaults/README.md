# LibreOffice file associations

Install LibreOffice with `omarchy pkg add libreoffice-fresh` if Calc and Writer are not available. Set the four Microsoft Office file formats to open in the corresponding LibreOffice application:

```bash
xdg-mime default libreoffice-calc.desktop \
  application/vnd.ms-excel \
  application/vnd.openxmlformats-officedocument.spreadsheetml.sheet
xdg-mime default libreoffice-writer.desktop \
  application/msword \
  application/vnd.openxmlformats-officedocument.wordprocessingml.document
```

When using Dolphin, refresh its application cache with `kbuildsycoca6 --noincremental`. Verify each association with `xdg-mime query default <mime-type>`.
