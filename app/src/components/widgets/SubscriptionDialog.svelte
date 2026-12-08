<script lang="ts">
  import { onMount } from 'svelte';
  import {
    removeSubscription,
    saveSubscription,
    type AppView,
    type Repeat,
    type SubscriptionView,
  } from '../../lib/bridge';
  import { t } from '../../lib/i18n.svelte';
  import { dim, pop } from '../../lib/motion';
  import AppIcon from '../AppIcon.svelte';
  import Glyph from '../Glyph.svelte';

  /** Adds (`entry` null) or edits a subscription: name with an optional app icon, renewal date, repeat. */
  let {
    entry,
    apps,
    onclose,
  }: { entry: SubscriptionView | null; apps: AppView[]; onclose: () => void } = $props();

  const today = () => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  };

  // Seeded once from the entry being edited; the dialog owns the draft afterwards.
  const initial = (() => entry)();
  let name = $state(initial?.name ?? '');
  let appId = $state<string | null>(initial?.app ?? null);
  let date = $state(initial?.next ?? today());
  let repeat = $state<Repeat>(initial?.repeat ?? 'monthly');
  let saving = $state(false);
  let failed = $state(false);
  let nameInput = $state<HTMLInputElement>();

  const app = $derived(apps.find((a) => a.id === appId) ?? null);
  const needle = $derived(name.trim().toLowerCase());
  // App suggestions while typing, so the entry can borrow an installed app's icon.
  const suggestions = $derived(
    appId || needle.length < 2 ? [] : apps.filter((a) => a.name.toLowerCase().includes(needle)).slice(0, 4),
  );
  const valid = $derived(name.trim() !== '' && /^\d{4}-\d{2}-\d{2}$/.test(date));

  function pick(choice: AppView) {
    appId = choice.id;
    if (!name.trim() || choice.name.toLowerCase().includes(needle)) name = choice.name;
    nameInput?.focus();
  }

  async function save() {
    if (!valid || saving) return;
    saving = true;
    try {
      // An untouched date keeps the original anchor, so a 31st stays the 31st in longer months.
      const anchor = initial && date === initial.next ? initial.date : date;
      await saveSubscription({ id: initial?.id ?? '', name, app: appId, date: anchor, repeat });
      onclose();
    } catch {
      failed = true;
      saving = false;
    }
  }

  async function remove() {
    if (!initial) return;
    await removeSubscription(initial.id);
    onclose();
  }

  onMount(() => nameInput?.focus());
</script>

<svelte:window
  onkeydowncapture={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }}
/>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="scrim" transition:dim={{ size: 'fast', ease: 'standard', blur: 3 }} onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="sub-title"
    in:pop={{ size: 'fast', ease: 'enter', start: 0.94 }}
    out:pop={{ size: 'faster', ease: 'exit', start: 0.96 }}
  >
    <form
      onsubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <div class="body">
        <h2 id="sub-title">{t(initial ? 'widgets.subscriptions.editTitle' : 'widgets.subscriptions.addTitle')}</h2>

        <label class="field">
          <span class="label">{t('widgets.subscriptions.name')}</span>
          <span class="input name">
            {#if app}
              <AppIcon kind="app" icon={app.icon} size={16} />
            {:else}
              <Glyph name="calendar" size={16} />
            {/if}
            <input
              bind:this={nameInput}
              bind:value={name}
              type="text"
              autocomplete="off"
              spellcheck="false"
              maxlength="60"
              placeholder={t('widgets.subscriptions.name.placeholder')}
            />
            {#if app}
              <button
                type="button"
                class="clear"
                title={t('widgets.subscriptions.app.clear')}
                aria-label={t('widgets.subscriptions.app.clear')}
                onclick={() => (appId = null)}
              >
                <Glyph name="close" size={14} />
              </button>
            {/if}
          </span>
        </label>
        {#if suggestions.length > 0}
          <div class="suggestions" role="listbox" aria-label={t('widgets.subscriptions.app')}>
            {#each suggestions as choice (choice.id)}
              <button type="button" role="option" aria-selected="false" class="suggestion" onclick={() => pick(choice)}>
                <AppIcon kind="app" icon={choice.icon} size={16} />
                <span>{choice.name}</span>
                <span class="use">{t('widgets.subscriptions.app.use')}</span>
              </button>
            {/each}
          </div>
        {/if}

        <div class="row">
          <label class="field grow">
            <span class="label">{t('widgets.subscriptions.date')}</span>
            <input class="input" type="date" bind:value={date} required />
          </label>
          <div class="field">
            <span class="label" id="sub-repeat">{t('widgets.subscriptions.repeat')}</span>
            <div class="segments" role="radiogroup" aria-labelledby="sub-repeat">
              {#each ['monthly', 'yearly'] as const as option (option)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={repeat === option}
                  class:on={repeat === option}
                  onclick={() => (repeat = option)}
                >
                  {t(`widgets.subscriptions.repeat.${option}`)}
                </button>
              {/each}
            </div>
          </div>
        </div>
        {#if failed}<p class="error" role="alert">{t('widgets.subscriptions.saveFailed')}</p>{/if}
      </div>
      <div class="actions">
        {#if initial}
          <button type="button" class="action danger" title={t('widgets.subscriptions.delete')} aria-label={t('widgets.subscriptions.delete')} onclick={remove}>
            <Glyph name="trash" size={16} />
          </button>
        {/if}
        <button type="button" class="action wide" onclick={onclose}>{t('widgets.subscriptions.cancel')}</button>
        <button type="submit" class="action wide primary" disabled={!valid || saving}>{t('widgets.subscriptions.save')}</button>
      </div>
    </form>
  </div>
</div>

<style>
  .scrim {
    position: absolute;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: var(--zuno-color-scrim);
    backdrop-filter: blur(3px);
    border-radius: var(--zuno-radius-window);
  }
  .dialog {
    width: 360px;
    max-width: calc(100% - 32px);
    margin: 0;
    overflow: hidden;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 6px 18px var(--zuno-color-shadow-popup);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px 20px 16px;
  }
  h2 {
    margin: 0;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .grow {
    flex: 1;
  }
  .label {
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-secondary);
  }
  .input {
    box-sizing: border-box;
    height: 32px;
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-field);
    outline: none;
    transition: box-shadow var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .input:focus-within,
  .input:focus {
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      inset 0 -2px 0 var(--zuno-color-accent),
      var(--zuno-shadow-field);
  }
  .input.name {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--zuno-color-glyph);
  }
  .input.name input {
    flex: 1;
    min-width: 0;
    padding: 0;
    font: inherit;
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    outline: none;
  }
  .input.name input::placeholder {
    color: var(--zuno-color-text-tertiary);
  }
  .clear {
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
  }
  .clear:hover {
    background: var(--zuno-color-subtle-hover);
  }
  .suggestions {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: -6px;
    padding: 4px;
    background: var(--zuno-color-card-subtle);
    border-radius: var(--zuno-radius-control);
    box-shadow: inset 0 0 0 1px var(--zuno-color-card-stroke);
    animation: suggest-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  @keyframes suggest-in {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  .suggestion {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 8px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .suggestion span:first-of-type {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .suggestion .use {
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-accent-glyph);
    opacity: 0;
    transition: opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .suggestion:hover,
  .suggestion:focus-visible {
    outline: none;
    background: var(--zuno-color-subtle-hover);
    transform: translateX(2px);
  }
  .suggestion:hover .use,
  .suggestion:focus-visible .use {
    opacity: 1;
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: 12px;
  }
  .segments {
    display: flex;
    height: 32px;
    box-sizing: border-box;
    padding: 2px;
    background: var(--zuno-color-card-subtle);
    border-radius: var(--zuno-radius-control);
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke-strong);
  }
  .segments button {
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    white-space: nowrap;
    background: none;
    border: 0;
    border-radius: 3px;
    transition:
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .segments button.on {
    color: var(--zuno-color-text-on-accent);
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    box-shadow: 0 0 6px var(--zuno-color-accent-glow);
  }
  .segments button:active {
    transform: scale(0.95);
  }
  .error {
    margin: 0;
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-danger);
  }
  .actions {
    display: flex;
    gap: 8px;
    padding: 16px 20px;
    background: var(--zuno-color-panel);
    box-shadow: inset 0 1px 0 var(--zuno-color-stroke);
  }
  .action {
    flex: none;
    height: 32px;
    min-width: 32px;
    box-sizing: border-box;
    display: grid;
    place-items: center;
    padding: 0 14px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    white-space: nowrap;
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .action.wide {
    flex: 1;
  }
  .action.danger {
    padding: 0;
    color: var(--zuno-color-danger);
  }
  .action:hover:not(:disabled) {
    background: var(--zuno-color-popup);
    transform: translateY(-1px);
  }
  .action:active:not(:disabled) {
    transform: scale(0.95);
  }
  .action.primary {
    color: var(--zuno-color-text-on-accent);
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    box-shadow: none;
  }
  .action.primary:hover:not(:disabled) {
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    filter: brightness(1.06);
  }
  .action:disabled {
    opacity: 0.5;
  }
  .action:focus-visible,
  .segments button:focus-visible,
  .suggestion:focus-visible,
  .clear:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
</style>
