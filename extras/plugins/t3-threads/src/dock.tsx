import { isDark } from "ardia/theme";
import type { ViewContext } from "ardia/ui";
import { Animated, Icon, NativeSlot } from "ardia/widgets";
import Address from "./address";
import { agentTabs } from "./agents";
import { T3 } from "./icon";
import { Mark, Page, PAGE, Preload, Row, ROW, shownThreads, Tap } from "./parts";
import { press, spin, turning } from "./ring";
import { away, fold, newThread, openThread, resting, search, store, undo, wake, watch } from "./store";
import type { Thread } from "./types";

const BAR = 36;
const PAGES = 4; // pages shown under one thread
const busy = () => store.waking || (store.link === "on" && store.threads.some((t) => t.state === "work")); // nothing turns while T3 is away

// The threads, then one bar: T3's icon, what is going on (or Undo, just after settling), a new thread, fold.
function Threads() {
  const all = store.threads;
  const threads = store.folded ? [] : shownThreads();
  const undone = store.settled.length;
  const on = store.link === "on";
  const asks = !on ? 0 : all.filter((t) => t.state === "ask").length;
  const works = all.filter((t) => t.state === "work").length;
  const say = store.link === "unpaired" ? "Not connected" : store.waking ? "Starting T3" : store.link === "off" ? "T3 is closed" : asks ? `${asks} need${asks === 1 ? "s" : ""} you` : works ? `${works} working` : "Threads";
  return (
    <div class="flex flex-col w-full">
      {threads.flatMap((t: Thread) => [
        <Row key={t.id} thread={t} lit={t.id === store.hot || t.id === store.open} hot={t.id === store.hot} onClick={() => openThread(t.id)} />,
        ...agentTabs(t.id).slice(0, PAGES).map((tab) => <Page key={tab.id} tab={tab} hot={store.hot === tab.id} />),
      ])}
      <div class={`flex flex-row items-center gap-[10px] h-[${BAR}px] w-full pl-[10px] pr-1`}>
        <img src={T3} class={store.link === "on" ? "size-4 rounded-[4px] shrink-0" : "size-4 rounded-[4px] shrink-0 opacity-40"} />
        {undone ? (
          <div class="flex flex-row items-center gap-1 flex-1 min-w-0 text-xs text-muted">
            <div class="shrink-0">{undone > 1 ? `Settled ${undone},` : "Settled,"}</div>
            <div class="px-1 h-6 flex items-center rounded-md shrink-0 cursor-pointer text-foreground hover:bg-surface-hover" {...press(undo)}>Undo</div>
          </div>
        ) : (
          <div class={`flex-1 min-w-0 truncate text-xs ${asks ? "text-[#f5b454]" : "text-muted"}`} {...press(fold)}>{say}</div>
        )}
        {store.waking ? <Mark state="work" /> : store.link === "off" ? <div class="px-[6px] h-6 flex items-center rounded-md shrink-0 cursor-pointer text-xs text-foreground hover:bg-surface-hover" {...press(wake)}>Start</div> : null}
        {store.folded && on ? <Mark state={asks ? "ask" : works ? "work" : "done"} /> : null}
        <Tap icon="magnifyingglass" onClick={search} />
        <Tap icon="plus" onClick={newThread} />
        <div class="flex items-center justify-center size-7 rounded-lg shrink-0 cursor-pointer hover:bg-surface-hover" {...press(fold)}>
          <Icon name={store.folded ? "chevron.up" : "chevron.down"} size={11} color="muted" />
        </div>
      </div>
    </div>
  );
}
const threadsHigh = () => (store.folded ? 0 : shownThreads().reduce((sum, t) => sum + ROW + Math.min(PAGES, agentTabs(t.id).length) * PAGE, 0)) + BAR;

// Ardia's whole sidebar stays exactly as it is (NativeSlot). The threads are added under it, and a chat's name is laid over the
// address field while that chat is on screen.
export default function Dock(_props: {}, cx: ViewContext<{}>) {
  const [, tick] = cx.useState<number>(0);
  const wired = cx.useRef<boolean>(false);
  if (!wired.current) {
    wired.current = true;
    watch(() => tick((n: number) => n + 1));
    turning(() => {
      const turns = busy();
      if (turns && resting()) tick((n: number) => n + 1);
      return turns;
    });
  }
  if (busy()) spin();
  return (
    <div class="relative flex flex-col size-full" onMouseMove={() => away()} onHover={(e: { hovered: boolean }) => !e.hovered && store.hot && away(store.hot)}>
      <Preload />
      <div class="relative flex-1 min-h-0">
        <NativeSlot />
        {store.chat && isDark() ? <Address title={store.chat} /> : null}
      </div>
      <Animated class="relative w-full shrink-0 overflow-hidden mb-3" easing="ease-out" durationMs={160} height={threadsHigh()}>
        <div class="absolute left-0 bottom-0 w-full">
          <Threads />
        </div>
      </Animated>
    </div>
  );
}
