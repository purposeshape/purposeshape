import { describe, it, expect, vi } from 'vitest';
import { screen, fireEvent, waitFor, within } from '@solidjs/testing-library';
import { deferred, flushMacrotasks } from './test-utils';
import { EXPORT_ERROR_KINDS, ExportError, type ExportFormat } from '../types';

vi.mock('@tauri-apps/api/core', async () => (await import('./appHarness/moduleMocks')).tauriCoreMock());
vi.mock('@tauri-apps/api/event', async () => (await import('./appHarness/moduleMocks')).tauriEventMock());
vi.mock('../viewport', async () => (await import('./appHarness/renderStubs')).viewportStubModule());
vi.mock('../editor/Editor', async () => (await import('./appHarness/renderStubs')).editorStubModule());
vi.mock('../editor/FileTabs', async () => (await import('./appHarness/renderStubs')).fileTabsStubModule());
vi.mock('../bridge', async () => (await import('./appHarness/moduleMocks')).appBridgeMock());
vi.mock('../debug', async () => (await import('./appHarness/moduleMocks')).debugMock());
vi.mock('../stores/sidecarPersistence', async () => (await import('./appHarness/moduleMocks')).sidecarPersistenceMock());
vi.mock('../stores/viewPersistence', async (importOriginal) => (await import('./appHarness/moduleMocks')).viewPersistenceMock(await importOriginal()));

import App from '../App';
import * as bridge from '../bridge';
import './appHarness/harness';
import { renderAndWaitForReady } from './appHarness/harness';

const NO_PRODUCT_BODY_MESSAGE = 'Build error: all realized bodies are aux; no product geometry to export';

const noProductBody = () => new ExportError(EXPORT_ERROR_KINDS.noProductBody, NO_PRODUCT_BODY_MESSAGE);

/** Open the Export dialog from the toolbar. */
async function openExportDialog(): Promise<HTMLElement> {
  fireEvent.click(screen.getByText('Export'));
  return waitFor(() => screen.getByTestId('export-dialog'));
}

/** Click the dialog's Export button, choosing `format` first unless it is the default STEP. */
function clickExport(format: ExportFormat = 'step') {
  const dialog = screen.getByTestId('export-dialog');
  if (format !== 'step') {
    fireEvent.change(within(dialog).getByRole('combobox'), { target: { value: format } });
  }
  fireEvent.click(within(dialog).getByRole('button', { name: 'Export' }));
}

/** The dialog's failure alert, once it shows. */
function failureAlert(): Promise<HTMLElement> {
  return waitFor(() => within(screen.getByTestId('export-dialog')).getByTestId('export-failure'));
}

function errorToasts(): HTMLElement[] {
  return screen.queryAllByTestId('toast').filter((t) => t.dataset.type === 'error');
}

describe('App export failure (task 13044)', () => {
  it.each<ExportFormat>(['step', 'stl'])(
    'a refused %s export keeps the dialog open with an explained failure, and no error toast',
    async (format) => {
      vi.mocked(bridge.pickSavePath).mockResolvedValue(`/chosen/export.${format}`);
      vi.mocked(bridge.exportGeometry).mockRejectedValue(noProductBody());
      await renderAndWaitForReady();

      await openExportDialog();
      clickExport(format);

      const alert = await failureAlert();
      expect(alert.textContent).toContain(format.toUpperCase());
      expect(alert.textContent).toContain(`/chosen/export.${format}`);
      expect(alert.textContent).toContain(NO_PRODUCT_BODY_MESSAGE);
      expect(within(alert).getByTestId('export-failure-guidance')).toBeTruthy();
      expect(bridge.exportGeometry).toHaveBeenCalledWith(format, `/chosen/export.${format}`);
      expect(errorToasts()).toEqual([]);
    },
  );

  it('the failure outlasts the toast auto-dismiss window, on a clock installed before it lands', async () => {
    const pending = deferred<void>();
    vi.mocked(bridge.pickSavePath).mockResolvedValue('/chosen/export.step');
    vi.mocked(bridge.exportGeometry).mockReturnValueOnce(pending.promise);
    await renderAndWaitForReady();
    await openExportDialog();
    clickExport();
    await waitFor(() => expect(bridge.exportGeometry).toHaveBeenCalledTimes(1));

    // The fake clock goes in before the rejection lands, so any timer the failure
    // path schedules (the session's catch, the alert region's mount) is on it.
    // testing-library's waitFor polls on setTimeout, so it is not used below.
    vi.useFakeTimers();
    try {
      pending.reject(noProductBody());
      await vi.advanceTimersByTimeAsync(0);
      const dialog = screen.getByTestId('export-dialog');
      expect(within(dialog).getByTestId('export-failure').textContent).toContain(NO_PRODUCT_BODY_MESSAGE);

      await vi.advanceTimersByTimeAsync(10_000);

      const stillOpen = screen.getByTestId('export-dialog');
      expect(within(stillOpen).getByTestId('export-failure').textContent).toContain(NO_PRODUCT_BODY_MESSAGE);
      expect(errorToasts()).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('a successful retry closes the dialog and toasts the format and the path', async () => {
    vi.mocked(bridge.pickSavePath).mockResolvedValue('/chosen/export.step');
    vi.mocked(bridge.exportGeometry).mockRejectedValueOnce(noProductBody()).mockResolvedValueOnce(undefined);
    await renderAndWaitForReady();
    await openExportDialog();
    clickExport();
    await failureAlert();

    clickExport();

    await waitFor(() => {
      expect(bridge.pickSavePath).toHaveBeenCalledTimes(2);
      expect(screen.queryByTestId('export-dialog')).toBeNull();
      const success = screen.getAllByTestId('toast').find((t) => t.dataset.type === 'success');
      expect(success?.textContent).toContain('STEP');
      expect(success?.textContent).toContain('/chosen/export.step');
    });
  });

  it('cancelling the picker after a failure attempts nothing and keeps the failure', async () => {
    vi.mocked(bridge.pickSavePath).mockResolvedValueOnce('/chosen/export.step').mockResolvedValueOnce(null);
    vi.mocked(bridge.exportGeometry).mockRejectedValue(noProductBody());
    await renderAndWaitForReady();
    await openExportDialog();
    clickExport();
    await failureAlert();

    clickExport();
    await waitFor(() => expect(bridge.pickSavePath).toHaveBeenCalledTimes(2));
    await flushMacrotasks();

    expect(bridge.exportGeometry).toHaveBeenCalledTimes(1);
    const dialog = screen.getByTestId('export-dialog');
    expect(within(dialog).getByTestId('export-failure').textContent).toContain(NO_PRODUCT_BODY_MESSAGE);
  });

  it('closing the dialog dismisses the failure', async () => {
    vi.mocked(bridge.pickSavePath).mockResolvedValue('/chosen/export.step');
    vi.mocked(bridge.exportGeometry).mockRejectedValue(noProductBody());
    await renderAndWaitForReady();
    await openExportDialog();
    clickExport();
    await failureAlert();

    fireEvent.click(within(screen.getByTestId('export-dialog')).getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByTestId('export-dialog')).toBeNull();

    const reopened = await openExportDialog();
    expect(within(reopened).queryByTestId('export-failure')).toBeNull();
  });
});
