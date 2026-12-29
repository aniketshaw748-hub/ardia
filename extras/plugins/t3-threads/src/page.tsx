// Only seen while the chat pages can't be reached (gate/gate.py). store.ts turns it into the chat when they are back.
export default function Page() {
  return (
    <div class="flex flex-col items-center justify-center size-full gap-2 text-foreground">
      <div class="text-lg font-semibold">Starting the chat</div>
      <div class="text-sm text-muted">It opens here by itself, in under a minute.</div>
    </div>
  );
}
