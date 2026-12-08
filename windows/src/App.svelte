<script lang="ts">
  // The Settings window: the pages of autocomplete in a sidebar (General, Apps and sites, Style and context,
  // Playground, Statistics), the chosen page on the right. The tray icon opens it; closing it only hides it.
  import { appState } from "./lib/state.svelte";
  import { APP_LANGUAGES, tr } from "./lib/i18n.svelte";
  import Ico from "./components/Ico.svelte";
  import Autocomplete from "./views/Autocomplete.svelte";
  import logo from "../src-tauri/icons/32x32.png";

  type Part = "general" | "apps" | "style" | "playground" | "stats";
  const PARTS: Part[] = ["general", "apps", "style", "playground", "stats"];
  const ICONS: Record<Part, string> = { general: "text-cursor", apps: "layout-grid", style: "type", playground: "text-cursor-input", stats: "trending-up" };

  let part = $state<Part>("general");

  function title(p: Part): string {
    switch (p) {
      case "general": return tr("Aanvullen", "Autocomplete");
      case "apps": return tr("Apps en sites", "Apps and sites");
      case "style": return tr("Stijl en context", "Style and context");
      case "playground": return tr("Proefveld", "Playground");
      case "stats": return tr("Statistieken", "Statistics");
    }
  }

  function lead(p: Part): string {
    switch (p) {
      case "general": return tr("Zinnen aanvullen terwijl je typt, in elke app, met een model op deze computer.", "Complete sentences as you type, in any app, with a model on this computer.");
      case "apps": return tr("Waar aanvullen werkt, per app en per website.", "Where autocomplete works, per app and per website.");
      case "style": return tr("Hoe voorstellen klinken en wat het model over je weet.", "How suggestions sound and what the model knows about you.");
      case "playground": return tr("Probeer het hier, zonder een andere app.", "Try it here, without another app.");
      case "stats": return tr("Hoe vaak aanvullen je typwerk bespaarde.", "How often autocomplete saved you typing.");
    }
  }

  $effect(() => {
    appState.start();
  });
</script>

{#if appState.settings}
  <div class="settings">
    <nav aria-label={tr("Instellingen", "Settings")}>
      <div class="settings-head"><img src={logo} alt="" width="20" height="20" /><strong>Tabwise</strong></div>
      <div class="pages">
        <div class="group-rows">
          {#each PARTS as p (p)}
            <button class="navrow" class:on={part === p} aria-current={part === p ? "page" : undefined} onclick={() => (part = p)}>
              <span class="mark tile small"><Ico name={ICONS[p]} size={12} /></span>
              <span class="label"><span>{title(p)}</span></span>
            </button>
          {/each}
        </div>
        <label class="language">
          <span class="heading">{tr("Taal", "Language")}</span>
          <select value={appState.settings.appLanguage} onchange={(e) => appState.saveSettings({ appLanguage: e.currentTarget.value })}>
            <option value="">{tr("Zoals het systeem", "Same as the system")}</option>
            {#each APP_LANGUAGES as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
          </select>
        </label>
      </div>
    </nav>
    <div class="main-col">
      <div class="pane">
        <div class="page">
          <header class="intro page-head">
            <span class="tile" aria-hidden="true"><Ico name={ICONS[part]} size={20} /></span>
            <div class="page-title">
              <h2>{title(part)}</h2>
              <p class="lead">{lead(part)}</p>
            </div>
          </header>
          {#key part}<Autocomplete {part} />{/key}
          {#if part === "general" && appState.info}
            <h3>{tr("Updates", "Updates")}</h3>
            <div class="group">
              <label class="row">
                <span>
                  {tr("Updates automatisch installeren", "Install updates automatically")}<br />
                  <small class="faint">{tr("Nieuwe versies worden geïnstalleerd als je je pc twee minuten niet gebruikt; Tabwise start vanzelf opnieuw. Uit: ze wachten in het menu van het systeemvak.", "New versions install when you have not used your PC for two minutes; Tabwise restarts by itself. Off: they wait in the tray menu.")}</small>
                </span>
                <input type="checkbox" role="switch" checked={appState.settings.installUpdates} onchange={(e) => appState.saveSettings({ installUpdates: e.currentTarget.checked })} />
              </label>
              <div class="row"><span>{tr("Versie", "Version")}</span><span class="faint">{appState.info.version}</span></div>
            </div>
          {/if}
        </div>
      </div>
    </div>
  </div>
{:else if appState.error}
  <p class="err note">{appState.error}</p>
{/if}

<style>
  .settings { display: grid; grid-template-columns: 220px minmax(0, 1fr); height: 100vh; min-height: 0; }
  .main-col { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .settings-head { padding-left: var(--space-12); }
  .settings-head strong { font: var(--text-emphasis); }
  .language { display: flex; flex-direction: column; gap: var(--space-4); margin-top: auto; }
  @media (max-width: 640px) {
    .settings { grid-template-columns: 1fr; grid-template-rows: auto 1fr; }
  }
</style>
