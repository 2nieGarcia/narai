// Keel prototypes: shared components and sample data. A classic script (not a module) so every
// variant opens straight from disk; browsers refuse ES module imports over file://.
(function () {
  "use strict";

  // ---------- DOM helper (same shape as el() in apps/desktop/src/main.ts) ----------
  function h(tag, props, ...children) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(props || {})) {
      if (v == null || v === false) continue;
      if (k === "class") node.className = v;
      else if (k === "style") node.style.cssText = v;
      else if (k === "html") node.innerHTML = v;
      else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
      else if (k in node && !k.startsWith("aria") && k !== "role") node[k] = v;
      else node.setAttribute(k, v === true ? "" : v);
    }
    for (const c of children.flat()) if (c != null && c !== false) node.append(c);
    return node;
  }

  const ICON = {
    check: '<path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
    chevron: '<path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>',
    x: '<path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>',
    edit: '<path d="M10.5 2.5l3 3L6 13H3v-3z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>',
    trash: '<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"/>',
    move: '<path d="M2.5 5h8M8 2.5L10.5 5 8 7.5M13.5 11h-8M8 8.5L5.5 11 8 13.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
    play: '<path d="M5 3.2v9.6L12.5 8z" fill="currentColor"/>',
    pause: '<path d="M5 3.5v9M11 3.5v9" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>',
    plus: '<path d="M8 3v10M3 8h10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>',
    alert: '<path d="M8 4.5v4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="8" cy="11.8" r="1.1" fill="currentColor"/>',
    info: '<circle cx="8" cy="4.6" r="1.1" fill="currentColor"/><path d="M8 7.5v4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
    moon: '<path d="M13 9.5A5.5 5.5 0 016.5 3 5.5 5.5 0 1013 9.5z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>',
    gear: '<circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M3.6 12.4l1.2-1.2M11.2 4.8l1.2-1.2" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>',
    folder: '<path d="M2 4.5V12.5h12V5.5H7.5L6 4H2z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>',
  };
  const icon = (name) => h("span", { html: `<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">${ICON[name]}</svg>`, style: "display:contents" });

  // ---------- Sample vault (the same shapes the Rust Screen sends) ----------
  const TODAY = "2026-11-18";
  const rand = (seed) => () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  const r = rand(7);
  const state = {
    today: TODAY,
    habits: [
      { slug: "drink-water", name: "Drink water", time: "07:00", minimum: "One glass", identity: "Someone who looks after their body", done: true, nudge: false },
      { slug: "stretch", name: "Stretch", time: "09:30", minimum: "Thirty seconds", identity: "Someone who looks after their back", done: false, nudge: false },
      { slug: "walk", name: "Walk", time: "13:00", minimum: "To the end of the street", identity: null, done: false, nudge: false },
      { slug: "read", name: "Read", time: "21:00", minimum: "One page", identity: "Someone who reads every day", done: false, nudge: true },
      { slug: "journal", name: "Journal", time: null, minimum: "One sentence", identity: null, done: false, nudge: false },
    ],
    tasks: [
      { id: 1, text: "Email Prof. Reyes about the defense date", due: "2026-11-16", bucket: "School/Thesis", done: false, steps: [] },
      { id: 2, text: "Submit thesis chapter 3 draft", due: "2026-11-18", bucket: "School/Thesis", done: false, steps: [
        { text: "Fix the figure 3.2 labels", done: true }, { text: "Rewrite the methods intro", done: true },
        { text: "Check citations", done: false }, { text: "Export the PDF and upload it", done: false }] },
      { id: 3, text: "Renew passport", due: "2026-11-22", bucket: "Personal", done: false, steps: [] },
      { id: 4, text: "Problem set 7", due: "2026-11-20", bucket: "School/Math", done: false, steps: [] },
      { id: 5, text: "Fix the CI cache key on the Windows runner", due: null, bucket: "Keel", done: false, steps: [] },
      { id: 6, text: "Buy printer ink", due: null, bucket: "", done: false, steps: [] },
      { id: 7, text: "Pay the electricity bill", due: "2026-11-15", bucket: "", done: true, steps: [] },
    ],
    buckets: ["Keel", "Personal", "School", "School/Math", "School/Thesis"],
    sessions: [{ minutes: 50, label: "Thesis chapter 3" }, { minutes: 25, label: "Inbox" }],
    focusDays: Array.from({ length: 30 }, (_, i) => (i === 29 ? 75 : r() < 0.25 ? 0 : Math.round(r() * 150))),
    grids: {},
    focus: null,
  };
  for (const hb of state.habits) state.grids[hb.slug] = Array.from({ length: 30 }, (_, i) => (i === 29 ? (hb.done ? "done" : "today") : r() < 0.72 ? "done" : r() < 0.6 ? "missed" : "off"));

  // ---------- Dates ----------
  const parse = (iso) => { const [y, m, d] = iso.split("-").map(Number); return new Date(y, m - 1, d); };
  const short = new Intl.DateTimeFormat("en-GB", { weekday: "short", day: "numeric", month: "short" });
  const dayName = new Intl.DateTimeFormat("en-GB", { weekday: "long" });
  const longDate = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "long", year: "numeric" });
  function dueTag(due) {
    if (!due) return null;
    if (due < TODAY) return h("span", { class: "tag red" }, "Overdue · " + short.format(parse(due)).replace(",", ""));
    if (due === TODAY) return h("span", { class: "tag blue" }, "Today");
    return h("span", { class: "meta" }, short.format(parse(due)).replace(",", ""));
  }
  const hours = (m) => (m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`);

  // ---------- Render loop ----------
  let renderFn = () => {};
  const openFolds = new Set(["School", "School/Thesis"]);
  function mount(fn) { renderFn = fn; render(); }
  function render() {
    closeListbox();
    const y = window.scrollY;
    renderFn();
    window.scrollTo(0, y);
    if (state.focus) renderFocus();
  }
  function update(change) { change(); render(); }

  // ---------- Toasts ----------
  // One stack, bottom right. Success and info leave on their own (the drain bar pauses while
  // hovered or focused); errors stay until closed. Every outcome that changes data offers Undo.
  let stack = null;
  function toast({ kind = "success", title, body = "", action = null, timeout }) {
    if (!stack) {
      stack = h("section", { class: "toasts", "aria-label": "Notifications" });
      document.body.append(stack);
    }
    const ms = timeout ?? (kind === "error" ? 0 : 5000);
    const node = h("div", { class: `toast ${kind}`, role: kind === "error" ? "alert" : "status" });
    const leave = () => {
      if (node.classList.contains("leaving")) return;
      node.classList.add("leaving");
      node.addEventListener("animationend", () => node.remove(), { once: true });
    };
    node.append(...[
      h("span", { class: "ico" }, icon(kind === "error" ? "alert" : kind === "info" ? "info" : "check")),
      h("span", { class: "t-title" }, title),
      h("button", { class: "btn icon t-close", "aria-label": "Dismiss", onclick: leave }, icon("x")),
      body && h("span", { class: "t-body" }, body),
      action && h("div", { class: "t-actions" }, h("button", { class: "btn sm", onclick: () => { action.run(); leave(); } }, action.label)),
    ].filter(Boolean));
    if (ms > 0) {
      const bar = h("i", { class: "bar", style: `width:100%;animation:drain ${ms}ms linear forwards` });
      bar.addEventListener("animationend", leave);
      node.append(bar);
    }
    stack.prepend(node);
    while (stack.children.length > 4) stack.lastElementChild.remove();
  }

  // ---------- Listbox: a custom dropdown with search, groups, a bucket tree and full keyboard ----------
  let openLb = null;
  function closeListbox(refocus) {
    if (!openLb) return;
    const { pop, trigger, cleanup } = openLb;
    openLb = null;
    cleanup();
    pop.remove();
    trigger.setAttribute("aria-expanded", "false");
    if (refocus) trigger.focus();
  }
  let lbId = 0;
  /**
   * options: [{ value, label, group?, depth?, hint?, swatch?, disabled? }]
   * opts: { value, onChange, label, placeholder, prefix, search, size: "sm", bare, iconOnly, width }
   */
  function listbox(options, opts) {
    const id = `lb${++lbId}`;
    const wrap = h("div", { class: `lb ${opts.size || ""} ${opts.bare ? "bare" : ""}`, style: opts.width ? `width:${opts.width}` : "" });
    const current = () => options.find((o) => o.value === opts.value);
    const sel = current();
    const trigger = h("button", {
      type: "button", class: opts.iconOnly ? "btn icon" : "lb-trigger", role: "combobox",
      "aria-haspopup": "listbox", "aria-expanded": "false",
      "aria-label": opts.iconOnly || !sel ? opts.label : `${opts.label}: ${sel.label}`, title: opts.iconOnly ? opts.label : null,
    });
    if (opts.iconOnly) trigger.append(icon(opts.iconOnly));
    else trigger.append(...[
      opts.prefix && h("span", { class: "lb-prefix" }, opts.prefix),
      sel && sel.swatch && h("span", { class: "swatch", style: `background:${sel.swatch};width:12px;height:12px;border-radius:3px;border:1px solid var(--line-strong)` }),
      h("span", { class: `lb-value ${sel ? "" : "placeholder"}` }, sel ? sel.label : opts.placeholder || "Choose…"),
      icon("chevron"),
    ].filter(Boolean));
    wrap.append(trigger);

    function open() {
      if (openLb && openLb.trigger === trigger) return closeListbox(true);
      closeListbox();
      const useSearch = opts.search ?? options.length > 8;
      const search = useSearch && h("input", { class: "lb-search", role: "combobox", "aria-autocomplete": "list", "aria-expanded": "true", placeholder: "Type to filter", "aria-label": `Filter ${opts.label}`, "aria-controls": id, autocomplete: "off" });
      const list = h("ul", { class: "lb-list", role: "listbox", id, "aria-label": opts.label });
      const pop = h("div", { class: "lb-pop" }, search, list);
      let shown = [];
      let active = -1;
      let typed = "", typedAt = 0;

      function paint() {
        const q = search ? search.value.trim().toLowerCase() : "";
        shown = options.filter((o) => !q || o.label.toLowerCase().includes(q) || (o.group || "").toLowerCase().includes(q));
        list.replaceChildren();
        let group = null;
        shown.forEach((o, i) => {
          if (o.group && o.group !== group) {
            group = o.group;
            list.append(h("li", { class: "lb-group", role: "presentation" }, o.group));
          }
          const tree = !q && o.depth > 1 ? h("span", { class: "tree", "aria-hidden": "true" }, "└") : null;
          list.append(h("li", {
            class: "lb-opt", role: "option", id: `${id}-${i}`, style: !q && o.depth > 1 ? `padding-left:${8 + (o.depth - 2) * 16}px` : null,
            "aria-selected": String(o.value === opts.value), "aria-disabled": o.disabled ? "true" : null,
            onpointermove: () => setActive(i), onclick: () => choose(i),
          },
          tree,
          o.swatch && h("span", { class: "swatch", style: `background:${o.swatch}` }),
          h("span", { class: "lbl" }, q || !o.depth ? o.label : o.label.split(" › ").pop()),
          o.hint && h("span", { class: "hint" }, o.hint),
          h("span", { class: "tick", html: `<svg viewBox="0 0 16 16" aria-hidden="true">${ICON.check}</svg>` })));
        });
        if (!shown.length) list.append(h("li", { class: "lb-empty", role: "presentation" }, "Nothing matches."));
        setActive(Math.max(0, shown.findIndex((o) => o.value === opts.value)));
      }
      function setActive(i) {
        active = i;
        list.querySelectorAll(".lb-opt").forEach((n) => n.classList.toggle("active", n.id === `${id}-${i}`));
        const node = document.getElementById(`${id}-${i}`);
        (search || trigger).setAttribute("aria-activedescendant", node ? node.id : "");
        node && node.scrollIntoView({ block: "nearest" });
      }
      function move(step) {
        if (!shown.length) return;
        let i = active;
        do { i = (i + step + shown.length) % shown.length; } while (shown[i].disabled && i !== active);
        setActive(i);
      }
      function choose(i) {
        const o = shown[i];
        if (!o || o.disabled) return;
        closeListbox(true);
        if (o.value !== opts.value) opts.onChange(o.value, o);
      }
      function onKey(e) {
        if (e.key === "ArrowDown") { e.preventDefault(); move(1); }
        else if (e.key === "ArrowUp") { e.preventDefault(); move(-1); }
        else if (e.key === "Home") { e.preventDefault(); setActive(0); }
        else if (e.key === "End") { e.preventDefault(); setActive(shown.length - 1); }
        else if (e.key === "Enter" || (e.key === " " && !search)) { e.preventDefault(); choose(active); }
        else if (e.key === "Escape") { e.preventDefault(); closeListbox(true); }
        else if (e.key === "Tab") closeListbox();
        else if (!search && e.key.length === 1) {
          // Typeahead, like a native select.
          const now = Date.now();
          typed = now - typedAt > 700 ? e.key.toLowerCase() : typed + e.key.toLowerCase();
          typedAt = now;
          const hit = shown.findIndex((o) => o.label.toLowerCase().startsWith(typed));
          if (hit >= 0) setActive(hit);
        }
      }

      document.body.append(pop);
      paint(); // before measuring, so the flip-up check sees the real height
      const rect = trigger.getBoundingClientRect();
      pop.style.minWidth = `${Math.max(rect.width, 220)}px`;
      const below = window.innerHeight - rect.bottom;
      const height = Math.min(320, pop.scrollHeight);
      if (below < height + 12 && rect.top > below) {
        pop.classList.add("up");
        pop.style.bottom = `${window.innerHeight - rect.top + 4}px`;
      } else pop.style.top = `${rect.bottom + 4}px`;
      pop.style.left = `${Math.min(rect.left, window.innerWidth - pop.offsetWidth - 8)}px`;

      const outside = (e) => { if (!pop.contains(e.target) && !trigger.contains(e.target)) closeListbox(); };
      const away = () => closeListbox();
      document.addEventListener("pointerdown", outside, true);
      window.addEventListener("resize", away);
      (search || trigger).addEventListener("keydown", onKey);
      if (search) search.addEventListener("input", paint);
      openLb = {
        pop, trigger,
        cleanup: () => {
          document.removeEventListener("pointerdown", outside, true);
          window.removeEventListener("resize", away);
          (search || trigger).removeEventListener("keydown", onKey);
        },
      };
      trigger.setAttribute("aria-expanded", "true");
      if (!search) trigger.setAttribute("aria-controls", id);
      (search || trigger).focus();
    }
    trigger.addEventListener("click", open);
    trigger.addEventListener("keydown", (e) => {
      if (!openLb && (e.key === "ArrowDown" || e.key === "ArrowUp")) { e.preventDefault(); open(); }
    });
    return wrap;
  }

  /** Buckets as listbox options: Tasks (the root) first, then the tree. */
  const bucketOptions = (except) => [{ value: "", label: "Tasks", hint: "no bucket" }, ...state.buckets.map((b) => ({
    value: b, label: b.replaceAll("/", " › "), depth: b.split("/").length,
  }))].filter((o) => o.value !== except);

  // ---------- Rows ----------
  function checkbox(checked, label, onchange, round) {
    const box = h("input", { type: "checkbox", checked, "aria-label": label, onchange: () => onchange(box.checked) });
    return h("span", { class: `check ${round ? "round" : ""}` }, box, h("span", { html: `<svg viewBox="0 0 16 16">${ICON.check}</svg>` }));
  }

  function setHabit(hb, done) {
    update(() => { hb.done = done; state.grids[hb.slug][29] = done ? "done" : "today"; });
    if (done) toast({ title: `${hb.name} done`, body: hb.minimum ? `Even the minimum counts: ${hb.minimum.toLowerCase()}.` : "", action: { label: "Undo", run: () => setHabit(hb, false) } });
  }

  function habitRow(hb, { showTime = true } = {}) {
    return h("li", { class: `row-item ${hb.done ? "done" : ""}` },
      showTime && h("span", { class: "time" }, hb.time || "—"),
      checkbox(hb.done, hb.name, (v) => setHabit(hb, v), true),
      h("div", { class: "body" },
        h("span", { class: "name" }, hb.name),
        h("span", { class: "sub" },
          hb.minimum && h("span", {}, `Minimum: ${hb.minimum}`),
          hb.nudge && !hb.done && h("span", { class: "tag yellow" }, "Don't miss twice")),
        hb.identity && h("span", { class: "why" }, hb.identity)),
    );
  }

  const editing = new Set();
  const deleting = new Set();
  function setTask(t, done) {
    update(() => (t.done = done));
    if (done) toast({ title: "Task done", body: t.text, action: { label: "Undo", run: () => setTask(t, false) } });
  }
  function moveTask(t, to) {
    const from = t.bucket;
    update(() => { t.bucket = to; openFolds.add(to); });
    toast({ title: `Moved to ${to ? to.replaceAll("/", " › ") : "Tasks"}`, body: t.text, action: { label: "Undo", run: () => update(() => (t.bucket = from)) } });
  }
  function deleteTask(t) {
    const i = state.tasks.indexOf(t);
    update(() => { state.tasks.splice(i, 1); deleting.delete(t.id); });
    toast({ title: "Task deleted", body: t.text, action: { label: "Undo", run: () => update(() => state.tasks.splice(i, 0, t)) } });
  }

  function taskRow(t, { showBucket = false } = {}) {
    const doneSteps = t.steps.filter((s) => s.done).length;
    if (editing.has(t.id)) {
      const input = h("input", { class: "input", value: t.text, "aria-label": "Task text", style: "flex:1" });
      const save = () => { editing.delete(t.id); update(() => (t.text = input.value.trim() || t.text)); };
      const cancel = () => { editing.delete(t.id); render(); };
      input.addEventListener("keydown", (e) => { if (e.key === "Enter") save(); if (e.key === "Escape") cancel(); });
      queueMicrotask(() => { input.focus(); input.select(); });
      return h("li", { class: "row-item", style: "align-items:center" },
        input, h("button", { class: "btn sm primary", onclick: save }, "Save"), h("button", { class: "btn sm ghost", onclick: cancel }, "Cancel"));
    }
    return h("li", { class: `row-item ${t.done ? "done" : ""}` },
      checkbox(t.done, t.text, (v) => setTask(t, v)),
      h("div", { class: "body" },
        h("span", { class: "name" }, t.text),
        h("span", { class: "sub" },
          dueTag(t.done ? null : t.due),
          showBucket && t.bucket && h("span", {}, t.bucket.replaceAll("/", " › ")),
          t.steps.length > 0 && h("span", {}, h("span", { class: "progress" }, h("i", { style: `width:${(doneSteps / t.steps.length) * 100}%` })), ` ${doneSteps}/${t.steps.length}`)),
        t.steps.length > 0 && !t.done && h("ul", { class: "steps" }, t.steps.map((s) =>
          h("li", { class: s.done ? "done" : "" }, checkbox(s.done, s.text, (v) => update(() => (s.done = v))), s.text))),
        deleting.has(t.id) && h("div", { class: "confirm", role: "alert" },
          h("span", { style: "flex:1" }, `Delete this task${t.steps.length ? ` and its ${t.steps.length} steps` : ""}?`),
          h("button", { class: "btn primary", onclick: () => deleteTask(t) }, "Delete"),
          h("button", { class: "btn", onclick: () => update(() => deleting.delete(t.id)) }, "Keep"))),
      !t.done && h("div", { class: "tools" },
        listbox(bucketOptions(t.bucket), { label: `Move "${t.text}"`, iconOnly: "move", value: null, onChange: (v) => moveTask(t, v) }),
        h("button", { class: "btn icon", "aria-label": `Edit "${t.text}"`, title: "Edit", onclick: () => update(() => editing.add(t.id)) }, icon("edit")),
        h("button", { class: "btn icon", "aria-label": `Delete "${t.text}"`, title: "Delete", onclick: () => update(() => deleting.add(t.id)) }, icon("trash"))),
    );
  }

  /** Open tasks grouped into folds by bucket; root tasks first. */
  function bucketTree() {
    const open = state.tasks.filter((t) => !t.done);
    const count = (b) => open.filter((t) => t.bucket === b || t.bucket.startsWith(b + "/")).length;
    const node = (b) => {
      const kids = state.buckets.filter((x) => x.startsWith(b + "/") && !x.slice(b.length + 1).includes("/"));
      const own = open.filter((t) => t.bucket === b);
      const d = h("details", { class: "fold", open: openFolds.has(b) },
        h("summary", {}, h("span", { class: "pm", "aria-hidden": "true" }), b.split("/").pop(), h("span", { class: "count" }, String(count(b)))),
        h("div", { class: "fold-body" }, own.length > 0 && h("ul", { class: "list" }, own.map((t) => taskRow(t))), kids.map(node)));
      d.addEventListener("toggle", () => (d.open ? openFolds.add(b) : openFolds.delete(b)));
      return d;
    };
    const root = open.filter((t) => t.bucket === "");
    return h("div", {},
      root.length > 0 && h("ul", { class: "list" }, root.map((t) => taskRow(t))),
      state.buckets.filter((b) => !b.includes("/")).map(node));
  }

  function addTask({ compact } = {}) {
    let due = "";
    let bucket = "";
    const text = h("input", { class: "input", placeholder: "Add a task", "aria-label": "New task", style: "flex:1;min-width:12rem" });
    const chips = [["Today", TODAY], ["Tomorrow", "2026-11-19"], ["Sunday", "2026-11-22"], ["No date", ""]];
    const seg = h("div", { class: "seg", role: "group", "aria-label": "Due date" }, chips.map(([l, v]) =>
      h("button", { type: "button", "aria-pressed": String(v === due), onclick: (e) => { due = v; seg.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b === e.currentTarget))); text.focus(); } }, l)));
    const pick = () => listbox(bucketOptions(), { label: "Bucket", value: bucket, prefix: "In", onChange: (v) => { bucket = v; holder.replaceChildren(pick()); } });
    const holder = h("span", {}, pick());
    const form = h("form", {
      style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center",
      onsubmit: (e) => {
        e.preventDefault();
        const v = text.value.trim();
        if (!v) { text.focus(); return; }
        update(() => { state.tasks.unshift({ id: Date.now(), text: v, due: due || null, bucket, done: false, steps: [] }); openFolds.add(bucket); });
        toast({ title: "Task added", body: `${v}${bucket ? ` · ${bucket.replaceAll("/", " › ")}` : ""}` });
      },
    }, text, holder, !compact && seg, h("button", { class: "btn primary", type: "submit" }, icon("plus"), "Add"));
    return form;
  }

  // ---------- Lock-in launcher (#17 any length, #19 pick the task) ----------
  const launch = { target: null, other: "", minutes: 25, custom: "" };
  function targetOptions() {
    return [
      ...state.tasks.filter((t) => !t.done).map((t) => ({ value: "t:" + t.text, label: t.text, group: "Tasks", hint: t.due === TODAY ? "today" : t.due && t.due < TODAY ? "overdue" : "" })),
      ...state.habits.filter((hb) => !hb.done).map((hb) => ({ value: "h:" + hb.name, label: hb.name, group: "Habits", hint: hb.time || "" })),
      { value: "other", label: "Something else…", group: "Other" },
    ];
  }
  function labelOf(value, other) { return value === "other" ? other.trim() || null : value ? value.slice(2) : null; }

  function launcher({ suggested, stacked } = {}) {
    const opts = targetOptions();
    if (!launch.target || !opts.some((o) => o.value === launch.target)) launch.target = suggested ? suggested : opts[0].value;
    const otherInput = launch.target === "other" && h("input", { class: "input", placeholder: "What will you lock in on?", value: launch.other, oninput: (e) => (launch.other = e.target.value), style: "flex:1;min-width:10rem" });
    const err = h("span", { class: "meta", style: "color:var(--red)", hidden: true, role: "alert" });
    const minutesInput = h("input", {
      class: "input minutes", type: "number", min: "1", max: "600", step: "1", placeholder: "min", "aria-label": "Custom length in minutes", value: launch.custom,
      oninput: (e) => { launch.custom = e.target.value; seg.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", "false")); err.hidden = true; minutesInput.removeAttribute("aria-invalid"); minutesInput.style.borderColor = ""; },
      onkeydown: (e) => e.key === "Enter" && go(),
    });
    const seg = h("div", { class: "seg", role: "group", "aria-label": "Length" }, [25, 50, 90].map((m) =>
      h("button", { type: "button", "aria-pressed": String(!launch.custom && launch.minutes === m), onclick: () => { launch.minutes = m; launch.custom = ""; render(); } }, `${m}m`)));
    function go() {
      let m = launch.minutes;
      if (launch.custom !== "") {
        m = Number(launch.custom);
        if (!Number.isInteger(m) || m < 1 || m > 600) {
          err.textContent = "Use a whole number of minutes, 1 to 600.";
          err.hidden = false;
          minutesInput.setAttribute("aria-invalid", "true");
          minutesInput.style.borderColor = "var(--red)";
          minutesInput.focus();
          return;
        }
      }
      startFocus(labelOf(launch.target, launch.other), m);
    }
    const target = listbox(opts, { label: "Lock in on", value: launch.target, prefix: "On", search: true, width: stacked ? "100%" : "min(22rem, 100%)", onChange: (v) => { launch.target = v; render(); } });
    return h("div", { class: "launcher", style: `display:flex;flex-wrap:wrap;gap:8px;align-items:center;${stacked ? "flex-direction:column;align-items:stretch" : ""}` },
      target, otherInput,
      h("div", { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap" }, seg, h("span", { class: "meta" }, "or"), minutesInput,
        h("button", { class: "btn primary", onclick: go }, icon("play"), "Lock in")),
      err);
  }

  // ---------- Focus mode (#21 stop without logging) ----------
  let tick = null;
  function startFocus(label, minutes) {
    state.focus = { label, planned: minutes, endsAt: Date.now() + minutes * 60000, startedAt: Date.now(), paused: false, remaining: 0, stopping: false, relabel: false };
    render();
  }
  function elapsedMinutes(f) {
    const left = f.paused ? f.remaining : f.endsAt - Date.now();
    return Math.max(1, Math.round((f.planned * 60000 - left) / 60000));
  }
  function endFocus(log) {
    const f = state.focus;
    const m = elapsedMinutes(f);
    state.focus = null;
    clearInterval(tick);
    document.querySelectorAll(".focus, .focus-pill").forEach((n) => n.remove());
    if (log) {
      update(() => { state.sessions.push({ minutes: m, label: f.label }); state.focusDays[29] += m; });
      toast({ title: `Logged ${m}m`, body: f.label || "Lock-in", action: { label: "Undo", run: () => update(() => { state.sessions.pop(); state.focusDays[29] -= m; }) } });
    } else {
      render();
      toast({ kind: "info", title: "Stopped. Nothing was logged." });
    }
  }
  function clockText(ms) { const s = Math.max(0, Math.ceil(ms / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; }
  function renderFocus() {
    const f = state.focus;
    document.querySelectorAll(".focus, .focus-pill").forEach((n) => n.remove());
    clearInterval(tick);
    if (f.hidden) {
      // "Show everything": the board stays usable; one pill leads back to the clock.
      document.body.append(h("button", { class: "btn primary focus-pill", style: "position:fixed;top:16px;left:50%;transform:translateX(-50%);z-index:60", onclick: () => { f.hidden = false; renderFocus(); } }, `Back to the clock · ${f.label || "Locked in"}`));
      return;
    }
    const clock = h("div", { class: "clock", role: "timer", "aria-live": "off" });
    const bar = h("i");
    const paint = () => {
      const left = f.paused ? f.remaining : f.endsAt - Date.now();
      clock.textContent = clockText(left);
      bar.style.transform = `scaleX(${1 - left / (f.planned * 60000)})`;
    };
    paint();
    tick = setInterval(paint, 250);
    const relabel = f.relabel
      ? listbox(targetOptions(), { label: "Change what this lock-in is about", value: "t:" + f.label, search: true, width: "20rem", onChange: (v) => { f.label = labelOf(v, ""); f.relabel = false; renderFocus(); toast({ kind: "info", title: "Lock-in renamed", body: f.label || "" }); } })
      : null;
    const controls = f.stopping
      ? h("div", { class: "stop-choice" },
          h("p", {}, `Stop now? ${elapsedMinutes(f)}m so far.`),
          h("div", { class: "controls", style: "margin:0" },
            h("button", { class: "btn primary", onclick: () => endFocus(true) }, `Log ${elapsedMinutes(f)}m`),
            h("button", { class: "btn", onclick: () => endFocus(false) }, "Don't log"),
            h("button", { class: "btn ghost", onclick: () => { f.stopping = false; renderFocus(); } }, "Keep going")))
      : h("div", { class: "controls" },
          f.paused
            ? h("button", { class: "btn primary", onclick: () => { f.paused = false; f.endsAt = Date.now() + f.remaining; renderFocus(); } }, icon("play"), "Resume")
            : h("button", { class: "btn", onclick: () => { f.paused = true; f.remaining = f.endsAt - Date.now(); renderFocus(); } }, icon("pause"), "Pause"),
          h("button", { class: "btn", onclick: () => { f.stopping = true; renderFocus(); } }, "Stop…"));
    const overlay = h("div", { class: "focus", role: "dialog", "aria-label": "Locked in" },
      h("button", { class: "btn ghost exit", onclick: () => { f.hidden = true; renderFocus(); } }, "Show everything"),
      h("div", { class: "inner" },
        h("span", { class: "eyebrow" }, "Locked in"),
        h("div", { class: "on" }, relabel || h("span", { style: "color:var(--strong);font-size:20px" }, f.label || "No label"),
          !f.relabel && h("button", { class: "btn ghost sm", onclick: () => { f.relabel = true; renderFocus(); } }, "Change")),
        clock,
        h("div", { class: "ring" }, bar),
        h("p", { class: "state" }, f.paused ? "Paused. Pauses don't count toward your time." : `${f.planned} minute lock-in`),
        controls));
    document.body.append(overlay);
  }

  // ---------- Stats bits ----------
  function bars() {
    const peak = Math.max(...state.focusDays, 1);
    return h("div", { class: "bars", role: "img", "aria-label": `Lock-in minutes per day, last 30 days; most ${peak}m` },
      state.focusDays.map((m, i) => h("span", { title: `${m}m`, style: `height:${Math.max(2, (m / peak) * 100)}%;${i === 29 ? "background:var(--strong)" : ""}` })));
  }
  function heat(slug) {
    return h("div", { class: "heat", role: "img", "aria-label": "Last 30 days" }, state.grids[slug].map((s) => h("span", { class: s })));
  }

  // ---------- Theme + demo bar ----------
  function setTheme(t) {
    try { localStorage.setItem("keel-proto-theme", t); } catch {}
    if (t === "system") document.documentElement.removeAttribute("data-theme");
    else document.documentElement.setAttribute("data-theme", t);
  }
  try { const t = localStorage.getItem("keel-proto-theme"); if (t) setTheme(t); } catch {}
  function demoBar() {
    const cycle = () => {
      const now = document.documentElement.getAttribute("data-theme");
      const dark = now ? now === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
      setTheme(dark ? "light" : "dark");
    };
    document.body.append(h("nav", { class: "demo", "aria-label": "Prototype controls" },
      h("a", { href: "index.html" }, "All variants"),
      h("button", { onclick: cycle }, "Light / dark"),
      h("button", { onclick: () => toast({ kind: "error", title: "Couldn't save the task", body: "tasks.md changed in another app while Keel was writing. Nothing was lost; the latest version is shown.", action: { label: "Open folder", run: () => {} } }) }, "Error toast"),
      h("button", { onclick: () => toast({ kind: "info", title: "Sync conflict copy found", body: "tasks (DESKTOP-7Q2 conflict).md. Review it in your folder." }) }, "Info toast")));
  }

  window.Kit = {
    h, icon, state, TODAY, parse, short, dayName, longDate, hours,
    mount, render, update, toast, listbox, bucketOptions, checkbox,
    habitRow, taskRow, bucketTree, setHabit, setTask, addTask, launcher, startFocus, bars, heat, demoBar, setTheme, dueTag, openFolds,
    nowItem() {
      const habits = state.habits.filter((x) => !x.done);
      const nudged = habits.find((x) => x.nudge);
      const due = state.tasks.find((t) => !t.done && t.due && t.due <= TODAY);
      if (nudged) return { kind: "habit", item: nudged, value: "h:" + nudged.name };
      if (due) return { kind: "task", item: due, value: "t:" + due.text };
      return null;
    },
  };
})();
