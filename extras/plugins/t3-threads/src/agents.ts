import { call } from "ardia/browser";
import { registerSlot, unregister } from "ardia/chrome";
import { activate, close, closed, list, opened, updated } from "ardia/tabs";

// Tabs that agents opened (agent/ardia_mcp.py). Each agent keeps its tabs in one group named after its thread, so nothing has
// to be remembered anywhere else: the group's name says whose it is.
export type AgentTab = { id: string; url: string; title: string; favicon: string; active: boolean };
const NAME = /^Agent ([0-9a-f]{8})$/;
export const mark = (thread: string) => thread.replace(/[^0-9a-f]/gi, "").slice(-8).toLowerCase();

const byMark = new Map<string, AgentTab[]>();
const hidden = new Map<string, unknown>(); // group or tab -> the slot that hides its row
let changed = () => {};
export const onAgents = (run: () => void) => void (changed = run);
export const agentTabs = (thread: string) => byMark.get(mark(thread)) ?? [];

let last = "";
let reading: Promise<void> | null = null;
/** One reading at a time; whoever asks meanwhile gets a new one straight after it. */
async function read(): Promise<void> {
  while (reading) await reading;
  reading = readOnce().finally(() => (reading = null));
  return reading;
}
async function hide(slot: string, key: string) {
  if (hidden.has(key)) return;
  hidden.set(key, null);
  hidden.set(key, await registerSlot({ slot, key, mode: "replace", priority: 10, view: "src/none.tsx" }));
}
async function readOnce() {
  const all = await call("tabGroups.list", { limit: 200 });
  const live = new Map(list().map((t: any) => [t.id, t]));
  const there = new Set<string>();
  byMark.clear();
  for (const g of all.items ?? []) {
    const whose = NAME.exec(g.title ?? "")?.[1];
    if (!whose) continue;
    there.add(g.id);
    byMark.set(whose, [...(byMark.get(whose) ?? []), ...g.tabIds.map((id: string) => live.get(id)).filter(Boolean).map((t: any) => ({ id: t.id, url: t.url ?? "", title: t.title || t.url || "New page", favicon: t.favicon ?? "", active: !!t.active }))]);
    await hide("sidebar.groupRow", g.id);
    for (const id of g.tabIds) {
      there.add(id);
      await hide("sidebar.tabRow", id); // Ardia lists the page in front even when its group is folded
    }
  }
  for (const [id, slot] of hidden)
    if (!there.has(id)) {
      hidden.delete(id);
      if (slot) unregister(slot).catch(() => {});
    }
  const now = JSON.stringify([...byMark]);
  if (now !== last) changed();
  last = now;
}
let due = 0;
export function look() {
  if (due) return;
  due = setTimeout(() => {
    due = 0;
    read().catch((error: unknown) => console.log("agent tabs:", String(error)));
  }, 120);
}
// The user's own tabs change all the time. Only news about an agent's tab matters, or a tab that is new or gone.
const ours = (id: string) => [...byMark.values()].some((tabs) => tabs.some((t) => t.id === id));
opened.on(() => {
  look();
  setTimeout(look, 1000); // an agent's first tab joins its group a moment after it opens
});
closed.on(look);
updated.on((tab: any) => (tab?.id === undefined || ours(tab.id)) && look());
look();

export const show = (tab: AgentTab) => void activate(tab.id);
/** Closes what is still the agent's at this moment, so never a tab that has just been taken over. */
export async function closeAll(thread: string) {
  await read();
  agentTabs(thread).forEach((t) => close(t.id));
}
