# CLAUDE.md

All agent instructions live in AGENTS.md, imported below, so every agent
tool reads the same rules.

@AGENTS.md

## Claude Code notes

- Check the TUI with the tmux recipe in AGENTS.md (private `-L nhtest`
  socket). Never run `tmux kill-server` or touch other tmux sessions.
- After each step, tell the owner in plain language: what changed, the test
  count, coverage and complexity results from `scripts/check.sh`, and what
  you saw when you ran the game.
