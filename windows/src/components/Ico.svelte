<script lang="ts">
  // The few icons this app draws, in the text color around them: Lucide's outlines (ISC license, lucide.dev) and
  // filled page symbols of our own.
  const ICONS: Record<string, string> = {
    circle: `<circle cx="12" cy="12" r="10" />`,
    "circle-check": `<circle cx="12" cy="12" r="10" /> <path d="m9 12 2 2 4-4" />`,
    plus: `<path d="M5 12h14" /> <path d="M12 5v14" />`,
    // Filled page symbols for the sidebar, as the Mac's SF Symbols (gearshape.fill, square.grid.2x2.fill,
    // text.bubble.fill, keyboard.fill, chart.bar.fill); the holes are masks, so the row's fill shows through.
    gear: `<mask id="ico-gear"><rect width="24" height="24" fill="#fff" /><circle cx="12" cy="12" r="3.1" fill="#000" /></mask><g fill="currentColor" stroke="none" mask="url(#ico-gear)"><circle cx="12" cy="12" r="7.2" /><rect x="10.3" y="1.8" width="3.4" height="20.4" rx="1.1" /><rect x="10.3" y="1.8" width="3.4" height="20.4" rx="1.1" transform="rotate(45 12 12)" /><rect x="10.3" y="1.8" width="3.4" height="20.4" rx="1.1" transform="rotate(90 12 12)" /><rect x="10.3" y="1.8" width="3.4" height="20.4" rx="1.1" transform="rotate(135 12 12)" /></g>`,
    "grid-fill": `<g fill="currentColor" stroke="none"><rect x="3" y="3" width="8" height="8" rx="2.2" /><rect x="13" y="3" width="8" height="8" rx="2.2" /><rect x="3" y="13" width="8" height="8" rx="2.2" /><rect x="13" y="13" width="8" height="8" rx="2.2" /></g>`,
    "bubble-fill": `<mask id="ico-bubble"><rect width="24" height="24" fill="#fff" /><path d="M7.5 8.6h9M7.5 12.4h5.5" stroke="#000" stroke-width="2" stroke-linecap="round" /></mask><path mask="url(#ico-bubble)" fill="currentColor" stroke="none" d="M5.5 3.5h13a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1-2.5 2.5h-6l-4.6 3.4c-.5.4-1.2 0-1.2-.6v-2.8H5.5A2.5 2.5 0 0 1 3 15V6a2.5 2.5 0 0 1 2.5-2.5z" />`,
    "keyboard-fill": `<mask id="ico-keys"><rect width="24" height="24" fill="#fff" /><g fill="#000"><rect x="4.5" y="8.5" width="2.4" height="2.4" rx=".6" /><rect x="8.6" y="8.5" width="2.4" height="2.4" rx=".6" /><rect x="12.7" y="8.5" width="2.4" height="2.4" rx=".6" /><rect x="16.8" y="8.5" width="2.4" height="2.4" rx=".6" /><rect x="7.5" y="13.2" width="9" height="2.4" rx=".9" /></g></mask><rect mask="url(#ico-keys)" fill="currentColor" stroke="none" x="1.5" y="5.5" width="21" height="13" rx="2.6" />`,
    "chart-fill": `<g fill="currentColor" stroke="none"><rect x="3" y="12" width="5" height="9" rx="1.4" /><rect x="9.5" y="3" width="5" height="18" rx="1.4" /><rect x="16" y="8" width="5" height="13" rx="1.4" /></g>`,
    "alert-fill": `<mask id="ico-alert"><rect width="24" height="24" fill="#fff" /><path d="M12 9.5v4.2M12 16.8v.01" stroke="#000" stroke-width="2.2" stroke-linecap="round" /></mask><path mask="url(#ico-alert)" fill="currentColor" stroke="none" d="M10.3 3.9a2 2 0 0 1 3.4 0l8.3 14.3a2 2 0 0 1-1.7 3H3.7a2 2 0 0 1-1.7-3z" />`,
    globe: `<circle cx="12" cy="12" r="10" /> <path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" /> <path d="M2 12h20" />`,
  };
  let { name, size = 16, stroke = 2, fill = "none" }: { name: string; size?: number; stroke?: number; fill?: string } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" {fill} stroke="currentColor" stroke-width={stroke} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex:none">{@html ICONS[name] ?? ""}</svg>
