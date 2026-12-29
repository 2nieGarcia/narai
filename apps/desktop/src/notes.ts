// The What's new page: opens once after an update, and again from Settings. It ships with the app,
// so it needs no internet. Rust knows whether it was read (`NOTES` in main.rs): only its own buttons
// mark it read, a click beside it does nothing, and Esc puts it away until the next start (#86).
import { invoke, onFreshScreen, render, view } from "./app.js";
import { h, ic } from "./ui/dom.js";

/** The version these notes are for. New notes also need a new `NOTES` in main.rs, or nobody sees them. */
const NOTES_FOR = "0.7.1";

const LETTER = [
  "Thank you for using Narai, and for telling me what was broken or missing. This is the biggest update so far, and a lot of it came from your messages.",
  "I hope you get some rest with the people you love. I'll see you in the new year.",
];

const NOTES: [string, string[]][] = [
  ["New in 0.7.1", [
    "The six styles of the small windows show their picture from the first minute. The snow, the hills and the brush stroke used to be almost empty until a session was well under way.",
    "Horizon puts the clock in the middle of the pop-out timer.",
    "Snow on glass has white snow in dark mode, and Ink in water is easier to see.",
    "With Windows transparency effects off, the glass backgrounds show your painting instead of an empty panel.",
    "Falling snow is smooth, on the main screen and in the small windows.",
    "The taskbar shows the new logo.",
  ]],
  ["A new look", [
    "The main screen is now a large clock on a painting, with one glass sheet for your habits, tasks and counters. Drag the sheet's handle to resize it, or click it to raise the sheet for a moment.",
    "There are four paintings to choose from: Snow night, Handscroll, Mist and Range. The ridges in Range are drawn from your year of habits. The accent colour can follow the painting.",
    "Habits show this week as boxes. Press Habits to see the whole month. From ten habits on, finished ones fold away, and Edit puts them in the order you want.",
    "Every list has its own colour on the task board.",
    "Counters sit in one row that scrolls sideways.",
    "Settings is now one pane of glass in the middle of the screen, with a list of its groups on the left.",
    "The pop-out timer, the floating clock, the Now window, quick add, the distraction card and the count pop-up have a new look too. Choose one of six styles in Settings, under Small windows.",
    "Each small window can have its own background: a painting, falling snow, clear or frosted glass, a night sky, northern lights, ink in water, paper or a plain colour.",
    "Narai has a new logo, an N written with one brush. It wears snow from December 1 to January 7.",
    "Calendar, Time and Year open from the header. Pin one beside the clock, or hide it. Time has a new chart of your last seven days.",
    "Layout moves the clock, the sheet and the habits, and has four arrangements to start from. It replaces the old card grid, so your screen starts fresh this once.",
    "The painting stands still while you work in another window.",
  ]],
  ["New things you can do", [
    "If Narai or your PC stops in the middle of a session, Narai asks about it the next time it opens. Log the time up to then, or throw it away.",
    "Choose the hour your day starts, up to 11:00. Until then, everything still counts for the day before.",
    "Set a counter back to 0 for today with its reset button.",
    "Undo a deleted task, or press Ctrl+Z while the message is on screen.",
    "Say what you are working on when you start the timer.",
    "Add a task, a habit or a counter with the + in the header.",
    "Move an open task to another list from its menu.",
    "Make the text larger: 110, 125 or 150%.",
    "Let the close button quit Narai, or use the new Quit button in Settings.",
  ]],
  ["Changed", [
    "The floating clock and the pop-out timer show your total for today when counting up, the same number as the main screen.",
    "Time while your PC is asleep no longer counts as focus time.",
    "The first setup has four steps instead of eight, and offers an 8-hour goal.",
    "Each task column scrolls by itself, and the four task views are in one View menu.",
    "The Now window lists every open task, overdue and soonest first, and a click checks one off.",
    "Quick add tells you when a /word is not a list or a day.",
    "Counters always show the box for typing an amount, and have a menu for shortcuts and editing.",
    "Today in the calendar brings you back to this month.",
    "Small text is easier to read in light and dark mode, and Settings has links to its sections.",
  ]],
  ["Fixed", [
    "A session that ends while your folder can't be reached is kept, and logged when the folder is back.",
    "One bad value in the settings file no longer resets every setting.",
    "Copies that OneDrive makes when two PCs change the same file are reported, and no longer show up as extra tasks and habits.",
    "Text you are typing survives a refresh, and so do open menus, questions and date pickers.",
    "Two saves at the same moment no longer lose one of them.",
    "Large task lists open and tick faster. With more than 500 tasks, each group shows its first 10 and a button for the rest.",
    "The first time you close the window, Narai tells you it is still in the tray.",
    "Habits with similar names, like Walk and Walk - 5km, can both be ticked.",
    "A date you pick replaces a date typed in the task's text.",
    "A renamed or moved list keeps its star and stays the current one.",
    "Settings and dialogs work with the keyboard: Tab stays inside, Esc closes them, and the focus goes back to where it was.",
    "The session rhythm labels are back on their axes, notifications set to Top show at the top, and menus stay inside the window.",
    "Unticking a habit or a task removes its done message.",
  ]],
];

export function openNotes(): void {
  const later = (): void => {
    view.dialog = null;
    render();
  };
  const close = (): void => {
    later();
    void invoke("notes_read").catch(() => undefined); // not saved: the page opens once more, nothing lost
  };
  const box = h("div", { class: "dialog notes", role: "dialog", "aria-modal": "true", "aria-labelledby": "notes-title", tabindex: "-1", "data-keep": "notes", onkeydown: (e) => e.key === "Escape" && later() },
    h("header", {},
      h("h2", { id: "notes-title" }, "Merry Christmas"),
      h("button", { class: "btn icon", type: "button", "aria-label": "Close", onclick: close }, ic("x"))),
    h("div", { class: "letter" }, LETTER.map((p) => h("p", {}, p)), h("p", {}, "Antonio B. Garcia Jr.")),
    h("p", { class: "notes-for" }, `Here is everything that changed in Narai ${NOTES_FOR}, and in 0.7.0 before it.`),
    NOTES.map(([title, items]) => h("section", {}, h("h3", {}, title), h("ul", {}, items.map((i) => h("li", {}, i))))),
    h("footer", {}, h("button", { class: "btn accent", type: "button", onclick: close }, "Done")));
  view.drawer = false;
  view.dialog = [h("div", { class: "scrim" }), box];
  render();
  queueMicrotask(() => box.focus()); // the page itself, so the arrow keys scroll it
}

/** Show the page to someone who has not read it. A first install starts with nothing to read. */
export function initNotes(): void {
  let asked = false;
  onFreshScreen((s) => {
    if (asked) return;
    asked = true;
    if (s.notes_new) openNotes();
  });
}
