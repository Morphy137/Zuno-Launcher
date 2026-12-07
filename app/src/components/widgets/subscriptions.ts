import { t } from '../../lib/i18n.svelte';

/** "Today", "Tomorrow" or "in N days" for a renewal `days` away. */
export function renewalLabel(days: number): string {
  if (days <= 0) return t('widgets.subscriptions.today');
  if (days === 1) return t('widgets.subscriptions.tomorrow');
  return t('widgets.subscriptions.inDays', { count: days });
}

/** Short rail hint: "3d", or "!" for today. */
export function renewalHint(days: number): string {
  return days <= 0 ? '!' : t('widgets.subscriptions.short', { count: days });
}
