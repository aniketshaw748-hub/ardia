// The working ring, as still pictures shown one after another, a few times a second. (Ardia plays a moving picture by redrawing
// the whole window at screen rate for as long as it shows.)
const STEPS = 8;
const EACH = 125; // ms, so once round in a second
const draw = (turn: number) =>
  `data:image/svg+xml;base64,${btoa(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke-width="1.8" transform="rotate(${turn} 8 8)"><circle cx="8" cy="8" r="5.5" stroke="#8a8a90" stroke-opacity=".35"/><path d="M8 2.5a5.5 5.5 0 0 1 5.5 5.5" stroke="#8ab4ff" stroke-linecap="round"/></g></svg>`)}`;
export const RINGS = Array.from({ length: STEPS }, (_, i) => draw((i * 360) / STEPS));
let step = 0;
let timer = 0;
const views = new Set<() => boolean>(); // each redraws itself if it shows a ring, and says whether it does

// Ardia drops a click that arrives while its view is being redrawn. So a press counts twice, once going down and once as a click,
// and acts on whichever gets through first. That also keeps a button inside a row from pressing the row: the button hears it first.
// Going down is always a new press (30 ms covers the row hearing it after its button), so two quick presses both count.
let acted = -1000;
export function press(act: () => void) {
  const unless = (ms: number) => () => {
    if (performance.now() - acted < ms) return;
    acted = performance.now();
    act();
  };
  return { onMouseDown: unless(30), onClick: unless(350) };
}

export const ring = () => RINGS[step];
export const turning = (view: () => boolean) => void views.add(view);
/** Starts the ring when something is working. It stops by itself once nobody shows one. */
export function spin() {
  if (timer) return;
  timer = setInterval(() => {
    step = (step + 1) % STEPS;
    let any = false;
    views.forEach((view) => (any = view() || any));
    if (!any) {
      clearInterval(timer);
      timer = 0;
    }
  }, EACH);
}
