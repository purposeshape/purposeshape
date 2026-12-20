import { describe, it, expect, vi } from 'vitest';
import { openInEngine, type EngineOpenDeps } from '../../app/openInEngine';
import type { PublishedState } from '../../types';
import { deferred, flushMacrotasks } from '../test-utils';

// The state is opaque to openInEngine: it hands the reply through untouched.
const reply = { revision: 1 } as unknown as PublishedState;

function setup() {
  const engineReply = deferred<PublishedState>();
  const deps = {
    openFileEngine: vi.fn((_path: string) => engineReply.promise),
    closeDocument: vi.fn(() => Promise.resolve()),
    notify: vi.fn(),
  } satisfies EngineOpenDeps;
  return { engineReply, deps, controller: new AbortController() };
}

describe('openInEngine', () => {
  it('resolves with the engine reply and closes nothing when the signal is never aborted', async () => {
    const { engineReply, deps, controller } = setup();

    const opened = openInEngine('/designs/bracket.ri', controller.signal, deps);
    expect(deps.openFileEngine).toHaveBeenCalledWith('/designs/bracket.ri');
    engineReply.resolve(reply);

    await expect(opened).resolves.toBe(reply);
    expect(deps.closeDocument).not.toHaveBeenCalled();
  });

  it('an abort while the engine is loading closes the document at once, behind the open', async () => {
    const { deps, controller } = setup();

    void openInEngine('/designs/bracket.ri', controller.signal, deps);
    controller.abort();

    expect(deps.closeDocument).toHaveBeenCalledTimes(1);
    expect(deps.closeDocument.mock.invocationCallOrder[0]).toBeGreaterThan(
      deps.openFileEngine.mock.invocationCallOrder[0],
    );
  });

  it('closes once however late the abandoned open replies', async () => {
    const { engineReply, deps, controller } = setup();

    const opened = openInEngine('/designs/bracket.ri', controller.signal, deps);
    controller.abort();
    engineReply.resolve(reply);

    await expect(opened).resolves.toBe(reply);
    await flushMacrotasks();
    expect(deps.closeDocument).toHaveBeenCalledTimes(1);
  });

  it('an abort after the open settled sends no close, so it cannot close a later document', async () => {
    const { engineReply, deps, controller } = setup();

    const opened = openInEngine('/designs/bracket.ri', controller.signal, deps);
    engineReply.resolve(reply);
    await opened;
    controller.abort();

    expect(deps.closeDocument).not.toHaveBeenCalled();
  });

  it('an abort after the open failed sends no close either', async () => {
    const { engineReply, deps, controller } = setup();

    const opened = openInEngine('/designs/bracket.ri', controller.signal, deps);
    engineReply.reject(new Error('engine failed'));
    await expect(opened).rejects.toThrow('engine failed');
    controller.abort();

    expect(deps.closeDocument).not.toHaveBeenCalled();
  });

  it('an already-aborted signal sends neither the open nor a close', async () => {
    const { deps, controller } = setup();
    controller.abort(new Error('abandoned'));

    await expect(openInEngine('/designs/bracket.ri', controller.signal, deps)).rejects.toThrow('abandoned');

    expect(deps.openFileEngine).not.toHaveBeenCalled();
    expect(deps.closeDocument).not.toHaveBeenCalled();
  });

  it('a close that fails is reported through notify, naming the cause', async () => {
    const { deps, controller } = setup();
    deps.closeDocument.mockRejectedValueOnce(new Error('engine gone'));

    void openInEngine('/designs/bracket.ri', controller.signal, deps);
    controller.abort();
    await flushMacrotasks();

    expect(deps.notify).toHaveBeenCalledTimes(1);
    expect(deps.notify).toHaveBeenCalledWith('Abandoned document not closed: engine gone');
  });
});
