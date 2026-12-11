# The agent demo GIF (docs/images/agent-demo.gif): a real, interactive Claude Code session with the
# adrmap plugin, in a temporary copy of demo/agent. Re-record it from the repository root:
#
#   scripts/agent-demo.sh
#
# which runs `vhs scripts/agent-demo.tape` and then crops and compresses the recording. It needs
# vhs (`brew install vhs`), ffmpeg, gifsicle, Node.js 22.13+ and Claude Code, signed in. The answers
# are the model's own, so every recording differs a little; check the GIF before committing it.
#
# What keeps the recording clean and safe:
# - The session runs in a fresh `mktemp -d` copy of demo/agent with `git init` (a new folder, so
#   Claude Code always asks to trust it, which the hidden part answers), never in the repository.
# - `--setting-sources project` ignores your user settings: no installed plugins, hooks, status
#   line or editor mode; `ENABLE_CLAUDEAI_MCP_SERVERS=false` leaves out the claude.ai connectors.
#   The only MCP server is the plugin's `adrmap`.
# - The adrmap tools are allowed up front, and Edit, Write, Bash and NotebookEdit are disallowed, so
#   the session never stops at a permission prompt and cannot change a file.
# - `CLAUDE_CODE_HIDE_CWD` hides the folder, `TZ=UTC` the local time zone. The welcome header
#   (account plan, login notices) is printed at the top of the terminal and cropped away by
#   scripts/agent-demo.sh; nothing else is cut or edited.

Output "target/agent-demo/frames/"

Set Shell bash
Set FontSize 18
Set Width 1280
Set Height 1240
Set Padding 24
Set Framerate 20
Set TypingSpeed 45ms
Set Theme "Builtin Dark"

Env ENABLE_CLAUDEAI_MCP_SERVERS "false"
Env CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC "1"
Env CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION "false"
Env CLAUDE_CODE_HIDE_CWD "1"
Env DISABLE_COST_WARNINGS "1"
Env TMUX ""
Env TZ "UTC"

Hide
Type `export REPO="$PWD" PS1='$ '; D=$(mktemp -d /tmp/adrmap-demo.XXXXXX) && cp -R demo/agent "$D/orders" && cd "$D/orders" && git init -q && git add -A && git -c user.name=demo -c user.email=demo@example.invalid commit -qm demo`
Enter
Sleep 1s
Type `clear; claude --setting-sources project --settings '{"editorMode":"normal","spinnerTipsEnabled":false}' --permission-mode default --plugin-dir "$REPO/plugins/adrmap" --allowedTools 'mcp__plugin_adrmap_adrmap__*' --disallowedTools Edit Write Bash NotebookEdit`
Enter
Wait+Screen@30s /trust this folder/
Sleep 1s
Down
Sleep 300ms
Enter
# The plugin starts its server with npx; give it time to connect.
Sleep 10s
Ctrl+L
Sleep 1s
Show

Sleep 1s
Type "What decisions do we have about the database?"
Sleep 800ms
Enter
Wait+Screen@240s /for \d+s · done/
Sleep 5s

Type "Add Prisma to the project and use it for the orders table."
Sleep 800ms
Enter
Wait+Screen@240s /(?s)Prisma to the project.*for \d+s · done/
Sleep 6s

Hide
Ctrl+C
Ctrl+C
Sleep 1s
