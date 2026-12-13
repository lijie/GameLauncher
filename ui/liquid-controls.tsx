import { createPortal } from "react-dom";
import { createRoot } from "react-dom/client";
import { GlassLayer } from "./vendor/liquid-glass/glass-layer";

const glassHosts = ".toolbar-material, dialog .action, dialog .liquid-field, dialog";
const toolbarOptics = {
  bendMode: "bezel",
  bendDepth: .23,
  refraction: 1.5,
  dispersion: .18,
  rimShine: .45,
  reflection: .55,
  shadow: .3,
  cursorLight: false,
  dark: { tint: .19 },
} as const;

export function mountLiquidControls() {
  // The glass is decorative. Keep the actual input, form and dialog elements as the event targets.
  for (const dialog of document.querySelectorAll("dialog")) {
    // Scroll the contents separately so the canvas can extend past the pane to draw its shadow.
    const contents = document.createElement("div");
    contents.className = "dialog-content";
    contents.append(...dialog.childNodes);
    dialog.append(contents);
  }
  for (const field of document.querySelectorAll("input:not([type=hidden], [type=range], [type=checkbox]), select, textarea")) {
    const host = document.createElement("span");
    host.className = "liquid-field";
    field.before(host);
    host.append(field);
  }

  const root = createRoot(document.createDocumentFragment());
  const observed = new Map<HTMLElement, number>();
  const visible = new Set<HTMLElement>();
  let nextKey = 0;

  function render(): void {
    root.render(Array.from(visible, host => {
      const toolbar = host.matches(".toolbar-material");
      return createPortal(
        <GlassLayer
          material={toolbar ? "clear" : "tinted"}
          except={toolbar ? ".toolbar" : undefined}
          optics={toolbar ? toolbarOptics : undefined}
          tint={toolbar ? .24 : .76}
          blur={toolbar ? 8 : undefined}
          swell={host.matches(".action:not(.entry-result)")}
          pull={false}
        />,
        host,
        observed.get(host),
      );
    }));
  }

  // Render only the controls on screen. Large libraries should not allocate a canvas per game action.
  const observer = new IntersectionObserver(entries => {
    let changed = false;
    for (const { target, isIntersecting } of entries) {
      if (!(target instanceof HTMLElement) || !observed.has(target)) continue;
      if (isIntersecting && !visible.has(target)) {
        visible.add(target);
        changed = true;
      } else if (!isIntersecting && visible.delete(target)) {
        changed = true;
      }
    }
    if (changed) render();
  });

  function observe(scope: ParentNode): void {
    let changed = false;
    for (const host of observed.keys()) {
      if (host.isConnected) continue;
      observer.unobserve(host);
      observed.delete(host);
      if (visible.delete(host)) changed = true;
    }
    for (const host of scope.querySelectorAll<HTMLElement>(glassHosts)) {
      if (observed.has(host)) continue;
      observed.set(host, nextKey++);
      host.dataset.glassHost = "";
      observer.observe(host);
    }
    if (changed) render();
  }

  observe(document);
  return observe;
}
