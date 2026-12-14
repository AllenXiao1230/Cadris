import { useLayoutEffect, useRef } from "react";

const controls = 'button:enabled, input:enabled, select:enabled, textarea:enabled, a[href], [tabindex="0"]';

/** Manage keyboard focus without reinitializing a dialog on progress updates. */
export function useDialogFocus(open: boolean, onDismiss?: () => void) {
  const ref = useRef<HTMLDivElement>(null);
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;

  useLayoutEffect(() => {
    const dialog = ref.current;
    if (!open || !dialog) return;
    const previous = document.activeElement;
    const targets = () => Array.from(dialog.querySelectorAll<HTMLElement>(controls))
      .filter((el) => el.tabIndex >= 0 && !el.matches(":disabled") && !el.closest("[hidden]"));
    (targets()[0] ?? dialog).focus({ preventScroll: true });

    function handleKey(event: KeyboardEvent) {
      if (event.isComposing || event.defaultPrevented) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        dismiss.current?.();
      } else if (event.key === "Tab") {
        const list = targets();
        const index = list.indexOf(document.activeElement as HTMLElement);
        if (index < 0 || (event.shiftKey ? index === 0 : index === list.length - 1)) {
          event.preventDefault();
          ((event.shiftKey ? list[list.length - 1] : list[0]) ?? ref.current)?.focus();
        }
      }
    }
    document.addEventListener("keydown", handleKey, true);
    return () => {
      document.removeEventListener("keydown", handleKey, true);
      if (previous instanceof HTMLElement && previous.isConnected) previous.focus({ preventScroll: true });
    };
  }, [open]);

  return ref;
}
