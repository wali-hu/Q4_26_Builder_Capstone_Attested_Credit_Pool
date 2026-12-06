// Which "Program data:" log lines did OUR program emit? Browser-safe, no imports.
//
// Any program can log bytes that look like our events (sol_log_data), and any transaction can list the
// pool account. So an event only counts if its line was written while our program was the innermost
// running program. The runtime logs "Program <id> invoke [depth]" when a program starts and
// "Program <id> success" / "Program <id> failed: ..." when it returns; this tracks that stack.
// Input: the log lines of one or more successful transactions, in order (each starts at depth 1).

const INVOKE = /^Program (\w+) invoke \[(\d+)\]$/;
const DONE = /^Program (\w+) (success|failed)/;

/** Base64 payloads of the "Program data:" lines written by `programId` itself, in order. */
export function programDataLines(logs, programId) {
  const id = String(programId);
  const stack = [];
  const out = [];
  for (const line of logs) {
    const inv = INVOKE.exec(line);
    if (inv) {
      const depth = Number(inv[2]);
      stack.length = depth - 1; // a new top-level instruction or transaction resets deeper frames
      stack.push(inv[1]);
      continue;
    }
    if (DONE.test(line)) { stack.pop(); continue; }
    if (line.startsWith("Program data: ") && stack.length && stack[stack.length - 1] === id) out.push(line.slice(14));
  }
  return out;
}
