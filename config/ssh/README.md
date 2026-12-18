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
