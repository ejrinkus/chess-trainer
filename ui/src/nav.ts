import { h, setChildren, button } from "./dom";
import { showSettings } from "./settings";

const GEAR = `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" aria-hidden="true">
  <circle cx="12" cy="12" r="6.5" stroke-width="2"/>
  <circle cx="12" cy="12" r="2.5" stroke-width="2"/>
  <path stroke-width="3.4" d="M12 1.5v4M12 18.5v4M1.5 12h4M18.5 12h4M4.6 4.6l2.8 2.8M16.6 16.6l2.8 2.8M4.6 19.4l2.8-2.8M16.6 7.4l2.8-2.8"/>
</svg>`;

let leave: (() => void) | undefined;

/** Replaces the current screen. `onLeave` runs when the next one is shown. */
export function show(content: Node[], onLeave?: () => void) {
  leave?.();
  leave = onLeave;
  setChildren(document.getElementById("app")!, content);
  window.scrollTo(0, 0);
}

export function header(title: string, back: { label: string; go: () => void }) {
  const settings = h("button", {
    type: "button",
    class: "quiet gear",
    title: "Settings",
    "aria-label": "Settings",
    onclick: () => void showSettings(),
  });
  settings.innerHTML = GEAR;
  return h(
    "header",
    { class: "bar" },
    button(`‹ ${back.label}`, back.go, "quiet"),
    h("h1", {}, title),
    settings,
  );
}
