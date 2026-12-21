// Optional Claude Code statusLine filter. Only quota numbers reach the local cache.
const fs = require('node:fs');
const path = require('node:path');

const input = fs.readFileSync(0);
if (process.argv.includes('--passthrough')) process.stdout.write(input);

function capture() {
  const base = process.env.LOCALAPPDATA;
  if (!base || !path.isAbsolute(base)) return;
  const limits = JSON.parse(input.toString('utf8')).rate_limits;
  if (!limits) return;
  const observedAt = Math.floor(Date.now() / 1000);
  const rate_limits = {};
  for (const key of ['five_hour', 'seven_day']) {
    const { used_percentage, resets_at } = limits[key] ?? {};
    if (Number.isFinite(used_percentage) && used_percentage >= 0 && used_percentage <= 100 &&
        Number.isSafeInteger(resets_at) && resets_at > observedAt) {
      rate_limits[key] = { used_percentage, resets_at };
    }
  }
  if (Object.keys(rate_limits).length === 0) return;

  const dir = path.join(base, 'Zuno');
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, 'claude-limits.json');
  const tmp = file + '.' + process.pid + '.tmp';
  try {
    fs.writeFileSync(tmp, JSON.stringify({ observedAt, rate_limits }));
    fs.renameSync(tmp, file);
  } finally {
    fs.rmSync(tmp, { force: true });
  }
}

try {
  capture();
} catch {
  // An unavailable cache must not break the user's status line.
}
