/**
 * The client half of the LSP document lifecycle: the order document
 * notifications reach the server, one version sequence per document, and
 * which documents the server holds open.
 *
 * Two rules order the wire:
 * - Opens and closes form one queue behind the server's initialization, each
 *   waiting for the one before. A close goes out only for a document the
 *   server holds, which the queue alone decides.
 * - A change goes out after every open and close queued before it, but is not
 *   itself part of the queue, so an unanswered change never holds back a
 *   later open or close.
 */
import type { LspClient } from './lspClient';
import { createDocumentVersions } from './documentVersions';
import { canonicalizeKey } from '../utils/pathUtils';

/** The part of the LSP client that moves documents. */
export type DocumentSyncClient = Pick<
  LspClient,
  'initialize' | 'initialized' | 'didOpen' | 'didChange' | 'didClose'
>;

/** Runs `request` once the server holds the text on screen, settling to its result. */
export type WhenServerIsCurrent = <T>(request: () => Promise<T>) => Promise<T>;

/**
 * Run `request` through `gate`, the mounted editor's, so the server has the
 * text on screen first. With no editor mounted there is no unsent typing, and
 * the request runs at once. Every request made outside the editor goes
 * through here, so the rule for "no editor yet" lives in one place.
 */
export function runWhenCurrent<T>(
  gate: WhenServerIsCurrent | undefined,
  request: () => Promise<T>,
): Promise<T> {
  return gate ? gate(request) : request();
}

export interface LspDocumentSessionOptions {
  /** The workspace folder handed to `initialize`; omit it for a lone file. */
  rootUri?: string;
  /** How long a change waits for more typing before it is sent. */
  debounceMs: number;
  /** Called once if the server cannot be initialized; the session then sends nothing. */
  onInitializeFailed: (err: unknown) => void;
}

export interface LspDocumentSession {
  /** Open `uri` on the server with `text`. */
  open(uri: string, text: string): void;
  /**
   * Note an edit to `uri`. `readText` is called when the debounced change goes
   * out, which may be after the editor has moved to another document, so it
   * must return `uri`'s text rather than whatever is on screen.
   */
  change(uri: string, readText: () => string): void;
  /** Send `text` for `uri` now, settling once the server has answered it. */
  changeNow(uri: string, text: string): Promise<void>;
  /** Close `uri` on the server, if it holds it, dropping that document's pending change. */
  close(uri: string): void;
  /**
   * Send the pending change now, then settle once the server has answered
   * every notification sent so far. Null when it already has.
   */
  syncForRequest(): Promise<void> | null;
  /** Run a position request once the server has the text on screen, sending any pending change first. */
  whenCurrent: WhenServerIsCurrent;
  /** The version last queued for `uri`, or undefined if it has none. */
  currentVersion(uri: string): number | undefined;
  /**
   * End the session: drop the pending change and close every document the
   * server holds. Nothing is sent after it. Settles once every notification
   * sent has been answered.
   */
  dispose(): Promise<void>;
}

type PendingChange = { uri: string; readText: () => string; timer: ReturnType<typeof setTimeout> };

export function createLspDocumentSession(
  client: DocumentSyncClient,
  options: LspDocumentSessionOptions,
): LspDocumentSession {
  const versions = createDocumentVersions();
  // Canonical key → the URI the server opened it under. Changed only inside queue links.
  const openOnServer = new Map<string, string>();
  // Every queue link and change not yet answered. track() logs a failure, so none rejects.
  const inFlight = new Set<Promise<void>>();
  let serverInitialized = false;
  let disposed = false;
  let pending: PendingChange | undefined;

  const track = (notification: Promise<void>, failure: string): Promise<void> => {
    const answered = notification.catch((err: unknown) => console.error(failure, err));
    inFlight.add(answered);
    void answered.then(() => inFlight.delete(answered));
    return answered;
  };

  const bootstrap = async (): Promise<void> => {
    try {
      await client.initialize(options.rootUri);
      await client.initialized();
      serverInitialized = true;
    } catch (err) {
      options.onInitializeFailed(err);
    }
  };

  let queue = track(bootstrap(), 'LSP onInitializeFailed error:');

  const serverAccepts = (): boolean => serverInitialized && !disposed;

  const enqueue = (link: () => Promise<void> | undefined, failure: string): void => {
    queue = track(queue.then(link), failure);
  };

  const sendChange = (uri: string, text: string): Promise<void> => {
    const version = versions.next(canonicalizeKey(uri));
    return track(
      queue.then(() => (serverAccepts() ? client.didChange(uri, text, version) : undefined)),
      'LSP didChange error:',
    );
  };

  const dropPending = (): void => {
    if (pending) clearTimeout(pending.timer);
    pending = undefined;
  };

  const sendPending = (): void => {
    if (!pending) return;
    const { uri, readText } = pending;
    dropPending();
    void sendChange(uri, readText());
  };

  const syncForRequest = (): Promise<void> | null => {
    if (disposed) return null;
    sendPending();
    if (inFlight.size === 0) return null;
    return Promise.all([...inFlight]).then(() => undefined);
  };

  // An arrow over closure state, never `this`, so it works handed around detached.
  const whenCurrent: WhenServerIsCurrent = (request) => {
    const synced = syncForRequest();
    return synced ? synced.then(request) : request();
  };

  return {
    open(uri, text) {
      if (disposed) return;
      const key = canonicalizeKey(uri);
      const version = versions.next(key);
      enqueue(() => {
        if (!serverAccepts()) return undefined;
        openOnServer.set(key, uri);
        return client.didOpen(uri, text, version);
      }, 'LSP didOpen error:');
    },

    change(uri, readText) {
      if (disposed) return;
      if (pending && canonicalizeKey(pending.uri) !== canonicalizeKey(uri)) sendPending();
      dropPending();
      pending = { uri, readText, timer: setTimeout(sendPending, options.debounceMs) };
    },

    changeNow(uri, text) {
      if (disposed) return Promise.resolve();
      return sendChange(uri, text);
    },

    close(uri) {
      if (disposed) return;
      const key = canonicalizeKey(uri);
      if (pending && canonicalizeKey(pending.uri) === key) dropPending();
      versions.forget(key);
      enqueue(() => {
        const opened = openOnServer.get(key);
        if (opened === undefined) return undefined;
        openOnServer.delete(key);
        return client.didClose(opened);
      }, 'LSP didClose error:');
    },

    syncForRequest,

    whenCurrent,

    currentVersion(uri) {
      return versions.current(canonicalizeKey(uri));
    },

    dispose() {
      if (!disposed) {
        disposed = true;
        dropPending();
        enqueue(() => {
          const closes = [...openOnServer.values()].map((opened) => client.didClose(opened));
          openOnServer.clear();
          return Promise.all(closes).then(() => undefined);
        }, 'LSP didClose error:');
      }
      return Promise.all([...inFlight]).then(() => undefined);
    },
  };
}
