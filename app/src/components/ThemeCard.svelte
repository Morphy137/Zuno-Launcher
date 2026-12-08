<script lang="ts">
  import type { ThemeOption } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import Glyph from './Glyph.svelte';

  // Settings › Personalization: a selectable card with a miniature Zuno window drawn in the
  // theme's own colors. Adaptive shows its light and dark palettes side by side. User themes have
  // a menu (duplicate, export, delete).
  let {
    option,
    selected,
    onselect,
    onmenu,
  }: {
    option: ThemeOption;
    selected: boolean;
    onselect: () => void;
    onmenu?: (event: MouseEvent | KeyboardEvent, anchor: HTMLElement) => void;
  } = $props();

  const name = $derived(option.name ?? t(`theme.${option.id}`));
  const desc = $derived(
    option.name ? t('theme.user.desc', { base: t(`theme.${option.base ?? 'frost'}`) }) : t(`theme.${option.id}.desc`),
  );

  const style = (vars: [string, string][]) => vars.map(([k, v]) => `${k}: ${v}`).join('; ');
  const palettes = $derived(option.dark ? [option.light, option.dark] : [option.light]);
</script>

{#snippet mini(vars: [string, string][])}
  <span class="mini" style={style(vars)}>
    <span class="win">
      <span class="main">
        <span class="search"></span>
        <span class="tiles">
          <span class="tile lit"><span class="dot"></span></span>
          <span class="tile"><span class="dot"></span></span>
          <span class="tile"><span class="dot"></span></span>
        </span>
        <span class="line"></span>
        <span class="line short"></span>
      </span>
      <span class="side">
        <span class="widget"><span class="bar"></span></span>
        <span class="widget"></span>
      </span>
    </span>
  </span>
{/snippet}

<div class="wrap">
  <button
    class="card"
    class:selected
    role="radio"
    aria-checked={selected}
    data-nav
    onclick={onselect}
    oncontextmenu={(e) => {
      if (!onmenu) return;
      e.preventDefault();
      onmenu(e, e.currentTarget);
    }}
    title={desc}
  >
    <span class="preview" class:split={palettes.length > 1}>
      {#each palettes as vars, i (i)}
        {@render mini(vars)}
      {/each}
    </span>
    <span class="label">
      <span class="radio" aria-hidden="true"></span>
      <span class="text">
        <span class="name">{name}</span>
        <span class="desc">{desc}</span>
      </span>
    </span>
  </button>
  {#if onmenu}
    <button
      class="more"
      data-nav
      aria-haspopup="menu"
      title={t('settings.theme.menu')}
      aria-label={t('settings.theme.menu')}
      onclick={(e) => onmenu(e, e.currentTarget)}
    >
      <Glyph name="more" size={16} />
    </button>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    display: grid;
  }
  .more {
    position: absolute;
    right: 8px;
    bottom: 9px;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-glyph-muted);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .more:hover {
    background: var(--zuno-color-subtle-hover);
  }
  .more:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .card {
    position: relative;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 8px 9px;
    font: inherit;
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    border: 0;
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-setting-card);
    transition:
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .card:hover {
    transform: translateY(-3px);
  }
  .card:active {
    transform: scale(0.97);
  }
  .card.selected {
    box-shadow:
      inset 0 0 0 2px var(--zuno-color-accent),
      0 0 0 2px var(--zuno-color-accent-glow),
      var(--zuno-shadow-setting-card);
  }
  .card:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 2px;
  }

  .preview {
    position: relative;
    height: 80px;
    display: flex;
    overflow: hidden;
    border-radius: var(--zuno-radius-control);
  }
  .mini {
    flex: 1;
    min-width: 0;
    display: flex;
    padding: 10px 12px 0;
    background: linear-gradient(160deg, var(--preview-accent), var(--preview-mark-end));
  }
  .split .mini:first-child {
    padding-right: 0;
  }
  .split .mini:last-child {
    padding-left: 0;
  }
  .win {
    flex: 1;
    min-width: 0;
    display: flex;
    overflow: hidden;
    background: linear-gradient(var(--preview-surface-top), var(--preview-surface));
    border-radius: 6px 6px 0 0;
    box-shadow:
      inset 0 0 0 1px var(--preview-window-stroke),
      inset 0 1px 0 var(--preview-highlight);
  }
  .split .mini:first-child .win {
    border-radius: 6px 0 0 0;
  }
  .split .mini:last-child .win {
    border-radius: 0 6px 0 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px 9px 0;
  }
  .search {
    height: 10px;
    border-radius: 3px;
    background: var(--preview-card-top);
    box-shadow: inset 0 0 0 1px var(--preview-stroke);
  }
  .tiles {
    display: flex;
    gap: 4px;
  }
  .tile {
    flex: 1;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 3px;
  }
  .tile.lit {
    background: linear-gradient(var(--preview-card-top), var(--preview-card-bottom));
    box-shadow:
      inset 0 0 0 1px var(--preview-card-stroke),
      inset 0 1px 0 var(--preview-highlight);
  }
  .dot {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    background: linear-gradient(var(--preview-mark-start), var(--preview-mark-end));
  }
  .line {
    height: 4px;
    width: 70%;
    border-radius: 2px;
    background: var(--preview-text-primary);
    opacity: 0.55;
  }
  .line.short {
    width: 40%;
    background: var(--preview-text-tertiary);
  }
  .side {
    flex: none;
    width: 34%;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px 7px 0;
    background: var(--preview-panel);
    box-shadow: inset 1px 0 0 var(--preview-stroke);
  }
  .split .side {
    display: none;
  }
  .widget {
    height: 18px;
    display: flex;
    align-items: flex-end;
    padding: 0 5px 5px;
    border-radius: 3px;
    background: linear-gradient(var(--preview-card-top), var(--preview-card-bottom));
    box-shadow: inset 0 0 0 1px var(--preview-card-stroke);
  }
  .bar {
    width: 60%;
    height: 3px;
    border-radius: 2px;
    background: var(--preview-accent);
  }

  .label {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 4px;
  }
  .radio {
    flex: none;
    width: 16px;
    height: 16px;
    box-sizing: border-box;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--zuno-color-toggle-off-knob);
    transition: box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .selected .radio {
    box-shadow:
      inset 0 0 0 5px var(--zuno-color-accent),
      0 0 3px var(--zuno-color-accent-glow);
  }
  .text {
    min-width: 0;
    padding-right: 28px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .name {
    font-size: var(--zuno-font-size-control);
    line-height: 18px;
  }
  .selected .name {
    font-weight: var(--zuno-font-weight-semibold);
  }
  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--zuno-font-size-small);
    line-height: 15px;
    color: var(--zuno-color-text-secondary);
  }
</style>
