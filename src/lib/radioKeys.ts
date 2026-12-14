import type { KeyboardEvent } from "react";

/** Keep a segmented control at one Tab stop, with wraparound arrow navigation. */
export function moveRadioFocus(event: KeyboardEvent<HTMLDivElement>) {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  const keys = ["ArrowLeft", "ArrowUp", "ArrowRight", "ArrowDown", "Home", "End"];
  if (!keys.includes(event.key)) return;
  const items = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button[role="radio"]:enabled'));
  const current = items.indexOf(event.target as HTMLButtonElement);
  if (current < 0) return;
  event.preventDefault();
  event.stopPropagation();
  const step = event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 1;
  const next = event.key === "Home" ? 0 : event.key === "End" ? items.length - 1 : (current + step + items.length) % items.length;
  items[next].focus();
  items[next].click();
}
