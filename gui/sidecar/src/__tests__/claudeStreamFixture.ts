/**
 * Loader for the claude CLI stream fixtures under ./fixtures.
 *
 * Each fixture is a JSONL stream captured live from claude 2.1.347 run with
 * `--output-format stream-json --include-partial-messages` against a stub reify-debug stdio MCP
 * server. Only the host-specific parts are changed: hook records are dropped, the init record's
 * long lists are emptied, and paths, session ids, record uuids and thinking signatures are
 * replaced by neutral placeholders. A tool_result block always rides in a `user` record, never
 * in an `assistant` one. The CLI loads an MCP tool lazily, so the stream calls its built-in
 * ToolSearch before the reify-debug tool. The suites derive every tool's id, name, input and
 * result, and the final text, from the fixture's own records (toolRoundTripRecords), so a new
 * capture can replace a fixture file with no test edit.
 *
 * It reads through node:fs/promises because session.test.ts replaces 'node:fs' with a
 * virtual filesystem.
 */
import { readFile } from 'node:fs/promises';
import { REIFY_DEBUG_TOOL_PREFIX } from '../tool-surface.js';

/**
 * One MCP tool round trip: ToolSearch loads a tool reify-debug serves (reify_get_parameters),
 * the tool is called, then the final text.
 */
export const MCP_TOOL_ROUND_TRIP = 'claude-stream-mcp-tool-round-trip.jsonl';

/** The non-empty lines of a fixture stream, exactly as the CLI printed them. */
export async function readClaudeStreamFixture(fileName: string): Promise<string[]> {
  const raw = await readFile(new URL(`./fixtures/${fileName}`, import.meta.url), 'utf8');
  return raw.split('\n').filter((line) => line.trim() !== '');
}

/** One tool_use block of an assistant record and the content of the tool_result answering it. */
export interface ToolRoundTrip {
  /** Its id, its CLI-qualified name and its input. */
  toolUse: { id: string; name: string; input: Record<string, unknown> };
  /** The content of the tool_result block, in a user record, whose tool_use_id is toolUse.id. */
  resultContent: unknown;
}

/** What a tool round-trip fixture's own records say the sidecar must forward. */
export interface ToolRoundTripRecords {
  /** Every tool round trip, in the order the tool_use blocks appear. */
  roundTrips: ToolRoundTrip[];
  /** The one round trip whose tool reify-debug serves. */
  reifyDebug: ToolRoundTrip;
  /** The final answer, as the result record states it. */
  finalText: string;
}

/** Reads a tool round-trip fixture's records; throws naming the record a stream lacks. */
export function toolRoundTripRecords(lines: string[]): ToolRoundTripRecords {
  const events = lines.map((line) => JSON.parse(line));
  const blocksOf = (eventType: string, blockType: string) =>
    events
      .filter((event) => event.type === eventType && Array.isArray(event.message?.content))
      .flatMap((event) => event.message.content.filter((b: { type?: unknown }) => b.type === blockType));
  const toolResults = blocksOf('user', 'tool_result');
  const roundTrips = blocksOf('assistant', 'tool_use').map((toolUse): ToolRoundTrip => {
    const toolResult = toolResults.find((b: { tool_use_id?: unknown }) => b.tool_use_id === toolUse.id);
    if (toolResult === undefined) throw new Error(`fixture has no tool_result for tool_use ${toolUse.id}`);
    return { toolUse: { id: toolUse.id, name: toolUse.name, input: toolUse.input }, resultContent: toolResult.content };
  });
  const reifyDebug = roundTrips.filter((trip) => trip.toolUse.name.startsWith(REIFY_DEBUG_TOOL_PREFIX));
  if (reifyDebug.length !== 1) throw new Error(`fixture has ${reifyDebug.length} reify-debug tool_use blocks, not 1`);
  const result = events.find((event) => event.type === 'result');
  if (typeof result?.result !== 'string') throw new Error('fixture has no result record with a result string');
  return { roundTrips, reifyDebug: reifyDebug[0], finalText: result.result };
}
