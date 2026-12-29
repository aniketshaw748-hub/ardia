export type State = "ask" | "work" | "done";
export type Pick = { instanceId: string; model: string };
export type Thread = { id: string; title: string; state: State; pick: Pick; when: number }; // when: last activity
export type Provider = { id: string; driver: string; names: Record<string, string> }; // names: what each model is called
export type Order = { kind: "settle" | "unsettle"; id: string } | { kind: "wake" }; // wake: start T3 without its window
export type News =
  | { kind: "threads"; threads: Thread[] }
  | { kind: "providers"; providers: Provider[] }
  | { kind: "home"; env: string; gate: string; key: string } // where the chat pages are, and the key to them
  | { kind: "link"; state: "off" | "on" | "unpaired" };
