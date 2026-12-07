<script lang="ts">
  import { mediaCommand, type MediaView } from '../../lib/bridge';
  import { t } from '../../lib/i18n.svelte';
  import AppIcon from '../AppIcon.svelte';
  import Glyph from '../Glyph.svelte';
  import { artUrl } from './media';

  /** Media widget body: artwork, title, artist and transport controls, or a compact idle row. */
  let { media }: { media: MediaView | null } = $props();
</script>

{#if media}
  <div class="now">
    <span class="art">
      {#if media.art}
        <img src={artUrl(media.art)} alt="" draggable="false" />
      {:else if media.icon}
        <AppIcon kind="app" icon={media.icon} size={28} />
      {:else}
        <Glyph name="music" size={20} />
      {/if}
    </span>
    <span class="text">
      <span class="title" title={media.title}>{media.title}</span>
      <span class="artist" title={media.artist}>{media.artist || t('widgets.media.unknownArtist')}</span>
    </span>
  </div>
  <div class="controls">
    <button
      class="ctl"
      data-nav
      disabled={!media.canPrevious}
      title={t('dock.media.previous')}
      aria-label={t('dock.media.previous')}
      onclick={() => mediaCommand('previous')}
    >
      <Glyph name="previous" size={16} />
    </button>
    <button
      class="ctl main"
      data-nav
      title={t(media.playing ? 'dock.media.pause' : 'dock.media.play')}
      aria-label={t(media.playing ? 'dock.media.pause' : 'dock.media.play')}
      onclick={() => mediaCommand('togglePlayPause')}
    >
      {#key media.playing}
        <span class="swap"><Glyph name={media.playing ? 'pause' : 'playFilled'} size={16} /></span>
      {/key}
    </button>
    <button
      class="ctl"
      data-nav
      disabled={!media.canNext}
      title={t('dock.media.next')}
      aria-label={t('dock.media.next')}
      onclick={() => mediaCommand('next')}
    >
      <Glyph name="next" size={16} />
    </button>
  </div>
{:else}
  <div class="idle">
    <span class="art small"><Glyph name="music" size={16} /></span>
    <span class="idle-text">{t('widgets.media.idle')}</span>
  </div>
{/if}

<style>
  .now {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding-right: 24px;
  }
  .art {
    flex: none;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    overflow: hidden;
    color: var(--zuno-color-glyph);
    background: var(--zuno-color-card-subtle);
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke);
  }
  .art > img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    animation: art-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter);
  }
  @keyframes art-in {
    from {
      opacity: 0;
      transform: scale(0.9);
    }
  }
  .art.small {
    width: 28px;
    height: 28px;
    border-radius: var(--zuno-radius-control);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title,
  .artist,
  .idle-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    font-size: var(--zuno-font-size-caption);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
  }
  .artist,
  .idle-text {
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-secondary);
  }
  .controls {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 12px;
  }
  .ctl {
    width: 30px;
    height: 30px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-glyph);
    background: none;
    border: 0;
    border-radius: 50%;
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .ctl:hover:not(:disabled) {
    background: var(--zuno-color-subtle-hover);
    transform: scale(1.08);
  }
  .ctl:active:not(:disabled) {
    transform: scale(0.88);
  }
  .ctl:disabled {
    color: var(--zuno-color-text-tertiary);
  }
  .ctl.main {
    width: 34px;
    height: 34px;
    color: var(--zuno-color-text-on-accent);
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    box-shadow: 0 0 8px var(--zuno-color-accent-glow);
  }
  .ctl.main:hover {
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
  }
  .swap {
    display: grid;
    animation: swap-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  @keyframes swap-in {
    from {
      opacity: 0;
      transform: scale(0.6) rotate(-20deg);
    }
  }
  .ctl:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .idle {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding-right: 24px;
  }
</style>
