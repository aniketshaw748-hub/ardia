# T3 Threads

[T3 Code](https://github.com/pingdotgg/t3code) threads in Ardia's sidebar: which one is working, which one needs you, and a
click opens the chat as a tab. Pages an agent has open sit under its thread. Windows only.

This is the source as I run it, so setting it up takes some hand work. It has three parts:

| Part | What it does |
| --- | --- |
| `src/`, `plugin.json` | The plugin: the threads in the sidebar, the Settle button, the agents' pages |
| `helpers/gate/` | A small server on `127.0.0.1:47824` that shows T3's chat pages inside Ardia |
| `helpers/agent/` | An MCP server that gives each T3 agent its own tabs in Ardia, and never touches yours |

`helpers/standby/` keeps T3's own server running while the T3 app is closed.

## Set it up

1. Copy this folder (without `helpers/`) to `%LOCALAPPDATA%\Ardia\Plugins\t3-threads` and allow the plugin in Ardia's settings.
2. Make a T3 token with the scopes `orchestration:read` and `orchestration:operate` (`t3 auth session issue`) and save it as
   `%LOCALAPPDATA%\ardia-t3\token`. Keep that file to yourself: whoever has it can read and write your threads.
3. In `helpers/gate`: `python -m venv .venv`, then `.venv\Scripts\pip install -r requirements.txt`.
4. Put a T3 Code web build (the folder with its `index.html`) in `helpers/chat`, or point `GATE_BUILD` at one. My own build
   isn't included.
5. Run `helpers/install_tasks.ps1`. It adds two hidden Windows tasks, `Ardia T3 chat` and `Ardia T3 standby`.
6. For the agents' tabs, add `helpers/agent/ardia_mcp.py` to T3 Code as an MCP server.

The server only answers pages it served itself, on this computer, and signs in with a key it makes on first start.
