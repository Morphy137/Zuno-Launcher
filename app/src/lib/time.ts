import { t } from './i18n.svelte';

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "10 min ago" / "Yesterday" in the UI language, from Unix seconds. */
export function relativeTime(unixSeconds: number, now = Date.now() / 1000): string {
  const elapsed = Math.max(0, now - unixSeconds);
  if (elapsed < MINUTE) return t('time.now');
  if (elapsed < HOUR) return t('time.minutes', { count: Math.floor(elapsed / MINUTE) });
  if (elapsed < DAY) return t('time.hours', { count: Math.floor(elapsed / HOUR) });
  if (elapsed < 2 * DAY) return t('time.yesterday');
  return t('time.days', { count: Math.floor(elapsed / DAY) });
}
