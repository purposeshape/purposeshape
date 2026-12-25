/**
 * The LSP document session's contract, asserted on the wire: the order its
 * notifications reach the server, the version each carries, and which
 * documents the server is left holding. Driven over the real LSP client and a
 * mocked `invoke`. `await session.dispose()` is the drain marker: it settles
 * once every notification the session sent has been answered, and nothing is
 * sent after it.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { createLspClient } from '../editor/lspClient';
import {
  createLspDocumentSession,
  runWhenCurrent,
  type LspDocumentSession,
} from '../editor/lspDocumentSession';
import {
  captureLspVersionCalls,
  closedWithoutOpen,
  documentsLeftOpen,
  holdAnswersTo,
  lastCallFor,
  rejectAnswersTo,
  serverDocuments,
  type LspWireCall,
} from './test_utils/lspWire';

const DEBOUNCE_MS = 300;
const A = 'file:///project/src/a.ri';
const B = 'file:///project/src/b.ri';
const UNTITLED = 'file:///untitled.ri';
const SPACED = 'file:///project/src/hello world.ri';
const SPACED_ENCODED = 'file:///project/src/hello%20world.ri';

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

function startSession(onInitializeFailed = vi.fn<(err: unknown) => void>()) {
  const session = createLspDocumentSession(createLspClient(), {
    debounceMs: DEBOUNCE_MS,
    onInitializeFailed,
  });
  return { session, onInitializeFailed };
}

/** Run every promise chain that is not waiting on a held answer. */
async function settle(): Promise<void> {
  for (let i = 0; i < 50; i++) await Promise.resolve();
}

/** Whether `promise` has settled yet, readable at any later point. */
function watch(promise: Promise<void>): { settled: boolean } {
  const state = { settled: false };
  void promise.then(() => {
    state.settled = true;
  });
  return state;
}

const didOpen = (uri: string, version: number, text: string): LspWireCall => ({
  method: 'textDocument/didOpen',
  uri,
  version,
  text,
});
const didChange = (uri: string, version: number, text: string): LspWireCall => ({
  method: 'textDocument/didChange',
  uri,
  version,
  text,
});
const didClose = (uri: string): LspWireCall => ({ method: 'textDocument/didClose', uri });

const documentCalls = (calls: LspWireCall[]) => calls.filter((c) => c.method.startsWith('textDocument/'));
const changeCalls = (calls: LspWireCall[]) => calls.filter((c) => c.method === 'textDocument/didChange');

/** LSP 3.17: every close follows an open, and the session leaves nothing open. */
function expectEveryCloseOpenedAndNothingLeft(calls: LspWireCall[]): void {
  expect(closedWithoutOpen(calls)).toEqual([]);
  expect(documentsLeftOpen(calls)).toEqual([]);
}

/** Open `uri` and wait until the server has answered its didOpen. */
async function openAndAnswer(session: LspDocumentSession, calls: LspWireCall[], uri: string, text: string) {
  session.open(uri, text);
  await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didOpen', uri)).toBeDefined());
  await settle();
}

describe('LSP document session: bootstrap and versions', () => {
  it('sends no document notification before the server is initialized', async () => {
    const calls = captureLspVersionCalls();
    const answerInitialize = holdAnswersTo('initialize');
    const { session, onInitializeFailed } = startSession();

    session.open(A, 'a text');
    await settle();
    expect(calls).toEqual([{ method: 'initialize' }]);

    answerInitialize();
    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didOpen', A)).toBeDefined());
    expect(calls).toEqual([{ method: 'initialize' }, { method: 'initialized' }, didOpen(A, 1, 'a text')]);
    expect(onInitializeFailed).not.toHaveBeenCalled();

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('keeps one version sequence per document, restarted by a close', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();

    session.open(A, 'a1');
    expect(session.currentVersion(A)).toBe(1);
    void session.changeNow(A, 'a2');
    expect(session.currentVersion(A)).toBe(2);
    session.close(A);
    expect(session.currentVersion(A)).toBeUndefined();
    session.open(B, 'b1');
    expect(session.currentVersion(B)).toBe(1);
    session.close(B);
    session.open(A, 'a3');
    expect(session.currentVersion(A)).toBe(1);

    await vi.waitFor(() => expect(documentCalls(calls)).toHaveLength(6));
    await session.dispose();
    expect(documentCalls(calls)).toEqual([
      didOpen(A, 1, 'a1'),
      didChange(A, 2, 'a2'),
      didClose(A),
      didOpen(B, 1, 'b1'),
      didClose(B),
      didOpen(A, 1, 'a3'),
      didClose(A),
    ]);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('shares one counter between the two spellings of a URI', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();

    void session.changeNow(SPACED_ENCODED, 'renamed');
    session.open(SPACED, 'opened');
    expect(session.currentVersion(SPACED_ENCODED)).toBe(2);

    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didOpen', SPACED)).toBeDefined());
    await session.dispose();
    expect(lastCallFor(calls, 'textDocument/didChange', SPACED_ENCODED)!.version).toBe(1);
    expect(lastCallFor(calls, 'textDocument/didOpen', SPACED)!.version).toBe(2);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });
});

describe('LSP document session: changes', () => {
  it('sends a debounced change once, with the text read when it goes out', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    let text = 'first';
    session.change(A, () => text);
    vi.advanceTimersByTime(DEBOUNCE_MS / 2);
    text = 'second';
    session.change(A, () => text);
    vi.advanceTimersByTime(DEBOUNCE_MS - 1);
    await settle();
    expect(changeCalls(calls)).toEqual([]);

    text = 'at send time';
    vi.advanceTimersByTime(1);
    await settle();
    expect(changeCalls(calls)).toEqual([didChange(A, 2, 'at send time')]);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('a change to another document sends the pending one first', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    session.change(A, () => 'a edit');
    session.change(B, () => 'b edit');
    await settle();
    expect(changeCalls(calls)).toEqual([didChange(A, 2, 'a edit')]);

    vi.advanceTimersByTime(DEBOUNCE_MS);
    await settle();
    expect(changeCalls(calls)).toEqual([didChange(A, 2, 'a edit'), didChange(B, 1, 'b edit')]);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('closing a document drops its pending change without reading it', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    const readText = vi.fn(() => 'typed');
    session.change(A, readText);
    session.close(A);
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await session.dispose();

    expect(changeCalls(calls)).toEqual([]);
    expect(readText).not.toHaveBeenCalled();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('a change made before initialize is answered reaches the server after its didOpen (#8603)', async () => {
    const calls = captureLspVersionCalls();
    const answerInitialize = holdAnswersTo('initialize');
    const { session } = startSession();

    session.open(A, 'mount text');
    session.change(A, () => 'live text');
    vi.advanceTimersByTime(DEBOUNCE_MS);
    answerInitialize();
    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didChange', A)).toBeDefined());

    expect(session.currentVersion(A)).toBe(2);
    expect(serverDocuments(calls).get(A)).toEqual({ text: 'live text', version: 2 });
    expect(documentCalls(calls).map((c) => c.method)).toEqual([
      'textDocument/didOpen',
      'textDocument/didChange',
    ]);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });
});

describe('LSP document session: syncForRequest', () => {
  it('returns null when nothing is pending and every notification sent has been answered', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();

    session.open(A, 'a');
    void session.changeNow(A, 'b');
    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didChange', A)).toBeDefined());
    await settle();
    expect(session.syncForRequest()).toBeNull();

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('sends the pending change at once and settles when the server has answered it', async () => {
    const calls = captureLspVersionCalls();
    const answerDidChange = holdAnswersTo('textDocument/didChange');
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    session.change(A, () => 'typed');
    const synced = session.syncForRequest();
    expect(synced).not.toBeNull();
    const sync = watch(synced!);
    await settle();
    expect(changeCalls(calls)).toEqual([didChange(A, 2, 'typed')]);
    expect(sync.settled).toBe(false);

    answerDidChange();
    await synced;
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await settle();
    expect(changeCalls(calls)).toHaveLength(1);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('waits for a didOpen still queued behind initialize', async () => {
    const calls = captureLspVersionCalls();
    const answerInitialize = holdAnswersTo('initialize');
    const { session } = startSession();

    session.open(A, 'a');
    const synced = session.syncForRequest();
    expect(synced).not.toBeNull();
    let openedWhenSettled: boolean | undefined;
    void synced!.then(() => {
      openedWhenSettled = lastCallFor(calls, 'textDocument/didOpen', A) !== undefined;
    });
    await settle();
    expect(openedWhenSettled).toBeUndefined();

    answerInitialize();
    await synced;
    expect(openedWhenSettled).toBe(true);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('a held didChange answer does not hold back a later close and open', async () => {
    const calls = captureLspVersionCalls();
    const answerDidChange = holdAnswersTo('textDocument/didChange');
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    session.change(A, () => 'typed');
    const synced = session.syncForRequest()!;
    const sync = watch(synced);
    session.close(A);
    session.open(B, 'b');
    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didOpen', B)).toBeDefined());

    expect(sync.settled).toBe(false);
    expect(documentCalls(calls)).toEqual([
      didOpen(A, 1, 'a'),
      didChange(A, 2, 'typed'),
      didClose(A),
      didOpen(B, 1, 'b'),
    ]);

    answerDidChange();
    await synced;
    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });
});

describe('LSP document session: whenCurrent', () => {
  it('sends the pending change at once and runs the request only after the server has answered it', async () => {
    const calls = captureLspVersionCalls();
    const answerDidChange = holdAnswersTo('textDocument/didChange');
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    session.change(A, () => 'typed');
    // Handed around as a bare function, the way the editor publishes it.
    const { whenCurrent } = session;
    const request = vi.fn(async () => 'answer');
    const result = whenCurrent(request);
    await settle();
    expect(changeCalls(calls)).toEqual([didChange(A, 2, 'typed')]);
    expect(request).not.toHaveBeenCalled();

    answerDidChange();
    await expect(result).resolves.toBe('answer');
    expect(request).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await settle();
    expect(changeCalls(calls)).toHaveLength(1);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('runs the request at once when nothing is pending or unanswered', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');
    const sentBefore = calls.length;

    const request = vi.fn(async () => 42);
    const result = session.whenCurrent(request);
    expect(request).toHaveBeenCalledTimes(1);
    await expect(result).resolves.toBe(42);
    expect(calls).toHaveLength(sentBefore);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('still runs the request after dispose, and sends nothing', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');
    session.change(A, () => 'typed');
    await session.dispose();
    const sentBefore = calls.length;

    const request = vi.fn(async () => 'after');
    await expect(session.whenCurrent(request)).resolves.toBe('after');
    expect(request).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await settle();
    expect(calls).toHaveLength(sentBefore);
    expect(changeCalls(calls)).toEqual([]);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('rejects with the error the request rejects with', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    const failure = new Error('request failed');
    session.change(A, () => 'typed');
    await expect(session.whenCurrent(() => Promise.reject(failure))).rejects.toBe(failure);
    await expect(session.whenCurrent(() => Promise.reject(failure))).rejects.toBe(failure);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });
});

describe('runWhenCurrent: a request made outside the editor', () => {
  it('goes through the mounted editor\'s gate, so the pending change is answered first', async () => {
    const calls = captureLspVersionCalls();
    const answerDidChange = holdAnswersTo('textDocument/didChange');
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');
    session.change(A, () => 'typed');

    const request = vi.fn(async () => 'answer');
    const result = runWhenCurrent(session.whenCurrent, request);
    await settle();
    expect(changeCalls(calls)).toEqual([didChange(A, 2, 'typed')]);
    expect(request).not.toHaveBeenCalled();

    answerDidChange();
    await expect(result).resolves.toBe('answer');
    expect(request).toHaveBeenCalledTimes(1);

    await session.dispose();
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('runs the request at once when no editor is mounted', async () => {
    const request = vi.fn(async () => 7);
    const result = runWhenCurrent(undefined, request);
    expect(request).toHaveBeenCalledTimes(1);
    await expect(result).resolves.toBe(7);
  });
});

describe('LSP document session: a close needs an open (#8604)', () => {
  it('dispose before initialize is answered sends no document notification', async () => {
    const calls = captureLspVersionCalls();
    const answerInitialize = holdAnswersTo('initialize');
    const { session } = startSession();

    session.open(A, 'a');
    const disposed = session.dispose();
    answerInitialize();
    await disposed;

    expect(documentCalls(calls)).toEqual([]);
  });

  it('dispose during a switch closes only the document that was opened', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');
    const answerDidClose = holdAnswersTo('textDocument/didClose');

    session.close(A);
    session.open(B, 'b');
    const disposed = session.dispose();
    await settle();
    expect(lastCallFor(calls, 'textDocument/didClose', A)).toBeDefined();
    answerDidClose();
    await disposed;

    expect(documentCalls(calls)).toEqual([didOpen(A, 1, 'a'), didClose(A)]);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('a failed initialize leaves the session inert', async () => {
    const calls = captureLspVersionCalls();
    const rejection = rejectAnswersTo('initialize');
    const { session, onInitializeFailed } = startSession();

    session.open(A, 'a');
    session.change(A, () => 'typed');
    void session.changeNow(A, 'renamed');
    session.close(A);
    session.open(B, 'b');
    await session.dispose();
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await settle();

    expect(calls).toEqual([{ method: 'initialize' }]);
    expect(onInitializeFailed).toHaveBeenCalledTimes(1);
    expect(onInitializeFailed).toHaveBeenCalledWith(rejection);
  });

  it('an onInitializeFailed that throws still leaves the session inert and every sync settling', async () => {
    const calls = captureLspVersionCalls();
    rejectAnswersTo('initialize');
    const { session } = startSession(
      vi.fn(() => {
        throw new Error('onInitializeFailed threw');
      }),
    );

    session.open(A, 'a');
    await expect(session.syncForRequest()).resolves.toBeUndefined();
    session.open(B, 'b');
    await expect(session.syncForRequest()).resolves.toBeUndefined();
    expect(session.syncForRequest()).toBeNull();
    await session.dispose();

    expect(calls).toEqual([{ method: 'initialize' }]);
  });

  it('closing a document that was never opened sends nothing', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();

    session.close(UNTITLED);
    await openAndAnswer(session, calls, A, 'a');
    await session.dispose();

    expect(calls).toEqual([
      { method: 'initialize' },
      { method: 'initialized' },
      didOpen(A, 1, 'a'),
      didClose(A),
    ]);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('dispose settles only once every notification sent before it has been answered', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');
    const answerDidChange = holdAnswersTo('textDocument/didChange');

    void session.changeNow(A, 'renamed');
    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didChange', A)).toBeDefined());
    const disposed = session.dispose();
    const disposal = watch(disposed);
    await vi.waitFor(() => expect(lastCallFor(calls, 'textDocument/didClose', A)).toBeDefined());
    await settle();
    expect(disposal.settled).toBe(false);

    answerDidChange();
    await disposed;
    expect(documentCalls(calls)).toEqual([didOpen(A, 1, 'a'), didChange(A, 2, 'renamed'), didClose(A)]);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });

  it('dispose closes what the server holds, drops a pending change, and ends the session', async () => {
    const calls = captureLspVersionCalls();
    const { session } = startSession();
    await openAndAnswer(session, calls, A, 'a');

    session.change(A, () => 'typed');
    const disposed = session.dispose();
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await disposed;

    session.open(B, 'b');
    session.change(B, () => 'b typed');
    await session.changeNow(B, 'b renamed');
    vi.advanceTimersByTime(DEBOUNCE_MS);
    await settle();

    expect(documentCalls(calls)).toEqual([didOpen(A, 1, 'a'), didClose(A)]);
    expectEveryCloseOpenedAndNothingLeft(calls);
  });
});
