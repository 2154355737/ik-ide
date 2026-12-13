## 0.01.3 · 2026-12-14

- Open local Codex chat from the start page, welcome page, command palette, and context menus for files, selections, Git, terminal output, and Markdown. Add context or prepare drafts to explain, review, fix, or test the selected content.
- Attach multiple context items with individual removal, wrapping, and scrolling. Send all attachments together, preserve existing drafts, and keep context isolated between projects and sessions.
- Restore the Codex panel's visibility, width, and maximized state, and reduce extra spacing below change cards.
- Fix attachment layout, input focus, and setup buttons in small windows. Limit Markdown context by block, validate diff and terminal origins, and load complete terminal history selections.
- Hide web citation markers in Codex replies and improve reply copying.
- ik-ide is independently maintained by Ki and retains the original attribution to Chenyme and DEEIX AI and the GPL-3.0-or-later license.

## 0.01.2 · 2026-12-14

- Fix missing Codex approval cards and question forms when a server request and a history page share an ID. Approvals and questions remain available while older messages load.
- Show separate messages when the Codex CLI exits before connecting or the connection takes more than 20 seconds. Keep the draft for retry, cancel pending session restores and list refreshes, and ignore late replies from a connection that timed out.
- Update contribution, review, and merge rules and add a Simplified Chinese CodeRabbit review configuration.
- ik-ide is independently maintained by Ki and retains the original attribution to Chenyme and DEEIX AI and the GPL-3.0-or-later license.

## 0.01.1 · 2026-12-13

- ik-ide is independently maintained by Ki, preserving Chenyme and DEEIX AI attribution and the GPLv3 license.
- Pass signing secrets explicitly to reusable release workflows.
- Keep the original v0.01 tag unchanged and retry the six-platform packages as a patch release.

## 0.01 · 2026-12-13

- First independent Ik release, maintained by Ki and based on Winc by Chenyme and DEEIX AI.
- The Rust workspace, source files, and CI and release workflows use the Ik name. Builds and updates are independent of the original repository.
- The `ik-ide` command, existing settings and workspace data, and editor, Git, terminal, SSH, and Agent features are unchanged.
