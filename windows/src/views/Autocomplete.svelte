<script lang="ts">
  // The Settings pages: complete sentences as you type, in any app (Autocomplete Anywhere on the Mac). Pages: General,
  // Apps, Style and context, Playground and Statistics. Off by default, and always with a model on this computer.
  import { appState } from "../lib/state.svelte";
  import {
    autocomplete, autocompleteEvents, appRule, cleanSite, offByDefault, siteEnabled, siteRule,
    withAppRule, withSiteRule, withoutSiteRule,
    type AutocompleteSettings, type AutocompleteStatus, type AutocompleteView, type AppRule, type SiteRule, type TriState, type WritingSample,
  } from "../lib/autocomplete";
  import Ico from "../components/Ico.svelte";
  import { tip } from "../components/tip";
  import Playground from "./AutocompletePlayground.svelte";
  import StatusRow from "./StatusRow.svelte";
  import { locale, tr } from "../lib/i18n.svelte";
  import logo from "../../src-tauri/icons/128x128.png";

  type Tab = "general" | "apps" | "style" | "playground" | "stats";
  /// The page this shows (`AutocompleteSettingsSection(page:)` on the Mac).
  let { part: tab }: { part: Tab } = $props();

  const s = $derived(appState.settings!);
  const ac = $derived(s.autocomplete);
  const info = $derived(appState.info);
  let view = $state<AutocompleteView | null>(null);
  let status = $state<AutocompleteStatus | null>(null);
  let models = $state<string[]>([]);
  let modelError = $state<string | null>(null);
  let openApp = $state<string | null>(null);
  let newApp = $state("");
  let openSite = $state<string | null>(null);
  let newSite = $state("");
  let confirmRemoveSite = $state<string | null>(null);
  let confirmReset = $state(false);
  let confirmForgetAll = $state(false);
  let showSamples = $state(false);
  let confirmDeleteKey = $state<string | null>(null);

  /// "1 word" or "{n} words".
  function words(n: number): string {
    return n === 1 ? tr("1 woord", "1 word") : tr("{n} woorden", "{n} words", { n });
  }

  function sampleKey(sample: WritingSample): string {
    return `${sample.app}|${sample.date}|${sample.text}`;
  }

  function formatSampleDate(iso: string): string {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(locale(), { dateStyle: "medium", timeStyle: "short" });
  }

  async function load() {
    view = await autocomplete.view();
    status = view.status;
  }
  $effect(() => {
    load();
    const un = autocompleteEvents.onStatus((st) => (status = st));
    return () => {
      un.then((f) => f());
    };
  });

  async function loadModels() {
    modelError = null;
    try {
      models = await autocomplete.models();
    } catch (e) {
      models = [];
      modelError = String(e);
    }
  }
  // Track only the fields that affect the model list so editing unrelated sliders/toggles does not re-query Ollama/LM Studio.
  const modelKey = $derived(
    tab === "general" && ac.enabled
      ? `${ac.localServer}|${ac.ollamaUrl}|${ac.lmstudioUrl}`
      : null,
  );
  $effect(() => {
    if (modelKey) loadModels();
  });

  async function save(patch: Partial<AutocompleteSettings>) {
    await appState.saveSettings({ autocomplete: { ...ac, ...patch } });
    view = await autocomplete.view();
  }

  async function saveRule(id: string, patch: Partial<AppRule>) {
    await appState.saveSettings({ autocomplete: withAppRule(ac, id, { ...appRule(ac, id), ...patch }) });
  }

  async function saveSiteRule(site: string, patch: Partial<SiteRule>) {
    await appState.saveSettings({ autocomplete: withSiteRule(ac, site, { ...siteRule(ac, site), ...patch }) });
  }

  async function removeSite(site: string) {
    await appState.saveSettings({ autocomplete: withoutSiteRule(ac, site) });
    if (openSite === site) openSite = null;
    if (confirmRemoveSite === site) confirmRemoveSite = null;
  }

  function statusLine(st: AutocompleteStatus | null): string {
    switch (st?.state) {
      case "ready": return tr("Aan · {engine}", "On · {engine}", { engine: st.engine });
      case "checking": return tr("Model zoeken…", "Looking for a model…");
      case "paused": return tr("Gepauzeerd", "Paused");
      case "noModel": return tr("Nog geen model", "No model yet");
      case "unsupported": return tr("Kan hier niet", "Not possible here");
      default: return tr("Uit", "Off");
    }
  }

  /// The line under the switch: whether it runs, and with what.
  function heroLine(st: AutocompleteStatus | null): string {
    if (!ac.enabled) return tr("Uit", "Off");
    switch (st?.state) {
      case "ready": return tr("Actief in elke app · {engine}", "Active in every app · {engine}", { engine: st.engine });
      case "paused": return tr("Gepauzeerd · {engine}", "Paused · {engine}", { engine: st.engine });
      default: return statusLine(st);
    }
  }

  function heroTone(st: AutocompleteStatus | null): string {
    if (!ac.enabled) return "";
    switch (st?.state) {
      case "ready": return "unread";
      case "paused": case "checking": return "waiting";
      case "noModel": case "unsupported": return "error";
      default: return "";
    }
  }

  // Een app staat aan als zijn eigen schakelaar aan staat, of "Standaard" en niet standaard uit.
  function appOn(id: string): boolean {
    const rule = appRule(ac, id);
    if (rule.enabled !== "inherit") return rule.enabled === "on";
    return ac.enabledByDefault && !offByDefault(id, view?.offByDefault ?? []);
  }

  function addApp() {
    const id = newApp.trim();
    if (!id) return;
    const name = id.toLowerCase().endsWith(".exe") ? id : `${id}.exe`;
    saveRule(name, { enabled: "off" });
    newApp = "";
  }

  function addSite(raw?: string) {
    const host = cleanSite(raw ?? newSite);
    if (!host) return;
    if (!Object.keys(ac.sites ?? {}).some((k) => cleanSite(k) === host)) {
      saveSiteRule(host, { enabled: "inherit", instructions: "" });
    }
    openSite = host;
    if (raw === undefined) newSite = "";
  }

  const listedSites = $derived(Object.keys(ac.sites ?? {}).sort());
  const cleanedNewSite = $derived(cleanSite(newSite));
  const quickLastSite = $derived.by(() => {
    const last = view?.lastSite ? cleanSite(view.lastSite) : null;
    if (!last) return null;
    return Object.keys(ac.sites ?? {}).some((k) => cleanSite(k) === last) ? null : last;
  });

  const ruleApps = $derived(Object.keys(ac.apps));
  const listedApps = $derived.by(() => {
    const seen = view?.seenApps ?? [];
    const extra = ruleApps.filter((id) => !seen.some((a) => a.id.toLowerCase().replace(/\.exe$/, "") === id.toLowerCase().replace(/\.exe$/, "")));
    return [...seen, ...extra.map((id) => ({ id, name: id.replace(/\.exe$/i, "") }))];
  });

  const tri: { id: TriState; title: string }[] = $derived([
    { id: "inherit", title: tr("Standaard", "Default") },
    { id: "on", title: tr("Aan", "On") },
    { id: "off", title: tr("Uit", "Off") },
  ]);

  function appName(id: string): string {
    return view?.seenApps.find((a) => a.id === id)?.name ?? id.replace(/\.exe$/i, "");
  }

  function minutes(m: number): string {
    const total = Math.round(m);
    return total >= 60 ? tr("{h} u {m} min", "{h} h {m} min", { h: Math.floor(total / 60), m: total % 60 }) : tr("{m} min", "{m} min", { m: total });
  }

  const keyLabel = (k: string) => (k === "" ? tr("Uit", "Off") : k);
</script>


{#if info && !info.autocomplete}
  <p class="muted">{info.autocompleteNote || tr("Aanvullen in elke app kan (nog) alleen op Windows.", "Autocomplete in every app only works on Windows (for now).")}</p>
  <p class="faint note">{tr("Het Proefveld werkt wel: probeer daar hoe je eigen model je zinnen aanvult.", "The Playground does work: try there how your own model completes your sentences.")}</p>
{/if}


{#if tab === "general"}
  <!-- The Mac's first card (`enableSection`): Tabwise's icon, the switch, a line on what runs, Pause, and the keys that
       take a suggestion. The tray count follows on its own card; the model, suggestions and keys once it is on. -->
  <section class="hero" aria-label={tr("Aanvullen", "Autocomplete")}>
    <label class="hero-main">
      <img src={logo} alt="" width="40" height="40" />
      <span class="hero-text">
        <span class="hero-title">{tr("Zinnen aanvullen terwijl je typt", "Complete sentences as you type")}</span>
        {#if info?.autocomplete}
          <span class="hero-status"><span class="dot {heroTone(status)}"></span>{heroLine(status)}</span>
        {/if}
      </span>
      {#if info?.autocomplete && ac.enabled && (status?.state === "ready" || status?.state === "paused")}
        {#if view?.paused}
          <button onclick={async (e) => { e.preventDefault(); view = await autocomplete.resume(); }}>{tr("Hervat", "Resume")}</button>
        {:else}
          <button onclick={async (e) => { e.preventDefault(); view = await autocomplete.pause(60); }}>{tr("Pauzeer een uur", "Pause for an hour")}</button>
        {/if}
      {/if}
      <input type="checkbox" role="switch" aria-label={tr("Zinnen aanvullen terwijl je typt", "Complete sentences as you type")} checked={ac.enabled} disabled={!info?.autocomplete} onchange={(e) => save({ enabled: e.currentTarget.checked })} />
    </label>
    {#if info?.autocomplete && ac.enabled}
      <div class="keys">
        <span><kbd>{ac.acceptWord || "Tab"}</kbd>{tr("volgend woord", "next word")}</span>
        {#if ac.acceptAll !== ""}<span><kbd>{ac.acceptAll || "Shift+Tab"}</kbd>{tr("hele zin", "whole sentence")}</span>{/if}
        <span><kbd>Esc</kbd>{tr("wegsturen", "dismiss")}</span>
        <span class="keep">{tr("Doortypen houdt de rest", "Typing what's there keeps the rest")}</span>
      </div>
    {/if}
  </section>
  {#if info?.autocomplete && ac.enabled && (status?.state === "noModel" || status?.state === "unsupported")}
    <div class="notice" role="status">
      <span class="sign"><Ico name="alert-fill" size={18} /></span>
      <span class="text"><strong>{statusLine(status)}</strong>{#if status.detail}<small>{status.detail}</small>{/if}</span>
    </div>
  {/if}
  {#if info?.autocomplete && ac.enabled}
    <h3>{tr("Systeemvak", "Tray")}</h3>
    <div class="group">
      <label class="row">
        <span>
          {tr("Woorden van vandaag in de tooltip van het systeemvak", "Words today in the tray tooltip")}<br />
          <small class="faint">{tr("Toont in de tooltip van het icoon in het systeemvak hoeveel woorden aanvullen vandaag voor je typte.", "Shows in the tray icon's tooltip how many words autocomplete typed for you today.")}</small>
        </span>
        <input type="checkbox" role="switch" checked={!!ac.menuBarCount} onchange={(e) => save({ menuBarCount: e.currentTarget.checked })} />
      </label>
    </div>
  {/if}
  {#if ac.enabled}
  <h3>{tr("Model", "Model")}</h3>
  <div class="group">
    <label class="row">
      <span>{tr("Server", "Server")}<br /><small class="faint">{tr("Ollama of LM Studio op deze computer. Wat je typt blijft op deze computer.", "Ollama or LM Studio on this computer. What you type stays on this computer.")}</small></span>
      <select value={ac.localServer} onchange={(e) => save({ localServer: e.currentTarget.value as AutocompleteSettings["localServer"] }).then(loadModels)}>
        <option value="auto">{tr("Automatisch", "Automatic")}</option>
        <option value="ollama">Ollama</option>
        <option value="lmstudio">LM Studio</option>
      </select>
    </label>
    <label class="row">
      <span>{tr("Model", "Model")}<br /><small class="faint">{tr("Automatisch kiest een klein chatmodel van de server.", "Automatic picks a small chat model from the server.")}</small></span>
      <select value={ac.model} onchange={(e) => save({ model: e.currentTarget.value })}>
        <option value="">{tr("Automatisch", "Automatic")}</option>
        {#each models as m (m)}<option value={m}>{m}</option>{/each}
        {#if ac.model && !models.includes(ac.model)}<option value={ac.model}>{ac.model}</option>{/if}
      </select>
    </label>
    {#if ac.localServer !== "lmstudio"}
      <label class="row">
        <span>{tr("Adres van Ollama", "Ollama's address")}<br /><small class="faint">{tr("Leeg: OLLAMA_HOST of http://localhost:11434.", "Empty: OLLAMA_HOST or http://localhost:11434.")}</small></span>
        <input placeholder="http://localhost:11434" value={ac.ollamaUrl ?? ""} onchange={(e) => save({ ollamaUrl: e.currentTarget.value.trim() }).then(loadModels)} />
      </label>
    {/if}
    {#if ac.localServer !== "ollama"}
      <label class="row">
        <span>{tr("Adres van LM Studio", "LM Studio's address")}<br /><small class="faint">{tr("Leeg: http://localhost:1234.", "Empty: http://localhost:1234.")}</small></span>
        <input placeholder="http://localhost:1234" value={ac.lmstudioUrl ?? ""} onchange={(e) => save({ lmstudioUrl: e.currentTarget.value.trim() }).then(loadModels)} />
      </label>
    {/if}
    {#if modelError}<p class="err note">{modelError} {tr("Start Ollama of LM Studio en download daar een model, bijvoorbeeld Qwen 3 (4B).", "Start Ollama or LM Studio and download a model there, for example Qwen 3 (4B).")}</p>{/if}
  </div>

  <h3>{tr("Voorstellen", "Suggestions")}</h3>
  <div class="group">
    <label class="row">
      <span>{tr("Hoogstens {n} woorden", "At most {n} words", { n: ac.maxWords })}</span>
      <input type="range" min="1" max="20" value={ac.maxWords} onchange={(e) => save({ maxWords: Number(e.currentTarget.value) })} />
    </label>
    <label class="row">
      <span>{tr("Hoe gretig", "How eager")}<br /><small class="faint">{tr("Voorzichtig … Gretig", "Careful … Eager")}</small></span>
      <input type="range" min="0" max="1" step="0.05" value={ac.eagerness} onchange={(e) => save({ eagerness: Number(e.currentTarget.value) })} />
    </label>
    <label class="row">
      <span>{tr("Wachten na een toets: {ms} ms", "Wait after a key: {ms} ms", { ms: ac.delayMilliseconds })}</span>
      <input type="range" min="20" max="400" step="10" value={ac.delayMilliseconds} onchange={(e) => save({ delayMilliseconds: Number(e.currentTarget.value) })} />
    </label>
    <label class="row">
      <span>{tr("Midden in een regel", "In the middle of a line")}<br /><small class="faint">{tr("Ook voorstellen als er al tekst achter de cursor staat. Een voorstel stopt waar die tekst begint.", "Also suggest when there's already text after the cursor. A suggestion stops where that text begins.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.midLine} onchange={(e) => save({ midLine: e.currentTarget.checked })} />
    </label>
    <label class="row">
      <span>{tr("Spatie meenemen na een woord", "Include the space after a word")}</span>
      <input type="checkbox" role="switch" checked={ac.trailingSpace} onchange={(e) => save({ trailingSpace: e.currentTarget.checked })} />
    </label>
    <label class="row">
      <span>{tr("Leestekens meenemen met een woord", "Include punctuation with a word")}</span>
      <input type="checkbox" role="switch" checked={ac.punctuationWithWord} onchange={(e) => save({ punctuationWithWord: e.currentTarget.checked })} />
    </label>
  </div>

  <h3>{tr("Toetsen", "Keys")}</h3>
  <div class="group">
    <label class="row">
      <span>{tr("Volgende woord", "Next word")}</span>
      <select value={ac.acceptWord} onchange={(e) => save({ acceptWord: e.currentTarget.value })}>
        {#each view?.acceptKeys ?? [] as k (k)}<option value={k}>{keyLabel(k)}</option>{/each}
      </select>
    </label>
    <label class="row">
      <span>{tr("Alles", "Everything")}</span>
      <select value={ac.acceptAll} onchange={(e) => save({ acceptAll: e.currentTarget.value })}>
        {#each view?.acceptKeys ?? [] as k (k)}<option value={k}>{keyLabel(k)}</option>{/each}
        <option value="">{tr("Uit", "Off")}</option>
      </select>
    </label>
    <label class="row">
      <span>Escape</span>
      <select value={ac.escape} onchange={(e) => save({ escape: e.currentTarget.value as AutocompleteSettings["escape"] })}>
        <option value="dismiss">{tr("Voorstel wegsturen", "Dismiss the suggestion")}</option>
        <option value="pauseBriefly">{tr("Ook 10 seconden pauzeren", "Also pause for 10 seconds")}</option>
        <option value="offUntilAppSwitch">{tr("Uit in deze app tot je wisselt", "Off in this app until you switch")}</option>
      </select>
    </label>
  </div>
  <p class="faint note">{tr("De toetsen worden alleen opgevangen terwijl er een voorstel staat; anders gaan ze gewoon naar de app.", "The keys are only caught while a suggestion is showing; otherwise they go to the app as usual.")}</p>
  {/if}
{:else if !ac.enabled}
  <!-- The other parts only matter while completing is on: one line that says so and the way to turn it on. -->
  <div class="group">
    <StatusRow title={tr("Aanvullen staat uit", "Autocomplete is off")} detail={tr("Zet het aan om dit in te stellen.", "Turn it on to set this up.")}>
      <button onclick={() => save({ enabled: true })}>{tr("Aanzetten", "Turn on")}</button>
    </StatusRow>
  </div>
{:else if tab === "apps"}
  <div class="group">
    <label class="row">
      <span>{tr("In elke app", "In every app")}<br /><small class="faint">{tr("Uit: alleen in apps die je hieronder aanzet.", "Off: only in apps you turn on below.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.enabledByDefault} onchange={(e) => save({ enabledByDefault: e.currentTarget.checked })} />
    </label>
  </div>

  <h3>{tr("Apps", "Apps")}</h3>
  <div class="group">
    {#if listedApps.length === 0}
      <p class="faint note">{tr("Nog geen apps gezien. Typ in een app terwijl aanvullen aan staat; hij verschijnt dan hier.", "No apps seen yet. Type in an app while autocomplete is on; it then shows up here.")}</p>
    {/if}
    {#each listedApps as a (a.id)}
      {@const rule = appRule(ac, a.id)}
      <div class="row">
        <button class="ghost appname" onclick={() => (openApp = openApp === a.id ? null : a.id)}>
          {a.name}
          <small class="faint">
            {a.id}{offByDefault(a.id, view?.offByDefault ?? []) ? " · " + tr("Standaard uit", "Off by default") : ""}{rule.instructions.trim() ? " · " + tr("Met eigen uitleg", "With its own instructions") : ""}
          </small>
        </button>
        <input type="checkbox" role="switch" checked={appOn(a.id)} onchange={(e) => saveRule(a.id, { enabled: e.currentTarget.checked ? "on" : "off" })} />
      </div>
      {#if openApp === a.id}
        <div class="detail">
          <label class="row">
            <span>{tr("Voorstellen", "Suggestions")}</span>
            <select value={rule.enabled} onchange={(e) => saveRule(a.id, { enabled: e.currentTarget.value as TriState })}>
              {#each tri as t (t.id)}<option value={t.id}>{t.title}</option>{/each}
            </select>
          </label>
          <label class="row">
            <span>{tr("Midden in een regel", "In the middle of a line")}</span>
            <select value={rule.midLine} onchange={(e) => saveRule(a.id, { midLine: e.currentTarget.value as TriState })}>
              {#each tri as t (t.id)}<option value={t.id}>{t.title}</option>{/each}
            </select>
          </label>
          <label class="row">
            <span>{tr("Tab aan de app laten", "Leave Tab to the app")}</span>
            <input type="checkbox" role="switch" checked={rule.leaveTab} onchange={(e) => saveRule(a.id, { leaveTab: e.currentTarget.checked })} />
          </label>
          <label class="row">
            <span>{tr("Leren van wat je hier schrijft", "Learn from what you write here")}</span>
            <input type="checkbox" role="switch" checked={rule.learn} onchange={(e) => saveRule(a.id, { learn: e.currentTarget.checked })} />
          </label>
          <label class="column">
            <span>{tr("Extra uitleg voor deze app (bijv. kort en los voor Slack)", "Extra instructions for this app (e.g. short and casual for Slack)")}</span>
            <textarea rows="2" value={rule.instructions} onchange={(e) => saveRule(a.id, { instructions: e.currentTarget.value })}></textarea>
          </label>
          <button onclick={() => saveRule(a.id, { enabled: "inherit", midLine: "inherit", leaveTab: false, learn: true, instructions: "" })}>{tr("Standaard", "Default")}</button>
        </div>
      {/if}
    {/each}
    <div class="row site-add">
      <input placeholder={tr("App toevoegen, bijv. Slack.exe", "Add an app, e.g. Slack.exe")} bind:value={newApp} onkeydown={(e) => e.key === "Enter" && addApp()} />
      <button disabled={!newApp.trim()} onclick={addApp}>{tr("Voeg toe", "Add")}</button>
    </div>
  </div>
  <p class="faint note">
    {tr(
      "Zet de schakelaar uit voor apps waarin je geen voorstellen wilt. Terminals, code-editors en wachtwoordmanagers staan standaard uit ({apps}). Klik op een app voor eigen uitleg en Tab.",
      "Turn the switch off for apps where you don't want suggestions. Terminals, code editors and password managers are off by default ({apps}). Click an app for its own instructions and Tab.",
      { apps: (view?.offByDefault ?? []).join(", ") },
    )}
  </p>

  <h3>{tr("Websites", "Websites")}</h3>
  <p class="section-info">{tr("Zet aanvullen uit op een website of geef er eigen uitleg aan (bijvoorbeeld formeel op mail.google.com).", "Turn off autocomplete on a website, or give it its own instructions (for example, formal on mail.google.com).")}</p>
  <div class="group">
    {#each listedSites as site (site)}
      {@const rule = siteRule(ac, site)}
      <div class="row">
        <button
          type="button"
          class="ghost appname"
          onclick={() => { openSite = openSite === site ? null : site; confirmRemoveSite = null; }}
        >
          <span class="site-head">
            <Ico name="globe" size={14} />
            <span>{site}</span>
          </span>
          {#if rule.instructions.trim()}
            <small class="faint">{tr("Met eigen uitleg", "With its own instructions")}</small>
          {/if}
        </button>
        <input
          type="checkbox"
          role="switch"
          checked={siteEnabled(ac, site)}
          onchange={(e) => saveSiteRule(site, { enabled: e.currentTarget.checked ? "inherit" : "off" })}
        />
      </div>
      {#if openSite === site}
        <div class="detail">
          <label class="column">
            <span>{tr("Extra uitleg voor deze website (bijv. formeel op mail.google.com)", "Extra instructions for this website (e.g. formal on mail.google.com)")}</span>
            <textarea rows="2" value={rule.instructions} onchange={(e) => saveSiteRule(site, { instructions: e.currentTarget.value })}></textarea>
          </label>
          {#if confirmRemoveSite === site}
            <div class="row">
              <span>{tr("Website verwijderen?", "Remove website?")}</span>
              <span class="inline">
                <button type="button" class="primary" onclick={() => removeSite(site)}>{tr("Verwijder", "Remove")}</button>
                <button type="button" onclick={() => (confirmRemoveSite = null)}>{tr("Nee", "No")}</button>
              </span>
            </div>
          {:else}
            <button type="button" onclick={() => (confirmRemoveSite = site)}>{tr("Verwijder", "Remove")}</button>
          {/if}
        </div>
      {/if}
    {/each}
    <div class="row site-add">
      <input
        placeholder={tr("Website toevoegen, bijv. mail.google.com", "Add a website, e.g. mail.google.com")}
        bind:value={newSite}
        onkeydown={(e) => e.key === "Enter" && addSite()}
      />
      <button type="button" disabled={!cleanedNewSite} onclick={() => addSite()}>{tr("Voeg toe", "Add")}</button>
      {#if quickLastSite}
        <button
          type="button"
          class="ghost"
          use:tip={tr("De website waar je het laatst typte toevoegen", "Add the website you last typed on")}
          onclick={() => addSite(quickLastSite)}
        ><Ico name="plus" size={13} /> {quickLastSite}</button>
      {/if}
    </div>
  </div>
{:else if tab === "style"}
  <h3>{tr("Wat het model weet", "What the model knows")}</h3>
  <div class="group">
    <label class="row">
      <span>{tr("App en venster", "App and window")}<br /><small class="faint">{tr("De naam van de app en de venstertitel.", "The app's name and the window title.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.windowContext} onchange={(e) => save({ windowContext: e.currentTarget.checked })} />
    </label>
    <label class="row">
      <span>{tr("Het klembord", "The clipboard")}<br /><small class="faint">{tr("Wat je net kopieerde (tot vijf minuten). Wachtwoorden uit een wachtwoordmanager worden overgeslagen.", "What you just copied (up to five minutes). Passwords from a password manager are skipped.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.clipboardContext} onchange={(e) => save({ clipboardContext: e.currentTarget.checked })} />
    </label>
  </div>
  <p class="faint note">
    {tr(
      "Alles blijft op deze computer: de tekst gaat alleen naar het model hier en wordt niet bewaard. Wachtwoordvelden worden nooit gelezen, en in apps met meer rechten en op het beveiligde bureaublad doet Tabwise niets. Iets dat op een kaartnummer, IBAN, BSN of sleutel lijkt wordt eerst weggehaald.",
      "Everything stays on this computer: the text only goes to the model here and isn't kept. Password fields are never read, and Tabwise does nothing in apps with more rights or on the secure desktop. Anything that looks like a card number, IBAN, social security number or key is removed first.",
    )}
  </p>

  <h3>{tr("Jouw stijl", "Your style")}</h3>
  <div class="group">
    <label class="column">
      <span>{tr("Over jou en hoe je schrijft", "About you and how you write")}</span>
      <textarea rows="3" placeholder={tr("Bijvoorbeeld: Ik ben Anna, ik werk bij een reisbureau. Ik schrijf kort en informeel, in het Nederlands.", "For example: I'm Anna, I work at a travel agency. I write short and informal, in English.")} value={ac.instructions} onchange={(e) => save({ instructions: e.currentTarget.value })}></textarea>
    </label>
    <label class="row">
      <span>
        {tr("Leren van wat je schrijft", "Learn from what you write")}<br />
        <small class="faint">{tr("Tabwise onthoudt zinnen die je vaak schrijft en hoe je schrijft. Alles blijft versleuteld op deze computer.", "Tabwise remembers phrases you write often and how you write. Everything stays encrypted on this computer.")}</small>
      </span>
      <input type="checkbox" role="switch" checked={ac.learn !== false} onchange={(e) => save({ learn: e.currentTarget.checked })} />
    </label>
    {#if ac.learn !== false}
      <label class="row">
        <span>
          {tr("Ook leren zonder een voorstel te nemen", "Also learn without taking a suggestion")}<br />
          <small class="faint">{tr("Onthoudt wat je zelf typt in velden waar aanvullen aan staat, zonder geplakte tekst of oudere tekst.", "Remembers what you type yourself in fields where autocomplete is on, without pasted or existing text.")}</small>
        </span>
        <input type="checkbox" role="switch" checked={ac.learnWithoutSuggestion !== false} onchange={(e) => save({ learnWithoutSuggestion: e.currentTarget.checked })} />
      </label>
      <label class="row">
        <span>{tr("Hoe sterk je eigen stijl meetelt", "How strongly your own style counts")}</span>
        <input type="range" min="0" max="1" step="0.05" value={ac.personalStrength ?? 0.3} onchange={(e) => save({ personalStrength: Number(e.currentTarget.value) })} />
      </label>
    {/if}
    <div class="row">
      <span>{tr("{n} voorbeelden bewaard", "{n} samples kept", { n: view?.sampleCount ?? 0 })}</span>
      {#if confirmForgetAll}
        <span class="inline">
          <small class="faint">{tr("Alle bewaarde schrijfvoorbeelden en geleerde zinnen vergeten?", "Forget all saved writing samples and learned phrases?")}</small>
          <button class="primary" onclick={async () => { view = await autocomplete.forgetSamples(); confirmForgetAll = false; showSamples = false; }}>{tr("Vergeet alles", "Forget everything")}</button>
          <button onclick={() => (confirmForgetAll = false)}>{tr("Nee", "No")}</button>
        </span>
      {:else}
        <button disabled={(view?.sampleCount ?? 0) === 0} onclick={() => (confirmForgetAll = true)}>{tr("Vergeet alles", "Forget everything")}</button>
      {/if}
    </div>
    {#if (view?.sampleCount ?? 0) > 0}
      <div class="row">
        <button class="ghost" onclick={() => (showSamples = !showSamples)}>
          {showSamples ? tr("Verberg bewaarde voorbeelden", "Hide saved samples") : tr("Bekijk bewaarde voorbeelden", "View saved samples")}
        </button>
      </div>
      {#if showSamples && view}
        <div class="samples">
          {#each view.samples as sample (sampleKey(sample))}
            {@const key = sampleKey(sample)}
            <div class="sample-row">
              <div class="sample-body">
                <small class="faint">{appName(sample.app)} · {formatSampleDate(sample.date)}</small>
                <p class="sample-text">{sample.text}</p>
              </div>
              {#if confirmDeleteKey === key}
                <span class="inline">
                  <small class="faint">{tr("Dit voorbeeld verwijderen?", "Delete this sample?")}</small>
                  <button class="primary" onclick={async () => { view = await autocomplete.forgetSample(sample); confirmDeleteKey = null; }}>{tr("Verwijder", "Delete")}</button>
                  <button onclick={() => (confirmDeleteKey = null)}>{tr("Nee", "No")}</button>
                </span>
              {:else}
                <button class="ghost" onclick={() => (confirmDeleteKey = key)}>{tr("Verwijder", "Delete")}</button>
              {/if}
            </div>
          {/each}
          {#if view.sampleCount > view.samples.length}
            <p class="faint note">{tr("+ {n} oudere voorbeelden", "+ {n} older samples", { n: view.sampleCount - view.samples.length })}</p>
          {/if}
        </div>
      {/if}
    {/if}
  </div>

  <h3>{tr("Emoji", "Emoji")}</h3>
  <div class="group">
    <label class="row">
      <span>{tr("Emoji met een dubbele punt", "Emoji with a colon")}<br /><small class="faint">{tr("Typ : aan het begin van een woord voor emoji die bij je tekst passen, of zoek verder: :lach, :heart, :duim.", "Type : at the start of a word for emoji that fit your text, or search further: :laugh, :heart, :thumbs.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.emoji} onchange={(e) => save({ emoji: e.currentTarget.checked })} />
    </label>
    <label class="row">
      <span>{tr("Huidskleur", "Skin tone")}</span>
      <select value={String(ac.skinTone)} onchange={(e) => save({ skinTone: Number(e.currentTarget.value) })}>
        <option value="0">👍 {tr("Geel", "Yellow")}</option>
        <option value="1">👍🏻</option>
        <option value="2">👍🏼</option>
        <option value="3">👍🏽</option>
        <option value="4">👍🏾</option>
        <option value="5">👍🏿</option>
      </select>
    </label>
    <label class="row">
      <span>{tr("Personen in emoji", "People in emoji")}</span>
      <select value={String(ac.emojiGender)} onchange={(e) => save({ emojiGender: Number(e.currentTarget.value) })}>
        <option value="0">🤷 {tr("Neutraal", "Neutral")}</option>
        <option value="1">🤷‍♀️ {tr("Vrouw", "Woman")}</option>
        <option value="2">🤷‍♂️ {tr("Man", "Man")}</option>
      </select>
    </label>
    <label class="row">
      <span>{tr("Emoji voor emoticons", "Emoji for emoticons")}<br /><small class="faint">{tr("Typ :-) of <3 en Tab zet de emoji ervoor in de plaats.", "Type :-) or <3 and Tab puts the emoji in its place.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.emoticons} onchange={(e) => save({ emoticons: e.currentTarget.checked })} />
    </label>
  </div>

  <h3>{tr("Spelling", "Spelling")}</h3>
  <div class="group">
    <label class="row">
      <span>{tr("Brits of Amerikaans, zoals jij schrijft", "British or American, the way you write")}<br /><small class="faint">{tr("Suggesties volgen je eigen Engelse spelling: colour of color, organise of organize.", "Suggestions follow your own English spelling: colour or color, organise or organize.")}</small></span>
      <input type="checkbox" role="switch" checked={ac.matchSpelling} onchange={(e) => save({ matchSpelling: e.currentTarget.checked })} />
    </label>
  </div>

  <h3>{tr("Nog niet op Windows", "Not on Windows yet")}</h3>
  <p class="faint note">
    {tr(
      "Wat er op je scherm staat, typfouten verbeteren, andere woorden kiezen en het gedrag op batterij komen later.",
      "What's on your screen, fixing typos, choosing other words and behavior on battery come later.",
    )}
  </p>
{:else if tab === "playground"}
  <Playground />
{:else if tab === "stats" && view}
  {@const st = view.stats}
  {#if st.total.takes === 0}
    <p class="faint note">{tr("Nog niets aangevuld. Typ in een app en neem een voorstel met Tab.", "Nothing completed yet. Type in an app and take a suggestion with Tab.")}</p>
  {/if}
  <div class="tiles">
    <div class="tile"><small class="faint">{tr("Vandaag", "Today")}</small><strong>{st.today.takes}×</strong><small>{words(st.today.words)}</small></div>
    <div class="tile"><small class="faint">{tr("Deze week", "This week")}</small><strong>{st.week.takes}×</strong><small>{words(st.week.words)}</small></div>
    <div class="tile"><small class="faint">{tr("Totaal", "Total")}</small><strong>{st.total.takes}×</strong><small>{words(st.total.words)}</small></div>
    <div class="tile"><small class="faint">{tr("Voorstellen genomen", "Suggestions taken")}</small><strong>{Math.round(st.acceptance * 100)}%</strong><small>{tr("{taken} van {shown}", "{taken} of {shown}", { taken: st.total.accepted, shown: st.total.shown })}</small></div>
  </div>
  <h3>{tr("Details", "Details")}</h3>
  <div class="group">
    <div class="row"><span>{tr("Typtijd bespaard", "Typing time saved")}</span><span>{minutes(st.minutesSaved)}</span></div>
    <div class="row"><span>{tr("Tekens ingevuld", "Characters filled in")}</span><span>{st.total.characters}</span></div>
    <div class="row"><span>{tr("Reeks", "Streak")}</span><span>{st.streak === 1 ? tr("1 dag", "1 day") : tr("{n} dagen op rij", "{n} days in a row", { n: st.streak })}</span></div>
  </div>
  {#if st.topApps.length}
    <h3>{tr("Waar je het meest aanvult", "Where you complete the most")}</h3>
    <div class="group">
      {#each st.topApps as [id, count] (id)}
        <div class="row"><span>{appName(id)}</span><span class="faint">{count.takes}× · {words(count.words)}</span></div>
      {/each}
    </div>
  {/if}
  <p class="faint note">{tr("Tabwise telt alleen hoe vaak: nooit wat je typte.", "Tabwise only counts how often: never what you typed.")}</p>
  {#if confirmReset}
    <div class="inline">
      <span>{tr("Alle statistiek op nul zetten?", "Reset all statistics to zero?")}</span>
      <button class="primary" onclick={async () => { view = await autocomplete.resetStats(); confirmReset = false; }}>{tr("Zet op nul", "Reset")}</button>
      <button onclick={() => (confirmReset = false)}>{tr("Nee", "No")}</button>
    </div>
  {:else}
    <button onclick={() => (confirmReset = true)}>{tr("Zet op nul", "Reset")}</button>
  {/if}
{/if}

<style>
  /* The first card (`enableSection` on the Mac): the switch with Tabwise's icon, then the keys on a darker strip. */
  .hero { margin-top: var(--space-24); background: var(--surface); border: 1px solid var(--separator); border-radius: var(--radius-panel); overflow: hidden; }
  .hero-main { display: flex; align-items: center; gap: var(--space-16); padding: var(--space-16); cursor: default; }
  .hero-main img { width: 40px; height: 40px; flex: none; border-radius: 9px; }
  .hero-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .hero-title { font: var(--text-title); color: var(--paper); }
  .hero-status { display: flex; align-items: center; gap: var(--space-6); font: var(--text-detail); color: var(--text2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hero-status .dot { background: var(--text3); }
  .hero-status .dot.unread { background: var(--mint); box-shadow: 0 0 0 3px color-mix(in srgb, var(--mint) 20%, transparent); }
  .hero-status .dot.waiting { background: var(--amber); }
  .hero-status .dot.error { background: var(--coral); }
  .hero-main button { height: 26px; padding: 0 var(--space-12); border: none; border-radius: var(--radius-chip); background: var(--settings-fill); color: var(--text-strong); font: var(--text-control); }
  .hero-main button:hover { background: var(--settings-control); }
  .keys { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-8) var(--space-24); padding: var(--space-8) var(--space-16); border-top: 1px solid var(--separator); background: var(--well); font: var(--text-detail); color: var(--text2); }
  .keys > span { display: inline-flex; align-items: center; gap: var(--space-8); }
  .keys .keep { margin-left: auto; color: var(--text3); }
  kbd { display: inline-grid; place-items: center; min-width: 22px; height: 20px; padding: 0 var(--space-6); font: var(--text-label); color: var(--paper); background: var(--smoke); border: 1px solid var(--line2); border-bottom-width: 2px; border-radius: var(--radius-chip); }
  /* Something that stands in the way: an amber sign on an amber wash. */
  .notice { display: flex; align-items: flex-start; gap: var(--space-12); margin-top: var(--space-12); padding: var(--space-12) var(--space-16); border-radius: var(--radius-card); background: color-mix(in srgb, var(--amber) 9%, transparent); border: 1px solid color-mix(in srgb, var(--amber) 28%, transparent); }
  .notice .sign { color: var(--amber); flex: none; display: grid; margin-top: 1px; }
  .notice .text { display: flex; flex-direction: column; gap: 2px; font: var(--text-body); }
  .notice small { font: var(--text-detail); color: var(--text2); }
  .column { display: flex; flex-direction: column; gap: 6px; padding: 10px 0; }
  .column textarea { width: 100%; box-sizing: border-box; }
  .detail { padding: 4px 0 10px 14px; border-bottom: 1px solid var(--line); }
  .appname { text-align: left; display: flex; flex-direction: column; align-items: flex-start; padding: 0; }
  .samples { display: flex; flex-direction: column; border-top: 1px solid var(--line); }
  .sample-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; padding: 8px 0; border-bottom: 1px solid var(--line); }
  .sample-body { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  .sample-text { margin: 0; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; user-select: text; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: var(--space-8); margin-top: var(--space-32); }
  .tile { display: flex; flex-direction: column; gap: 2px; background: var(--field); border: 1px solid var(--line); border-radius: var(--radius); padding: 10px 12px; }
  .tile strong { font: var(--text-heading); }
  .site-head { display: inline-flex; align-items: center; gap: var(--space-6); }
  .site-add { flex-wrap: wrap; gap: var(--space-6); }
  .site-add input { flex: 1; min-width: 180px; }
  .inline { display: inline-flex; gap: var(--space-6); }
</style>
