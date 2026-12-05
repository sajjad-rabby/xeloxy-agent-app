# The XELOXY screenshots

Every image in this folder is a capture of the **current** interface, taken
from the release build with the capture tool:

```powershell
node tools/ui-capture/capture.js --port 9222 --out docs/screenshots
```

The tool needs the desktop shell running with the remote debugging port
open. It prints the text of every screen beside the file it wrote, so a
capture can be checked without looking at it.

## The set

| File | What it shows |
| --- | --- |
| `chat-session.png` | A real conversation with a real answer, and the avatar stage beside it. |
| `new-session.png` | The empty composer, the model and workspace chips, and the starter prompts. |
| `dashboard.png` | What is on this machine: conversations, cards, approvals, providers and both engines. |
| `tools-and-mcp.png` | The MCP hub and the connected integrations. |
| `board.png` | The task board. |
| `skills.png` | The skills library. |
| `automations.png` | The schedules. |
| `settings-hub.png` | Settings as a hub of cards, grouped into workspace, global and profile. |
| `settings-engines.png` | Runtime health, the OpenCode sidecar and the in-process Rig engine. |
| `settings-providers.png` | The provider directory and the connected keys. |
| `settings-local-models.png` | Ollama and the local models on this machine. |
| `settings-permissions.png` | The authorized folders and the file access rules. |
| `settings-voice-avatar.png` | Speech, the avatar and the camera. |
| `avatar-panel.png` | The avatar stage on its own. |
| `avatar-collapsed.png` | The stage collapsed to its round tile. |
| `chat-1280x720.png` | The layout at 1280 by 720. |
| `chat-1000x700.png` | The layout at 1000 by 700. |
| `chat-800x600.png` | The layout at 800 by 600. |

The responsive captures are taken with the window resized for real and the
client area measured, so they are the layout at that size rather than an
emulated one.

## Why the old set was removed

The previous set was named `wp-a-*` and `wp-b-*`. It was about 59 MB of
roughly 180 files and it showed the **pre-glass interface**: a flat, near-black
shell. The interface was then rebuilt with the glass design system, and the
old captures no longer showed the product.

Keeping them would have made the repository describe a product that does not
exist. They were replaced by this set, which is smaller, current, and named
for what each screen is rather than for the work package that produced it.

The mapping is direct:

| The old name | The current name |
| --- | --- |
| `wp-b-home.png` | `dashboard.png` |
| `wp-b-new-chat.png` | `new-session.png` |
| `wp-b-shell-session.png` | `chat-session.png` |
| `wp-b-tools-and-mcp.png` | `tools-and-mcp.png` |
| `wp-b-board.png` | `board.png` |
| `wp-b-skills.png` | `skills.png` |
| `wp-b-automations.png` | `automations.png` |
| `wp-b-shell-settings.png` | `settings-hub.png` |
| `wp-b-shell-settings-engines.png` | `settings-engines.png` |
| `wp-b-providers-and-models.png` | `settings-providers.png` |
| `wp-b-local-models.png` | `settings-local-models.png` |
| `wp-b-permissions.png` | `settings-permissions.png` |
| `wp-b-shell-settings-voice.png` | `settings-voice-avatar.png` |
| `wp-b-avatar-panel.png` | `avatar-panel.png` |
| `wp-b-avatar-collapsed.png` | `avatar-collapsed.png` |
| `wp-b-1280x720.png` | `chat-1280x720.png` |
| `wp-b-1000x700.png` | `chat-1000x700.png` |
| `wp-b-800x600.png` | `chat-800x600.png` |

The old set also held captures of states that the current interface no
longer draws as separate screens — the effort menus, the session row menu,
the first-run gate and the error states. The behaviour they evidenced is
still covered by the smoke suite, which asserts it in the running
application rather than in a picture.

## Checking a capture without looking at it

The capture is verified with numbers, not with an eye. Two small tools do
it:

```powershell
# the pixel profile: mean luminance, the near-black share, the teal share,
# the gradient energy and the colour count
python .local/scratch/analyze_png.py --new docs/screenshots

# does a full screen hold the avatar clip?
python .local/scratch/find_avatar.py --screen docs/screenshots/chat-session.png --clip docs/screenshots/avatar-panel.png
```

The glass design has a near-black share of about 0.01 to 0.03, a teal share
above 0.08 and a gradient energy above 3. The pre-glass interface had a
near-black share of about 0.50 and a teal share of about 0.04.
