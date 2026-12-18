# WireGuard split routing

Requires NetworkManager (`nmcli`) with WireGuard support and an exported WireGuard configuration file. Import the configuration locally and protect the file because it contains a private key.

Use the connection name from the imported profile and the VPN destination networks provided by the administrator. Before importing a new profile, restrict `AllowedIPs` in a private copy of the export to those destinations and remove its `DNS` field if present. NetworkManager may activate a newly imported profile immediately. The address below is an example from a documentation-only range.

```bash
nmcli connection import type wireguard file /path/to/profile.conf
profile=profile
nmcli connection modify "$profile" \
    connection.autoconnect no \
    wireguard.peer-routes no \
    wireguard.ip4-auto-default-route no \
    wireguard.ip6-auto-default-route no \
    ipv4.never-default yes ipv6.never-default yes \
    ipv4.ignore-auto-dns yes ipv6.ignore-auto-dns yes \
    ipv4.routes '203.0.113.10/32' ipv4.dns '' ipv6.dns ''
if nmcli -g GENERAL.STATE connection show "$profile" | grep -qx activated; then
    nmcli connection down "$profile"
fi
```

Add each VPN destination to `ipv4.routes` as needed. Manual connection and disconnection use `nmcli connection up "$profile"` and `nmcli connection down "$profile"`.

For a website that must be reached through the VPN, resolve its hostname with `getent ahostsv4 app.example.com` and confirm each required IP address with the VPN administrator. Add those addresses to the existing routes, for example:

```bash
nmcli connection modify "$profile" +ipv4.routes '203.0.113.20/32'
nmcli connection up "$profile"
ip route get 203.0.113.20
```

Verify HTTPS access with `curl -I https://app.example.com/`, using the actual hostname. If TLS verification reports an expired certificate, check the system clock and the server's certificate validity. If the website's DNS addresses change, update the VPN routes accordingly.

After connecting manually, verify that `ip route get 1.1.1.1` uses the normal Ethernet or Wi-Fi interface and `ip route get 203.0.113.10` uses the WireGuard interface. Verify `connection.autoconnect` is `no` with `nmcli -g connection.autoconnect connection show "$profile"`.

The real profile, private keys, endpoint and destination addresses must be kept in the local NetworkManager configuration.

## App launcher

Install the native Omarchy menu and application icon:

```bash
install -Dm755 config/wireguard/wireguard-menu ~/.local/bin/wireguard-menu
install -Dm644 config/wireguard/wireguard.desktop ~/.local/share/applications/wireguard.desktop
omarchy dock pin wireguard
```

Search for WireGuard in the app launcher (Super+Space). The menu lists only WireGuard profiles and displays their connection status. Select a profile to connect or disconnect it. Validate the desktop entry with `desktop-file-validate ~/.local/share/applications/wireguard.desktop`.

## System tray connection indicator

Requires `python-dbus`, `python-gobject`, and `libnm`. Install and start the user service:

```bash
install -Dm755 config/wireguard/wireguard-tray ~/.local/bin/wireguard-tray
install -Dm644 config/wireguard/wireguard-tray.service ~/.config/systemd/user/wireguard-tray.service
systemctl --user daemon-reload
systemctl --user enable --now wireguard-tray.service
```

The service listens for NetworkManager connection-state changes and registers a system tray lock icon when at least one WireGuard interface is activated. Click the icon to open the WireGuard connection menu. The icon disappears when the last WireGuard connection is deactivated. The service does not initiate a VPN connection or modify routing.

Check service status with `systemctl --user is-active wireguard-tray.service`. Disable the indicator with `systemctl --user disable --now wireguard-tray.service`.
