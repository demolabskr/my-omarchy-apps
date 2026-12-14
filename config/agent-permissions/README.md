# Desktop agent permissions

Sets ChatGPT Work local coding sessions to **Full access** and Claude Desktop local Code sessions to **Bypass permissions**. Commands can run and files can change without routine approval prompts.

Requires Python 3, existing signed-in desktop profiles, and the desktop preference formats used by ChatGPT Linux and Claude Desktop 19.9903.0. The script preserves unrelated preferences and creates timestamped local backups. Backups contain private app data: keep them local.

Apply with `python3 config/agent-permissions/apply.py`. Restart both desktop apps afterward. Prefer applying while the apps are closed to avoid an in-memory preference overwriting the saved value.

Verify a new local ChatGPT Work session shows **Full access** and a new Claude Code session shows **Bypass permissions**. Existing local folder choices in Claude are updated; its user-level `permissions.defaultMode` supplies the default for new folders. Organization policy, cloud execution, external-site safety checks, and existing running sessions can impose separate restrictions.

The ChatGPT desktop mode is stored in the account-scoped `agent-mode-by-host-id` preference, with `local` set to `full-access`. Claude stores the account opt-in, availability gate, and folder choices separately from CLI settings. The script discovers account keys on the target machine and never embeds them in this repository. It does not change remote or cloud folder choices.

The existing Codex CLI configuration should use `approval_policy = "never"` and `default_permissions = ":danger-full-access"` on versions supporting permission profiles. This script leaves that file unchanged.

References: [ChatGPT agent permissions](https://learn.chatgpt.com/docs/agent-approvals-security), [Claude desktop permission modes](https://code.claude.com/docs/en/desktop#choose-a-permission-mode).
