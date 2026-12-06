// Node globals some dependencies (circomlibjs, ffjavascript) expect in the browser.
import { Buffer } from "buffer";
export { Buffer };
export const process = { env: {}, browser: true, version: "", versions: {}, nextTick: (f, ...a) => queueMicrotask(() => f(...a)) };
