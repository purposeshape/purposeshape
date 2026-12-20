/**
 * The engine stage of a document open. The backend cannot recall an
 * open_file_engine once it is sent, so an abandon while it runs queues a
 * close_document behind it: the engine then ends with no document and no
 * watcher, as the frontend does. The close is sent at the abandon, not when the
 * open replies, so it is queued ahead of any later open and can never close a
 * document opened since. An abandon before the request is sent sends neither
 * the open nor a close. A close that fails is reported through `notify`; the
 * abandoned document is then still in the backend.
 */
import type { PublishedState } from '../types';
import { errorMessage } from '../utils/errorClassifier';

export interface EngineOpenDeps {
  openFileEngine(path: string): Promise<PublishedState>;
  closeDocument(): Promise<void>;
  /** Report a non-fatal problem to the user. */
  notify(message: string): void;
}

/**
 * Open `path` in the engine and resolve with its published state. Rejects with
 * the signal's reason, sending nothing, when `signal` is already aborted; the
 * reply of an open the signal aborts mid-flight is the caller's to drop.
 */
export async function openInEngine(
  path: string,
  signal: AbortSignal,
  deps: EngineOpenDeps,
): Promise<PublishedState> {
  signal.throwIfAborted();
  const closeAbandoned = () => {
    deps.closeDocument().catch((err) => deps.notify(`Abandoned document not closed: ${errorMessage(err)}`));
  };
  signal.addEventListener('abort', closeAbandoned, { once: true });
  try {
    return await deps.openFileEngine(path);
  } finally {
    signal.removeEventListener('abort', closeAbandoned);
  }
}
