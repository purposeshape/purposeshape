/**
 * Loader for the claude CLI stream fixtures under ./fixtures.
 *
 * Each fixture is a JSONL stream in the shape claude 2.1.x prints with
 * `--output-format stream-json --include-partial-messages`. It is assembled by hand, not
 * captured live, because an agent sandbox cannot log the CLI in. Its system, assistant and
 * result records copy the keys of a real run's records; its user/tool_result records copy
 * the shape the CLI writes to its persisted session transcripts, where a tool_result block
 * always rides in a `user` record and never in an `assistant` one. The suites derive the tool's
 * id, name, input and result, and the final text, from the fixture's own records
 * (toolRoundTripRecords), so a live capture can replace a fixture file byte for byte, with no
 * test edit, as long as it keeps the same record sequence: one reify-debug tool_use, its
 * tool_result, then one assistant record holding the final text.
 *
 * It reads through node:fs/promises because session.test.ts replaces 'node:fs' with a
 * virtual filesystem.
 */
import { readFile } from 'node:fs/promises';

/**
 * One MCP tool round trip: a tool_use of a tool reify-debug serves (reify_update_source), its
 * tool_result, then the final text.
 */
export const MCP_TOOL_ROUND_TRIP = 'claude-stream-mcp-tool-round-trip.jsonl';

/** The non-empty lines of a fixture stream, exactly as the CLI would print them. */
export async function readClaudeStreamFixture(fileName: string): Promise<string[]> {
  const raw = await readFile(new URL(`./fixtures/${fileName}`, import.meta.url), 'utf8');
  return raw.split('\n').filter((line) => line.trim() !== '');
}

/** What a tool round-trip fixture's own records say the sidecar must forward. */
export interface ToolRoundTripRecords {
  /** The tool_use block of the assistant record: its id, its CLI-qualified name and its input. */
  toolUse: { id: string; name: string; input: Record<string, unknown> };
  /** The content of the tool_result block the user record carries. */
  toolResultContent: unknown;
  /** The final answer, as the result record states it. */
  finalText: string;
}

/** Reads a tool round-trip fixture's records; throws naming the record a stream lacks. */
export function toolRoundTripRecords(lines: string[]): ToolRoundTripRecords {
  const events = lines.map((line) => JSON.parse(line));
  const blockOf = (eventType: string, blockType: string) => {
    for (const event of events) {
      if (event.type !== eventType || !Array.isArray(event.message?.content)) continue;
      const block = event.message.content.find((b: { type?: unknown }) => b.type === blockType);
      if (block !== undefined) return block;
    }
    throw new Error(`fixture has no ${blockType} block in a ${eventType} record`);
  };
  const toolUse = blockOf('assistant', 'tool_use');
  const toolResult = blockOf('user', 'tool_result');
  const result = events.find((event) => event.type === 'result');
  if (typeof result?.result !== 'string') throw new Error('fixture has no result record with a result string');
  return {
    toolUse: { id: toolUse.id, name: toolUse.name, input: toolUse.input },
    toolResultContent: toolResult.content,
    finalText: result.result,
  };
}
