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

## Password storage in the desktop keyring

The optional helper requires `libsecret` (`secret-tool`) and an unlocked Secret Service keyring, such as GNOME Keyring. Install it locally:

```bash
install -Dm755 config/ssh/ssh-keyring-connect ~/.local/bin/ssh-keyring-connect
ssh-keyring-connect example-test
```

Enter the password at the hidden terminal prompt on the first connection. The helper stores it in the keyring under the resolved server hostname, username and port. Subsequent connections retrieve it through OpenSSH's password prompt. The server host key must already be trusted in OpenSSH's known-hosts file.

If the server password changes, run `ssh-keyring-connect --store example-test` to replace the saved password. Verify the setup by reconnecting with `ssh-keyring-connect example-test`.
