import { attach, detach, send } from "ardia/cdp";
import { fetch } from "ardia/net";
import { get, set } from "ardia/storage";
import { activate, active, activeChanged, close, list, navigate, open as openTab, updated } from "ardia/tabs";
import { message, post, start } from "ardia/worker";
import { closeAll, look as lookAtAgents, onAgents, show, type AgentTab } from "./agents";
import type { News, Order, Pick, Provider, Thread } from "./types";

const UNDO = 5000; // Undo stays this long, as in T3

// What the sidebar shows. The chats themselves are T3's own pages, served by helpers/gate/gate.py.
export const store = {
  threads: [] as Thread[],
  providers: [] as Provider[],
  link: "off" as "off" | "on" | "unpaired",
  waking: false, // T3 is being started
  folded: get("folded") === true,
  hot: null as string | null, // under the mouse
  open: null as string | null, // the thread on screen
  chat: "", // what the chat page on screen is called, "" on any other page
  settled: [] as Thread[], // just settled, can still be undone
};
let home = { env: "", gate: "", key: "" };

// What the list looked like last, for when T3 is closed. Written at most every five seconds.
const kept = get("kept") as { threads: Thread[]; providers: Provider[]; env: string } | undefined;
let keeping = 0;
const keep = () => {
  keeping ||= setTimeout(() => {
    keeping = 0;
    set("kept", { threads: latest, providers: store.providers, env: home.env });
  }, 5000);
};

const watchers = new Set<() => void>();
export const watch = (run: () => void) => void watchers.add(run);
const changed = () => watchers.forEach((run) => run());

// Ardia drops a click that arrives while its view is being redrawn, so news from T3 waits until the mouse has been still for
// 150 ms, or one second at most.
let moved = -1000;
/** The ring waits too: about as long as it takes from stopping on something to pressing it. */
export const resting = () => performance.now() - moved > 600;
let due = 0;
let since = 0;
function news() {
  if (due) return;
  since ||= performance.now();
  due = setTimeout(() => {
    due = 0;
    if (performance.now() - moved < 150 && performance.now() - since < 1000) return news();
    since = 0;
    changed();
  }, 60);
}

let latest: Thread[] = kept?.threads ?? []; // as T3 has it
store.threads = latest;
store.providers = kept?.providers ?? [];
const unsettled = () => void (store.threads = latest.filter((t) => !store.settled.some((s) => s.id === t.id))); // T3 may not have caught up yet
let worker = 0;
const order = (what: Order) => worker && post(worker, what);
start("src/link.ts").then((started: { id: number }) => {
  worker = started.id;
});
message.on((event: { id: number; data: News }) => {
  const got = event.data;
  if (got.kind === "threads") {
    latest = got.threads;
    unsettled();
    keep();
  }
  else if (got.kind === "providers") store.providers = got.providers;
  else if (got.kind === "home") {
    home = { ...got, env: got.env || home.env || kept?.env || "" };
    if (waitingTab()) wait(); // left open from last time
  }
  else if (got.kind === "link") {
    store.link = got.state;
    if (got.state === "on") store.waking = false;
  }
  look();
  news();
});

/** T3 without its window, when it isn't running. */
let gaveUp = 0;
export function wake() {
  if (store.link !== "off" || store.waking) return;
  store.waking = true;
  order({ kind: "wake" });
  clearTimeout(gaveUp);
  gaveUp = setTimeout(() => {
    store.waking = false;
    changed();
  }, 45000);
  changed();
}

export const provider = (pick: Pick) => store.providers.find((p) => p.id === pick.instanceId);
export const modelName = (pick: Pick) =>
  provider(pick)?.names[pick.model] ?? pick.model.replace(/^.*\//, "").replace(/^claude-(\w)(\w*)-([\d-]+)$/, (_, a, b, n) => `${a.toUpperCase()}${b} ${n.replace("-", ".")}`);

// ---- settling, as in T3: off the list at once, a working thread keeps working, Undo for five seconds
let expiry = 0;
export function settle(id: string) {
  const thread = store.threads.find((t) => t.id === id);
  if (!thread) return;
  order({ kind: "settle", id });
  store.threads = store.threads.filter((t) => t.id !== id);
  store.settled = [...store.settled.filter((t) => t.id !== id), thread];
  store.hot = null;
  clearTimeout(expiry);
  expiry = setTimeout(() => {
    // Their pages are done with too, once T3 has really settled them. If it hasn't, the thread comes back to the list.
    if (store.link === "on") store.settled.filter((s) => !latest.some((t) => t.id === s.id)).forEach((s) => void closeAll(s.id).catch((error: unknown) => console.log("closing pages:", String(error))));
    store.settled = [];
    unsettled();
    changed();
  }, UNDO);
  changed();
}
/** Brings back the last one settled. */
export function undo() {
  const thread = store.settled[store.settled.length - 1];
  if (!thread) return;
  order({ kind: "unsettle", id: thread.id });
  store.settled = store.settled.slice(0, -1);
  store.threads = [thread, ...store.threads];
  changed();
}

export function fold() {
  store.folded = !store.folded;
  store.hot = null;
  set("folded", store.folded);
  changed();
}

// ---- the mouse on the list
// Ardia sometimes doesn't say when the mouse leaves a row, so every move over the rest of the sidebar says so too. One move
// reaches both a row and the sidebar behind it, so for a moment after a touch `away` is ignored.
let touched = 0;
export function over(id: string) {
  touched = moved = performance.now();
  if (store.hot === id) return;
  store.hot = id;
  changed();
}
export function away(id?: string) {
  moved = performance.now();
  if (store.hot === null || (id ? store.hot !== id : moved - touched < 30)) return;
  store.hot = null;
  changed();
}

// ---- the chat page
type Tab = { id: string; url: string };
const HELP = "ardia://plugin/t3-threads/chat"; // waits for the chat pages when they aren't there
const chatTab = (): Tab | undefined => (home.gate ? [active(), ...list()].find((t: Tab | null) => t?.url?.startsWith(home.gate)) : undefined);

function look() {
  const url = String(active()?.url ?? "");
  const path = home.gate && url.startsWith(home.gate) ? url.slice(home.gate.length).split(/[?#]/)[0].split("/") : [];
  const now = path[1] === home.env && path[2] ? decodeURIComponent(path[2]) : null;
  const chat = home.gate && url.startsWith(home.gate) ? active()?.title || "New thread" : "";
  if (now === store.open && chat === store.chat) return;
  store.open = now;
  store.chat = chat;
  changed();
}

activeChanged.on(() => {
  look();
  lookAtAgents();
});
onAgents(() => changed());
updated.on(look);

/** Switches the page that is already open, without loading it again. */
async function turn(tab: Tab, path: string): Promise<boolean> {
  let session: number | null = null;
  try {
    const got = await attach(tab.id);
    session = typeof got === "number" ? got : (got?.session ?? got?.id);
    const said = await send(session, "Runtime.evaluate", { expression: `window.openThread?.(${JSON.stringify(path)}) === true`, returnByValue: true });
    return said?.result?.value === true;
  } catch (error) {
    console.log("switching the page:", String(error));
    return false;
  } finally {
    if (session !== null) detach(session);
  }
}

// Windows takes two seconds to say that nobody is there; half a second without an answer is enough to know.
const isUp = (): Promise<boolean> =>
  Promise.race([
    fetch(`${home.gate}/gate/health`, {}).then((r: { status: number }) => r.status === 200, () => false),
    new Promise<boolean>((done) => setTimeout(() => done(false), 500)),
  ]);
const doorTo = (path: string) => `${home.gate}/gate/enter?key=${encodeURIComponent(home.key)}&to=${encodeURIComponent(path)}`;
const waitingTab = (): Tab | undefined => list().find((t: Tab) => t.url === HELP);

/** The chat in a tab of its own. Ardia can't send a plugin's page elsewhere, so a waiting page is swapped for it. */
async function enter(door: string) {
  const tab = waitingTab();
  await openTab(door);
  if (tab) close(tab.id);
}

// While the chat pages are away, a page says so, and turns into the chat as soon as they are back. Windows restarts them within
// a minute. Nothing is asked once that page is closed.
let wanted = "/";
let asking = 0;
function wait() {
  clearTimeout(asking);
  asking = setTimeout(async () => {
    const tab = waitingTab();
    if (!tab) return;
    if (home.key && (await isUp())) return void enter(doorTo(wanted)).catch(failed);
    wait();
  }, 1500);
}

async function go(path: string) {
  if (!home.key || !(await isUp())) {
    wanted = path;
    const tab = waitingTab();
    await (tab ? activate(tab.id) : openTab(HELP));
    return wait();
  }
  const tab = chatTab();
  const door = doorTo(path);
  if (!tab) return enter(door);
  await activate(tab.id);
  if (!(await turn(tab, path))) await navigate(tab.id, door);
}
const failed = (error: unknown) => console.log("open failed", String(error));
export function openThread(id: string) {
  store.open = id; // lit at once, the page follows
  wake();
  changed();
  go(`/${home.env}/${encodeURIComponent(id)}`).catch(failed);
}
/** Out of the agent's group and into the user's own tabs. The agent can't touch it from then on. */
export async function takeOver(tab: AgentTab) {
  const reply = await fetch(`${home.gate}/gate/take?key=${encodeURIComponent(home.key)}&tab=${encodeURIComponent(tab.id)}`, { method: "POST" });
  if (reply.status !== 200) return console.log("take over:", reply.status, reply.body);
  show(tab);
  lookAtAgents();
}
/** T3's own search box: every thread, project, command and setting. */
export function search() {
  wake();
  go("/#search").catch(failed);
}
export function newThread() {
  wake();
  go("/").catch(failed);
}
