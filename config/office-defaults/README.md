# LibreOffice file associations

Install LibreOffice with `omarchy pkg add libreoffice-fresh` if Calc, Writer, or Impress are not available. Open CSV files in Calc and Microsoft Office files in the corresponding LibreOffice application.

```bash
xdg-mime default libreoffice-calc.desktop text/csv
xdg-mime default libreoffice-calc.desktop \
  application/vnd.ms-excel \
  application/vnd.openxmlformats-officedocument.spreadsheetml.sheet
xdg-mime default libreoffice-writer.desktop \
  application/msword \
  application/vnd.openxmlformats-officedocument.wordprocessingml.document
xdg-mime default libreoffice-impress.desktop \
  application/vnd.ms-powerpoint \
  application/vnd.openxmlformats-officedocument.presentationml.presentation
```

When using Dolphin, refresh its application cache with `kbuildsycoca6 --noincremental`. Verify each association with `xdg-mime query default <mime-type>`.
For CSV files, `xdg-mime query default text/csv` should print `libreoffice-calc.desktop`.
