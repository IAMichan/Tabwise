// A tooltip as a Svelte action: `<button use:tip={label}>`. Nook draws its own fast tooltip; here the system one is
// enough. It also sets `aria-label` when the control has no text of its own, so an icon button is named once.
export function tip(node: HTMLElement, text: string | null | undefined) {
  const apply = (t: string | null | undefined) => {
    if (t) node.title = t;
    else node.removeAttribute("title");
    if (!node.textContent?.trim()) {
      if (t) node.setAttribute("aria-label", t);
      else node.removeAttribute("aria-label");
    }
  };
  apply(text);
  return { update: apply };
}
