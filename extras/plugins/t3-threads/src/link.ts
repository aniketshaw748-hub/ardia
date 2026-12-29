// Worker: holds the one connection to T3 Code on this computer and turns its records into the few lines the sidebar needs.
import { readText } from "ardia/fs";
import { close, closed, fetch, message, send, websocket } from "ardia/net";
import { message as orders, post } from "ardia/worker/self";
import type { News, Order, Provider, Thread } from "./types";

const FOLDER = "~/AppData/Local/ardia-t3";
const RESTING = ["idle", "completed", "failed", "cancelled", "interrupted", "rolled_back"];
const shell = new Map<string, any>();
const answers = new Map<string, (value: any) => void>();
let socket = 0;
let wait = 1000;
let hurry = 0; // until when T3 is being started, so ask often
let count = 0;
let dead = 0;
let queued = false;

const say = (news: News) => post(news);
const uuid = () => "xxxxxxxx-xxxx-4xxx-axxx-xxxxxxxxxxxx".replace(/x/g, () => Math.floor(Math.random() * 16).toString(16));
const settings = async () => {
  const saved = await readText(`${FOLDER}/link.json`).then(JSON.parse, () => ({}));
  const token = await readText(`${FOLDER}/token`);
  const key = await readText(`${FOLDER}/gate-key`).catch(() => "");
  const gate = saved.gate ?? "http://127.0.0.1:47824";
  // T3 can come back on another port. The page server knows which.
  const now = saved.host ?? (await fetch(`${gate}/gate/health`, {}).then((r: { body?: string }) => JSON.parse(r.body ?? "{}").t3, () => null));
  return { host: now ?? "127.0.0.1:3773", gate, token: token.trim(), key: key.trim() };
};

function ask(tag: string, payload: unknown): string {
  const id = String(++count);
  send(socket, JSON.stringify({ _tag: "Request", id, tag, payload, headers: [] }), {});
  return id;
}

async function connect() {
  try {
    const { host, token, gate, key } = await settings();
    const reply = await fetch(`http://${host}/api/auth/websocket-ticket`, { method: "POST", headers: { authorization: `Bearer ${token}` } });
    if (reply.status === 401 || reply.status === 403) return say({ kind: "link", state: "unpaired" });
    if (reply.status !== 200) throw new Error(`T3 Code answered ${reply.status}`);
    const { ticket } = JSON.parse(reply.body ?? "{}");
    socket = (await websocket(`ws://${host}/ws?orchestrationProtocol=2&wsTicket=${ticket}`, {})).id;
    shell.clear();
    answers.clear();
    wait = 1000;
    hurry = 0;
    ask("orchestration.subscribeShell", { omitOlderSettled: true, omitIdleSubagents: true });
    answers.set(ask("server.getConfig", {}), (config) => {
      say({ kind: "providers", providers: providers(config) });
      say({ kind: "home", env: config.environment?.environmentId ?? "", gate, key });
    });
    say({ kind: "link", state: "on" });
  } catch (error) {
    console.log("T3 link:", String(error));
    again();
  }
}

function again() {
  socket = 0;
  say({ kind: "link", state: "off" });
  clearTimeout(dead);
  dead = setTimeout(connect, Date.now() < hurry ? 700 : wait);
  wait = Math.min(wait * 2, 15000);
}

const active = (t: any) =>
  !t.settledAt && !t.archivedAt && !t.deletedAt && !t.lineage?.parentThreadId && !t.workflowRun && !t.delegatedFrom &&
  !(t.snoozedUntil && Date.parse(t.snoozedUntil) > Date.now());
const working = (t: any) => !RESTING.includes(t.status) || !!t.activeRunId;
const asking = (t: any) => (t.pendingRuntimeRequest && t.pendingRuntimeRequest.blocking !== false) || t.hasActionableProposedPlan || t.status === "failed";
const list = (): Thread[] =>
  [...shell.values()].filter(active).map((t) => ({
    id: t.id,
    title: t.title,
    state: asking(t) ? "ask" : working(t) ? "work" : "done",
    pick: { instanceId: t.modelSelection?.instanceId ?? "", model: t.modelSelection?.model ?? "" },
    when: Math.max(0, ...[t.latestRunCompletedAt, t.latestRunStartedAt, t.latestUserMessageAt, t.createdAt].map((d) => (d ? Date.parse(d) : 0))),
  }));
const providers = (config: any): Provider[] =>
  (config.providers ?? []).map((p: any) => ({
    id: p.instanceId,
    driver: p.driver,
    names: Object.fromEntries((p.models ?? []).map((m: any) => [m.slug, String(m.shortName ?? m.name ?? m.slug).replace(/^Claude /, "")])),
  }));

// T3 can send many updates a second. The sidebar gets at most four, and only when a line really changed.
let last = "";
function tell() {
  if (queued) return;
  queued = true;
  setTimeout(() => {
    queued = false;
    const threads = list();
    const now = JSON.stringify(threads);
    if (now !== last) say({ kind: "threads", threads });
    last = now;
  }, 250);
}

function take(v: any) {
  if (v.kind === "snapshot" && v.snapshot) for (const t of v.snapshot.threads) shell.set(t.id, t);
  else if (v.kind === "thread.updated") v.location === "active" ? shell.set(v.thread.id, v.thread) : shell.delete(v.thread.id);
  else if (v.kind === "thread.removed") shell.delete(v.threadId);
  tell();
}

message.on((event: { id: number; data: string }) => {
  if (event.id !== socket) return;
  const parsed = JSON.parse(event.data);
  for (const m of Array.isArray(parsed) ? parsed : [parsed]) {
    if (m._tag === "Ping") send(socket, JSON.stringify({ _tag: "Pong" }), {});
    else if (m._tag === "Chunk") {
      send(socket, JSON.stringify({ _tag: "Ack", requestId: m.requestId }), {});
      for (const v of m.values) take(v);
    } else if (m._tag === "Exit") {
      if (m.exit?._tag === "Success") answers.get(m.requestId)?.(m.exit.value);
      else console.log("T3 refused:", JSON.stringify(m.exit?.cause ?? "").slice(0, 600));
      answers.delete(m.requestId);
    }
  }
});
closed.on((event: { id: number }) => {
  if (event.id === socket) again();
});

/** Starts T3 without its window, if it isn't running. */
async function wake() {
  hurry = Date.now() + 45000;
  wait = 1000;
  const { gate, key } = await settings();
  const reply = await fetch(`${gate}/gate/wake?key=${encodeURIComponent(key)}`, { method: "POST" }).catch((error: unknown) => ({ status: String(error) }));
  if (reply.status !== 200) console.log("starting T3:", reply.status);
}

orders.on((order: Order) => {
  if (order.kind === "wake") return void wake();
  if (!socket) return;
  ask("orchestration.dispatchCommand", { commandId: uuid(), threadId: order.id, type: `thread.${order.kind}`, ...(order.kind === "unsettle" ? { reason: "user" } : {}) });
  last = ""; // whatever T3 makes of it, the sidebar hears
});

settings().then(({ gate, key }) => say({ kind: "home", env: "", gate, key }), () => {});
connect();
// close() is part of the module's contract; the socket ends with the worker, so it is only needed on a clean stop.
export const stop = () => socket && close(socket);
