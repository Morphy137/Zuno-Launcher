<script lang="ts">
  import { setLanguage, type LanguagePref } from './lib/bridge';
  import { languagePref, t } from './lib/i18n.svelte';

  const prefs: LanguagePref[] = ['system', 'en', 'es'];
</script>

<main class="shell">
  <header>
    <h1>{t('main.title')}</h1>
    <p>{t('main.subtitle')}</p>
  </header>

  <section class="card">
    <label for="language">{t('settings.language')}</label>
    <select
      id="language"
      value={languagePref()}
      onchange={(e) => setLanguage(e.currentTarget.value as LanguagePref)}
    >
      {#each prefs as option (option)}
        <option value={option}>{t(`settings.language.${option}`)}</option>
      {/each}
    </select>
  </section>
</main>

<style>
  .shell {
    box-sizing: border-box;
    height: 100%;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h1 {
    margin: 0;
    font-size: var(--zuno-font-size-subtitle);
    font-weight: var(--zuno-font-weight-semibold);
  }
  p {
    margin: 4px 0 0;
    color: var(--zuno-color-text-secondary);
  }
  .card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 16px;
    background: var(--zuno-color-card);
    border: 1px solid var(--zuno-color-stroke);
    border-radius: var(--zuno-radius-window);
  }
  select {
    min-width: 200px;
    padding: 4px 8px;
    font: inherit;
    color: inherit;
    background: var(--zuno-color-card);
    border: 1px solid var(--zuno-color-stroke-strong);
    border-radius: var(--zuno-radius-control);
  }
  select:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
</style>
