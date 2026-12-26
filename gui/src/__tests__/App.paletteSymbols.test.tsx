/**
 * The symbol palette's documentSymbol request, made by App rather than by the
 * Editor, goes through the gate the mounted Editor hands App: the server
 * answers it against the text on screen, never against text a debounced
 * didChange has not yet sent.
 *
 * The App harness renders the Editor stub, which does not read `lspGateRef`,
 * so this file spies on the stub's export for the duration of each test: the
 * spy records the prop App passes and then renders the stub unchanged. The
 * gate handed to App is a real LspDocumentSession's `whenCurrent`, holding an
 * unsent edit, which is what the Editor's own session holds right after typing.
 */
import { describe, it, expect, vi, afterEach } from 'vitest';
import { fireEvent, waitFor } from '@solidjs/testing-library';
import type { InvokeArgs } from '@tauri-apps/api/core';
import { published } from './test_utils/publishedState';

vi.mock('@tauri-apps/api/core', async () => (await import('./appHarness/moduleMocks')).tauriCoreMock());
vi.mock('@tauri-apps/api/event', async () => (await import('./appHarness/moduleMocks')).tauriEventMock());
vi.mock('../viewport', async () => (await import('./appHarness/renderStubs')).viewportStubModule());
vi.mock('../editor/Editor', async () => (await import('./appHarness/renderStubs')).editorStubModule());
vi.mock('../editor/FileTabs', async () => (await import('./appHarness/renderStubs')).fileTabsStubModule());
vi.mock('../bridge', async () => (await import('./appHarness/moduleMocks')).appBridgeMock());
vi.mock('../debug', async () => (await import('./appHarness/moduleMocks')).debugMock());
vi.mock('../stores/sidecarPersistence', async () => (await import('./appHarness/moduleMocks')).sidecarPersistenceMock());
vi.mock('../stores/viewPersistence', async (importOriginal) => (await import('./appHarness/moduleMocks')).viewPersistenceMock(await importOriginal()));

import { invoke } from '@tauri-apps/api/core';
import * as bridge from '../bridge';
import * as editorModule from '../editor/Editor';
import { createLspClient } from '../editor/lspClient';
import { createLspDocumentSession, type WhenServerIsCurrent } from '../editor/lspDocumentSession';
import { pathToUri } from '../utils/pathUtils';
import './appHarness/harness';
import { oneFileState, renderAndWaitForReady } from './appHarness/harness';
import { TAURI_CORE_DEFAULTS } from './appHarness/moduleMocks';
import { EditorStub } from './appHarness/renderStubs';

const DEBOUNCE_MS = 300;

type LspCall = { method: string; text?: string };

/** Record every lsp_request off the invoke mock; every other command keeps its harness default. */
function recordLspCalls(): LspCall[] {
  const calls: LspCall[] = [];
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: InvokeArgs) => {
    if (cmd !== 'lsp_request') return TAURI_CORE_DEFAULTS.invoke();
    const { method, params } = args as { method: string; params?: string };
    const parsed = JSON.parse(params ?? '{}');
    calls.push({ method, text: parsed?.contentChanges?.[0]?.text });
    if (method === 'initialize') return JSON.stringify({ capabilities: {} });
    if (method === 'textDocument/documentSymbol') return JSON.stringify([]);
    return 'null';
  });
  return calls;
}

/** Render App, returning the gate setter App passed the Editor. */
async function renderCapturingGateRef(): Promise<(gate: WhenServerIsCurrent) => void> {
  let gateRef: ((gate: WhenServerIsCurrent) => void) | undefined;
  vi.spyOn(editorModule, 'Editor').mockImplementation((props) => {
    gateRef = props.lspGateRef;
    return EditorStub(props);
  });
  await renderAndWaitForReady();
  expect(gateRef, 'App passes the Editor an lspGateRef').toBeTypeOf('function');
  return gateRef!;
}

describe('App symbol palette: documentSymbol goes through the Editor gate', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it('sends the unsent edit before the palette asks for symbols', async () => {
    vi.mocked(bridge.getInitialState).mockResolvedValue(published(oneFileState()));
    const calls = recordLspCalls();
    const gateRef = await renderCapturingGateRef();

    const uri = pathToUri('/project/bracket.ri');
    const session = createLspDocumentSession(createLspClient(), {
      debounceMs: DEBOUNCE_MS,
      onInitializeFailed: () => {},
    });
    session.open(uri, 'structure Bracket {}');
    await waitFor(() => expect(calls.some((c) => c.method === 'textDocument/didOpen')).toBe(true));
    gateRef(session.whenCurrent);

    // Only the test advances the clock from here, so the debounced didChange
    // cannot go out by itself: the palette's request is what pushes it out.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const EDITED = 'structure Bracket { param width = 1 mm }';
    session.change(uri, () => EDITED);

    fireEvent.keyDown(document, { key: 'o', ctrlKey: true, shiftKey: true });

    await waitFor(() => expect(calls.some((c) => c.method === 'textDocument/documentSymbol')).toBe(true));
    const edit = calls.findIndex((c) => c.method === 'textDocument/didChange' && c.text === EDITED);
    const symbols = calls.findIndex((c) => c.method === 'textDocument/documentSymbol');
    expect(edit).toBeGreaterThanOrEqual(0);
    expect(edit).toBeLessThan(symbols);

    await session.dispose();
  });
});
