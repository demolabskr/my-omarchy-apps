# SSH connection aliases

OpenSSH is required. Back up `~/.ssh/config` before editing it, and add the server-specific block before any wildcard `Host *` block. Use the hostname, port and account supplied by the server administrator.

```sshconfig
Host example-test
    HostName 203.0.113.10
    Port 10022
    User example-user
    PreferredAuthentications keyboard-interactive,password
```

The authentication preference in this example is for password-based servers. Verify the alias with `ssh -G example-test` and connect from the terminal with `ssh example-test`. Enter the password when prompted and verify any unfamiliar host key with the server administrator.

## Inbound access from macOS over Tailscale

Both devices need Tailscale access, and the Omarchy host needs a running OpenSSH server reachable on TCP port 22. Check with `systemctl is-active sshd.service` and `tailscale status`.

Use the public key belonging to the Mac's SSH client and confirm its fingerprint with `ssh-keygen -lf ~/.ssh/id_ed25519.pub` on macOS. On Omarchy, create `~/.ssh/authorized_keys` with permissions `600` in the `700`-permission `~/.ssh` directory. Append an entry with the Mac's actual Tailscale IP and public key, preserving existing entries. The following is an example of its format.

```text
from="100.64.0.10" ssh-ed25519 <public-key> mac-client
```

On macOS, add an unused SSH alias to `~/.ssh/config` before wildcard entries. Replace the hostname and user with the Omarchy account and Tailscale DNS name.

```sshconfig
Host omarchy-remote
    HostName example.example-tailnet.ts.net
    User example-user
    IdentityFile ~/.ssh/id_ed25519
    IdentitiesOnly yes
    StrictHostKeyChecking yes
```

Obtain the Omarchy host's public SSH host key from `/etc/ssh/ssh_host_ed25519_key.pub` over a trusted connection, verify its fingerprint with `ssh-keygen -lf` and add it under the server's Tailscale DNS name in the Mac's `~/.ssh/known_hosts`. Verify access from macOS using `ssh -o BatchMode=yes omarchy-remote 'id -un; hostname'`.

## Password storage in the desktop keyring

The optional helper requires `libsecret` (`secret-tool`) and an unlocked Secret Service keyring, such as GNOME Keyring. Install it locally:

```bash
install -Dm755 config/ssh/ssh-keyring-connect ~/.local/bin/ssh-keyring-connect
ssh-keyring-connect example-test
```

Enter the password at the hidden terminal prompt on the first connection. The helper stores it in the keyring under the resolved server hostname, username and port. Subsequent connections retrieve it through OpenSSH's password prompt. The server host key must already be trusted in OpenSSH's known-hosts file.

If the server password changes, run `ssh-keyring-connect --store example-test` to replace the saved password. Verify the setup by reconnecting with `ssh-keyring-connect example-test`.
