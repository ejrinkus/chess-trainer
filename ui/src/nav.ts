import { h, setChildren, button } from "./dom";

let leave: (() => void) | undefined;

/** Replaces the current screen. `onLeave` runs when the next one is shown. */
export function show(content: Node[], onLeave?: () => void) {
  leave?.();
  leave = onLeave;
  setChildren(document.getElementById("app")!, content);
  window.scrollTo(0, 0);
}

export function header(title: string, back: { label: string; go: () => void }) {
  return h(
    "header",
    { class: "bar" },
    button(`‹ ${back.label}`, back.go, "quiet"),
    h("h1", {}, title),
  );
}
