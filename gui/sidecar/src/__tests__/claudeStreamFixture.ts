/**
 * Loader for the claude CLI stream fixtures under ./fixtures.
 *
 * Each fixture is a JSONL stream in the shape claude 2.1.x prints with
 * `--output-format stream-json --include-partial-messages`. It is assembled by hand, not
 * captured live, because an agent sandbox cannot log the CLI in. Its system, assistant and
 * result records copy the keys of a real run's records; its user/tool_result records copy
 * the shape the CLI writes to its persisted session transcripts, where a tool_result block
 * always rides in a `user` record and never in an `assistant` one. A later live capture can
 * replace a fixture file byte for byte.
 *
 * It reads through node:fs/promises because session.test.ts replaces 'node:fs' with a
 * virtual filesystem.
 */
import { readFile } from 'node:fs/promises';

/** One MCP tool round trip: a reify-debug tool_use, its tool_result, then the final text. */
export const MCP_TOOL_ROUND_TRIP = 'claude-stream-mcp-tool-round-trip.jsonl';

/** The non-empty lines of a fixture stream, exactly as the CLI would print them. */
export async function readClaudeStreamFixture(fileName: string): Promise<string[]> {
  const raw = await readFile(new URL(`./fixtures/${fileName}`, import.meta.url), 'utf8');
  return raw.split('\n').filter((line) => line.trim() !== '');
}
