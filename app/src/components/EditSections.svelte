<script lang="ts">
  import { setSection, type HubConfig, type SectionId } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import Popover from './Popover.svelte';

  let { config, onclose }: { config: HubConfig; onclose: () => void } = $props();

  const sections: SectionId[] = ['pinned', 'recent', 'runningSets', 'allApps'];
</script>

<Popover label={t('editSections.title')} {onclose}>
  <strong>{t('editSections.title')}</strong>
  {#each sections as id (id)}
    <label>
      <input type="checkbox" checked={config[id].visible} onchange={(e) => setSection(id, { visible: e.currentTarget.checked })} />
      {t(`section.${id}`)}
    </label>
  {/each}
</Popover>

<style>
  strong {
    padding: 2px 4px 6px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    font-weight: var(--zuno-font-weight-semibold);
  }
  label {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 4px;
    font-size: var(--zuno-font-size-caption);
    border-radius: var(--zuno-radius-control);
  }
  label:hover {
    background: var(--zuno-color-card-solid);
  }
  input {
    margin: 0;
    accent-color: var(--zuno-color-accent);
  }
  input:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 2px;
  }
</style>
