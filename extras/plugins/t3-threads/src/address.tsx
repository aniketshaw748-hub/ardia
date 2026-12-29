import { call } from "ardia/browser";
import { press } from "./ring";

const type = () => void call("run", { command: "focusCommandBar" }).catch((error: unknown) => console.log("address:", String(error)));

/** Lies over Ardia's address field while a chat is on screen: the thread's name, in place of this computer's own address. A click
 *  lets you type an address, as always. Place, size and colours are the native field's in dark mode (measured; look3.py shows both). In light
 *  mode it stays away. */
export default function Address(props: { title: string }) {
  return (
    <div class="absolute left-0 right-0 top-[45.6px] h-[33.6px] flex flex-row items-center pl-[9.6px] pr-[10px] rounded-[10px] border border-[#525252] bg-[#353535] hover:bg-[#3b3b3b] cursor-pointer" {...press(type)}>
      <div class="flex-1 min-w-0 truncate text-[13px] font-semibold text-foreground">{props.title}</div>
    </div>
  );
}
