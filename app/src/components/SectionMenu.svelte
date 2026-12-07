<script lang="ts">
  import { onMount } from 'svelte';
  import { setSection, type HubConfig, type SectionId } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import { pop } from '../lib/motion';
  import Glyph from './Glyph.svelte';

  let {
    config,
    onclose,
    oncreate,
  }: {
    config: HubConfig;
    onclose: () => void;
    oncreate: (what: 'set' | 'folder' | 'script') => void;
  } = $props();

  const sections: { id: SectionId; label: string }[] = [
    { id: 'pinned', label: 'section.pinned' },
    { id: 'runningSets', label: 'section.runningSets' },
    { id: 'recent', label: 'section.recent' },
    { id: 'widgets', label: 'widgets.title' },
    { id: 'allApps', label: 'sections.allAppsAz' },
  ];

  let menu: HTMLDivElement;

  const items = () => [...menu.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];

  // Focus lands on the menu itself so no row looks hovered; the first arrow key enters the rows.
  onMount(() => menu.focus());

  function onkeydown(e: KeyboardEvent) {
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const next = at < 0 ? (step > 0 ? 0 : all.length - 1) : (at + step + all.length) % all.length;
    all[next].focus();
  }
</script>

<svelte:window
  onpointerdown={(e) => !menu.contains(e.target as Node) && onclose()}
  onkeydowncapture={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
    }
  }}
/>

<div
  class="menu"
  role="menu"
  aria-label={t('editSections.title')}
  tabindex="-1"
  bind:this={menu}
  {onkeydown}
  in:pop={{ size: 'fast', ease: 'bounce', start: 0.94 }}
  out:pop={{ size: 'faster', ease: 'exit', start: 0.96 }}
>
  <div class="heading">{t('editSections.title')}</div>
  {#each sections as { id, label } (id)}
    <button
      class="row"
      role="menuitemcheckbox"
      aria-checked={config[id].visible}
      onclick={() => setSection(id, { visible: !config[id].visible })}
    >
      {#if config[id].visible}<span class="check"><Glyph name="check" size={14} /></span>{:else}<span class="blank"></span>{/if}
      <span>{t(label)}</span>
    </button>
  {/each}
  <div class="rule"></div>
  <button class="row" role="menuitem" disabled title={t('sections.reorder.soon')}>
    <Glyph name="edit" size={14} />
    <span>{t('sections.reorder')}</span>
  </button>
  <div class="rule"></div>
  <button class="row" role="menuitem" onclick={() => oncreate('set')}>
    <Glyph name="plus" size={14} /><span>{t('header.more.newSet')}</span>
  </button>
  <button class="row" role="menuitem" onclick={() => oncreate('folder')}>
    <Glyph name="folder" size={14} /><span>{t('header.more.addFolder')}</span>
  </button>
  <button class="row" role="menuitem" onclick={() => oncreate('script')}>
    <Glyph name="script" size={14} /><span>{t('header.more.addScript')}</span>
  </button>
</div>

<style>
  .menu {
    outline: 0;
    position: absolute;
    top: 64px;
    right: 16px;
    z-index: 15;
    box-sizing: border-box;
    width: 230px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 8px 24px var(--zuno-color-shadow-menu);
    transform-origin: top right;
  }
  .heading {
    padding: 6px 10px;
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-tertiary);
  }
  .row {
    height: 32px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .row:hover:not(:disabled),
  .row:focus-visible {
    outline: 0;
    background: var(--zuno-color-subtle);
    transform: translateX(2px);
  }
  .row:active:not(:disabled) {
    transform: scale(0.97);
  }
  .row:disabled {
    opacity: 0.45;
  }
  .check {
    display: grid;
    color: var(--zuno-color-accent);
  }
  .blank {
    flex: none;
    width: 14px;
    height: 14px;
  }
  .rule {
    height: 1px;
    background: var(--zuno-color-stroke);
  }
</style>
