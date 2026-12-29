import { Favicon, Icon } from "ardia/widgets";
import { show, type AgentTab } from "./agents";
import { LOGOS } from "./logos";
import { press, RINGS, ring } from "./ring";
import { away, modelName, over, provider, settle, store, takeOver } from "./store";
import type { Pick, State, Thread } from "./types";

export const Logo = (props: { pick: Pick; size?: number }) => {
  const s = props.size ?? 16;
  const src = LOGOS[provider(props.pick)?.driver ?? props.pick.instanceId.replace(/_.*/, "")];
  return src ? <img src={src} class={`w-[${s}px] h-[${s}px] shrink-0`} /> : <Icon name="sparkles" size={s} color="muted" />;
};

const ago = (when: number) => {
  const m = Math.max(0, Math.round((Date.now() - when) / 60000));
  return m < 1 ? "now" : m < 60 ? `${m}m ago` : m < 1440 ? `${Math.round(m / 60)}h ago` : `${Math.round(m / 1440)}d ago`;
};
export const WORD: Record<State, string> = { ask: "Needs you", work: "Working", done: "Done" };
export const under = (t: Thread) => `${modelName(t.pick)} · ${t.state === "done" ? ago(t.when) : store.link === "on" ? WORD[t.state] : "Paused"}`;

export const Mark = (props: { state: State; size?: number }) => {
  const s = props.size ?? 14;
  if (props.state === "work") return <img src={ring()} class={`w-[${s}px] h-[${s}px] shrink-0`} />;
  if (props.state === "ask") return <Icon name="exclamationmark.circle.fill" size={s} color="#f5b454" />;
  return null;
};
// Ardia loads a picture the first time it shows and leaves a gap until then, so every step of the ring is loaded unseen.
export const Preload = () => <div class="absolute left-0 bottom-0 w-px h-px overflow-hidden opacity-0">{RINGS.map((src, i) => <img key={i} src={src} class="size-4" />)}</div>;

export const Tap = (props: { icon: string; label?: string; onClick: () => void; key?: string }) => (
  <div class="flex flex-row items-center justify-center gap-1 h-7 min-w-7 px-[6px] rounded-lg shrink-0 cursor-pointer text-xs text-muted hover:bg-surface-hover" {...press(props.onClick)}>
    <Icon name={props.icon} size={14} color="muted" />
    {props.label ? <div>{props.label}</div> : null}
  </div>
);

// One thread: whose it is, what it is, how it's doing. Under the mouse, Settle takes the place of the state, as in T3.
export const ROW = 44;
export function Row(props: { key?: string; thread: Thread; lit: boolean; hot: boolean; onClick: () => void }) {
  const t = props.thread;
  const on = store.link === "on"; // while T3 is away the list is as it was, a little dimmer, and can only be opened
  return (
    <div class={`flex flex-row items-center gap-[10px] h-[${ROW}px] ${on ? "" : "opacity-60"} w-full px-[10px] rounded-[10px] cursor-pointer ${props.lit ? "bg-surface-hover" : ""}`} onMouseMove={() => over(t.id)} onHover={(e: { hovered: boolean }) => (e.hovered ? over(t.id) : away(t.id))} {...press(props.onClick)}>
      <Logo pick={t.pick} />
      <div class="flex flex-col flex-1 min-w-0">
        <div class="w-full truncate text-[13px] leading-[17px] text-foreground">{t.title}</div>
        <div class={`w-full truncate text-[11px] leading-[15px] ${on && t.state === "ask" ? "text-[#f5b454]" : "text-muted"}`}>{under(t)}</div>
      </div>
      {!on ? null : props.hot ? (
        <div class="flex flex-row items-center gap-1 h-6 px-[6px] mr-[-4px] rounded-md shrink-0 cursor-pointer text-xs text-muted hover:text-foreground hover:bg-subtle" {...press(() => settle(t.id))}>
          <Icon name="checkmark" size={12} color="muted" />
          <div>Settle</div>
        </div>
      ) : (
        <Mark state={t.state} />
      )}
    </div>
  );
}
// A page the thread's agent has open. A click shows it; "Take over" makes it one of your own tabs.
export const PAGE = 30;
export function Page(props: { key?: string; tab: AgentTab; hot: boolean }) {
  const t = props.tab;
  return (
    <div class={`flex flex-row items-center gap-2 h-[${PAGE}px] ml-[26px] pl-[10px] pr-[10px] rounded-lg cursor-pointer ${props.hot || t.active ? "bg-surface-hover" : ""}`} onMouseMove={() => over(t.id)} onHover={(e: { hovered: boolean }) => (e.hovered ? over(t.id) : away(t.id))} {...press(() => show(t))}>
      <Favicon url={t.url} favicon={t.favicon} title={t.title} size={14} />
      <div class={`flex-1 min-w-0 truncate text-xs ${t.active ? "text-foreground" : "text-muted"}`}>{t.title}</div>
      {props.hot ? <div class="shrink-0 px-[6px] mr-[-4px] h-6 flex items-center rounded-md text-xs text-muted cursor-pointer hover:text-foreground hover:bg-subtle" {...press(() => takeOver(t).catch((error: unknown) => console.log("take over:", String(error))))}>Take over</div> : null}
    </div>
  );
}
export const MOST = 6;
export const shownThreads = () => {
  const rank = { ask: 0, work: 1, done: 2 };
  return [...store.threads].sort((a, b) => rank[a.state] - rank[b.state] || b.when - a.when).slice(0, MOST);
};
