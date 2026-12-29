// "#" suggestions under an add box. The box keeps the focus; the list is only a popover.
import { h } from "./dom.js";
import { closePop, popover } from "./pop.js";
import { enterTakesTag, tagSuggestions } from "./tags.js";

export function suggestTags(input: HTMLInputElement, tags: () => string[]): void {
  let list: HTMLElement | null = null;
  let sugg: string[] = [];
  let hi = 0;
  let start = 0;
  let end = 0;
  const word = (): string => input.value.slice(start, end);
  const close = (): void => { if (list) closePop(); };
  const take = (): void => {
    const tag = sugg[hi];
    if (!tag) return;
    const ins = `#${tag} `;
    input.value = input.value.slice(0, start) + ins + input.value.slice(end).replace(/^\s+/, "");
    input.setSelectionRange(start + ins.length, start + ins.length);
    close();
    input.dispatchEvent(new Event("input"));
  };
  const paint = (): void => {
    list?.replaceChildren(...sugg.map((t, i) => h("li", {
      class: `lb-opt ${i === hi ? "active" : ""}`, role: "option", "aria-selected": String(i === hi),
      onmousedown: (e: Event) => { e.preventDefault(); hi = i; take(); },
    }, `#${t}`)));
  };
  const onKey = (e: KeyboardEvent): void => {
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (by) hi = (hi + by + sugg.length) % sugg.length;
    else if (!((e.key === "Tab" && !e.shiftKey) || (e.key === "Enter" && enterTakesTag(word(), sugg, hi)))) return;
    e.preventDefault();
    e.stopPropagation(); // the box's own Enter would add the task
    if (by) paint();
    else take();
  };
  const refresh = (): void => {
    const v = input.value;
    start = end = input.selectionStart ?? v.length;
    while (start > 0 && !/\s/.test(v[start - 1]!)) start--;
    while (end < v.length && !/\s/.test(v[end]!)) end++;
    sugg = word().startsWith("#") ? tagSuggestions(word(), tags()) : [];
    hi = 0;
    if (!sugg.length) return close();
    if (!list) {
      const made = h("ul", { class: "lb-list", role: "listbox", "aria-label": "Tags" });
      popover(input, made, { onKey, onClose: () => { list = null; } });
      list = made;
    }
    paint();
  };
  input.addEventListener("input", refresh);
  input.addEventListener("click", refresh);
  input.addEventListener("blur", close);
}
