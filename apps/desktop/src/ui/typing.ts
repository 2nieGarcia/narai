// A session that ends, or another window, redraws the page at any moment. What someone is typing
// must survive that: neither lost nor saved half finished.
type Field = HTMLInputElement | HTMLTextAreaElement;

/** Fields with text typed since they were last saved. */
const typed = new WeakSet<EventTarget>();
const isField = (t: EventTarget | null): t is Field => t instanceof HTMLTextAreaElement || (t instanceof HTMLInputElement && !["checkbox", "radio", "range", "color"].includes(t.type));
document.addEventListener("input", (e) => { if (isField(e.target)) typed.add(e.target); }, true);
document.addEventListener("change", (e) => { if (e.target) typed.delete(e.target); }, true);
document.addEventListener("keydown", (e) => { if ((e.key === "Enter" || e.key === "Escape") && e.target) typed.delete(e.target); }, true);

const nameOf = (el: Field): string => el.getAttribute("aria-label") ?? el.placeholder;
const fields = (name: string): Field[] => [...document.querySelectorAll<Field>("#app input, #app textarea")].filter((el) => nameOf(el) === name);

/** Call before the page is replaced; call the result after, to put the text and the caret back. */
export function keepTyping(): () => void {
  const el = document.activeElement;
  if (!isField(el) || !typed.has(el)) return () => {};
  const name = nameOf(el);
  const nth = fields(name).indexOf(el);
  const { value, selectionStart, selectionEnd } = el;
  // Taking a field off the page fires its change event: half a name is not a change.
  const hush = (e: Event): void => e.stopImmediatePropagation();
  const events = ["change", "blur"] as const;
  for (const type of events) el.addEventListener(type, hush, true);
  return () => {
    for (const type of events) el.removeEventListener(type, hush, true);
    // After the microtasks in which new fields take the focus and select their text.
    queueMicrotask(() => {
      const to = fields(name)[nth];
      if (!to || to === el) return;
      to.value = value;
      to.focus({ preventScroll: true });
      if (selectionStart !== null) to.setSelectionRange(selectionStart, selectionEnd);
      typed.add(to);
      // The browser counts only typing since the focus as a change; text put back here is one too.
      to.addEventListener("blur", () => { if (typed.has(to) && to.isConnected) to.dispatchEvent(new Event("change", { bubbles: true })); }, { once: true });
    });
  };
}
