/**
 * The LSP wire as a test sees it: every `lsp_request` the client makes, recorded
 * off the mocked `invoke`, plus answer control for the methods a test holds.
 *
 * Caller must declare `vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))`
 * at module scope in their test file before importing this helper. This module
 * installs its recorder through `vi.mocked(invoke).mockImplementation(...)`.
 */
import { vi } from 'vitest';
import { invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { deferred } from '../test-utils';

/** One LSP call as it reached the wire. `text` is the full text a didOpen or didChange carries. */
export type LspWireCall = { method: string; uri?: string; version?: number; text?: string };

type LspInvokeArgs = { method?: string; params?: string } | undefined;

/**
 * Record every LSP call's method/uri/version/text off the invoke mock.
 * `responses` supplies canned JSON payloads for request methods (initialize is
 * always answered, since the client parses its result).
 */
export function captureLspVersionCalls(responses: Record<string, unknown> = {}): LspWireCall[] {
  const calls: LspWireCall[] = [];
  vi.mocked(invoke).mockImplementation(async (_cmd: string, args?: InvokeArgs) => {
    const method = (args as LspInvokeArgs)?.method;
    if (!method) return undefined;
    const params = JSON.parse((args as LspInvokeArgs)?.params ?? '{}');
    calls.push({
      method,
      uri: params?.textDocument?.uri,
      version: params?.textDocument?.version,
      text: params?.textDocument?.text ?? params?.contentChanges?.[0]?.text,
    });
    if (method === 'initialize') return JSON.stringify({ capabilities: {} });
    if (method in responses) return JSON.stringify(responses[method]);
    return undefined;
  });
  return calls;
}

/** The most recent call of `method` for `uri` (versions are per document). */
export function lastCallFor(calls: LspWireCall[], method: string, uri: string): LspWireCall | undefined {
  return [...calls].reverse().find((c) => c.method === method && c.uri === uri);
}

/**
 * Hold every answer to `method` until the returned release is called. Each call
 * is still recorded the moment it is made. Wraps the recorder installed by
 * captureLspVersionCalls, so call it AFTER that.
 */
export function holdAnswersTo(method: string): () => void {
  const mockInvoke = vi.mocked(invoke);
  const recordAndAnswer = mockInvoke.getMockImplementation()!;
  const held = deferred<void>();
  mockInvoke.mockImplementation(async (cmd: string, args?: InvokeArgs) => {
    const answer = recordAndAnswer(cmd, args);
    if ((args as LspInvokeArgs)?.method === method) await held.promise;
    return answer;
  });
  return held.resolve;
}

/**
 * Reject every answer to `method` with the returned error. Each call is still
 * recorded the moment it is made. Wraps the recorder installed by
 * captureLspVersionCalls, so call it AFTER that.
 */
export function rejectAnswersTo(method: string): Error {
  const mockInvoke = vi.mocked(invoke);
  const recordAndAnswer = mockInvoke.getMockImplementation()!;
  const rejection = new Error(`${method} rejected by the test`);
  mockInvoke.mockImplementation(async (cmd: string, args?: InvokeArgs) => {
    const answer = recordAndAnswer(cmd, args);
    if ((args as LspInvokeArgs)?.method === method) throw rejection;
    return answer;
  });
  return rejection;
}

/** What the server holds for one open document: the text and version it last received. */
export type HeldDocument = { text?: string; version?: number };

/**
 * Replay the document notifications in wire order: the documents the server
 * ends up holding. A didChange to a document that is not open changes nothing,
 * as on the real server, which only logs it.
 */
export function serverDocuments(calls: LspWireCall[]): Map<string, HeldDocument> {
  const held = new Map<string, HeldDocument>();
  for (const { method, uri, text, version } of calls) {
    if (uri === undefined) continue;
    if (method === 'textDocument/didOpen') held.set(uri, { text, version });
    if (method === 'textDocument/didChange' && held.has(uri)) held.set(uri, { text, version });
    if (method === 'textDocument/didClose') held.delete(uri);
  }
  return held;
}

/** The documents the server is left holding. */
export function documentsLeftOpen(calls: LspWireCall[]): string[] {
  return [...serverDocuments(calls).keys()];
}

/** Every didClose of a document that was not open at that point (LSP 3.17: a close needs an open). */
export function closedWithoutOpen(calls: LspWireCall[]): string[] {
  const open = new Set<string>();
  const unopened: string[] = [];
  for (const { method, uri } of calls) {
    if (uri === undefined) continue;
    if (method === 'textDocument/didOpen') open.add(uri);
    if (method === 'textDocument/didClose' && !open.delete(uri)) unopened.push(uri);
  }
  return unopened;
}
