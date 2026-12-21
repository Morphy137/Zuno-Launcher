# Agent quota sources

Zuno keeps the newest observation for each agent and window length until the provider's reset time. Missing or expired windows stay unavailable. An observation is a snapshot, so activity on another computer can change the actual balance.

## Codex

Local session events can contain quota snapshots even without token usage. An explicit refresh can also use [Codex App Server](https://developers.openai.com/codex/app-server/) over standard input and output. Zuno looks for a native codex.exe in absolute PATH entries, starts it with the app-server argument and requests account/rateLimits/read after initialization. The client uses its own existing account and can contact OpenAI. Zuno reads only the Codex quota bucket and ends the process after the response or an eight-second timeout. If only a command wrapper is available, local events remain usable.

## Claude Code on Windows

Claude Code can supply five-hour and seven-day windows in its [status line JSON](https://code.claude.com/docs/en/statusline) after the first API response on eligible plans. This integration is optional. Zuno leaves Claude settings untouched.

1. With Node.js available, copy [claude-limits.cjs](../scripts/claude-limits.cjs) to a stable, trusted location such as C:/Tools/Zuno/claude-limits.cjs.
2. Save your existing statusLine setting. In Claude Code user settings, keep its other options and change only the command. If you already have a command, prepend the filter and pipe its output to the existing command. For example, with a previous command of "node C:/Tools/my-status.cjs", use this command value in a shell supporting pipes.

       node "C:/Tools/Zuno/claude-limits.cjs" --passthrough | node C:/Tools/my-status.cjs

   The filter forwards the entire input to your existing renderer. Use --passthrough only in a pipeline to your trusted renderer. For a compound command, keep the original renderer in a script so its shell operators still work as intended.
3. If you have no custom status line and want silent capture, add this property to the existing settings object instead. Adjust the path to the copy you made.

       "statusLine": {
         "type": "command",
         "command": "node \"C:/Tools/Zuno/claude-limits.cjs\""
       }

4. Start a session and wait for a response. When a valid quota is supplied, the helper writes only percentages, reset times and the observation time to %LOCALAPPDATA%\Zuno\claude-limits.json. The helper runs when Claude invokes the command, even when Zuno is closed. No credentials or transcript fields are saved.

To disable capture, restore the previous statusLine setting (or remove the entry you added). Delete the helper copy and the quota file if desired.
