import { describe, it, expect, vi } from 'vitest';
import { createExportSession } from '../../app/exportSession';
import { EXPORT_ERROR_KINDS, ExportError, type ExportFormat } from '../../types';
import { deferred } from '../test-utils';

const NO_PRODUCT_BODY_MESSAGE = 'Build error: all realized bodies are aux; no product geometry to export';

function setup() {
  const notices: { message: string; type: 'success' | 'error' }[] = [];
  const pickSavePath = vi.fn<(defaultName: string, formatExtension: string) => Promise<string | null>>();
  const exportGeometry = vi.fn<(format: ExportFormat, path: string) => Promise<void>>();
  const session = createExportSession({
    pickSavePath,
    exportGeometry,
    notify: (message, type) => {
      notices.push({ message, type });
    },
  });
  return { session, pickSavePath, exportGeometry, notices };
}

/** A session whose dialog shows a no-product-body failure for a STEP export to /out/export.step. */
async function failedSession() {
  const s = setup();
  s.session.show();
  s.pickSavePath.mockResolvedValueOnce('/out/export.step');
  s.exportGeometry.mockRejectedValueOnce(new ExportError(EXPORT_ERROR_KINDS.noProductBody, NO_PRODUCT_BODY_MESSAGE));
  await s.session.run('step');
  return s;
}

describe('createExportSession', () => {
  it.each<ExportFormat>(['step', 'stl'])(
    'a refused %s export keeps the dialog open with the failure, and raises no toast',
    async (format) => {
      const { session, pickSavePath, exportGeometry, notices } = setup();
      session.show();
      pickSavePath.mockResolvedValueOnce(`/out/export.${format}`);
      exportGeometry.mockRejectedValueOnce(new ExportError(EXPORT_ERROR_KINDS.noProductBody, NO_PRODUCT_BODY_MESSAGE));

      await session.run(format);

      expect(pickSavePath).toHaveBeenCalledWith(`export.${format}`, format);
      expect(exportGeometry).toHaveBeenCalledWith(format, `/out/export.${format}`);
      expect(session.open()).toBe(true);
      expect(session.exporting()).toBe(false);
      expect(session.failure()).toEqual({
        format,
        path: `/out/export.${format}`,
        detail: NO_PRODUCT_BODY_MESSAGE,
        kind: EXPORT_ERROR_KINDS.noProductBody,
      });
      expect(notices).toEqual([]);
    },
  );

  it.each([
    ['an ExportError of kind failed', new ExportError(EXPORT_ERROR_KINDS.failed, 'Error writing /out/x.stl: Permission denied'), 'Error writing /out/x.stl: Permission denied', EXPORT_ERROR_KINDS.failed],
    ['a plain-string IPC failure', 'IPC channel closed', 'IPC channel closed', null],
  ])('%s is recorded as a failure of its own kind, not no-product-body', async (_name, rejected, detail, kind) => {
    const { session, pickSavePath, exportGeometry } = setup();
    session.show();
    pickSavePath.mockResolvedValueOnce('/out/x.stl');
    exportGeometry.mockRejectedValueOnce(rejected);

    await session.run('stl');

    expect(session.failure()).toEqual({ format: 'stl', path: '/out/x.stl', detail, kind });
    expect(session.open()).toBe(true);
  });

  it('a successful retry clears the failure, closes the dialog and toasts the format and path', async () => {
    const { session, pickSavePath, exportGeometry, notices } = await failedSession();
    pickSavePath.mockResolvedValueOnce('/out/retry.step');
    exportGeometry.mockResolvedValueOnce(undefined);

    await session.run('step');

    expect(session.failure()).toBeNull();
    expect(session.open()).toBe(false);
    expect(notices).toHaveLength(1);
    expect(notices[0].type).toBe('success');
    expect(notices[0].message).toContain('STEP');
    expect(notices[0].message).toContain('/out/retry.step');
  });

  it('a failure stays until the dialog closes or another attempt starts, however much time passes', async () => {
    const { session, pickSavePath, exportGeometry, notices } = setup();
    // The fake clock goes in before the attempt, so any timer the failure path
    // schedules is on it. failedSession() would run the attempt first.
    vi.useFakeTimers();
    try {
      session.show();
      pickSavePath.mockResolvedValueOnce('/out/export.step');
      exportGeometry.mockRejectedValueOnce(new ExportError(EXPORT_ERROR_KINDS.noProductBody, NO_PRODUCT_BODY_MESSAGE));
      await session.run('step');
      const before = session.failure();
      expect(before).not.toBeNull();

      vi.advanceTimersByTime(10_000);

      expect(session.failure()).toEqual(before);
      expect(session.open()).toBe(true);
      expect(notices).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('the failure is cleared once the next attempt starts', async () => {
    const { session, pickSavePath, exportGeometry } = await failedSession();
    const pending = deferred<void>();
    pickSavePath.mockResolvedValueOnce('/out/retry.step');
    exportGeometry.mockReturnValueOnce(pending.promise);

    const attempt = session.run('step');
    await vi.waitFor(() => expect(exportGeometry).toHaveBeenCalledTimes(2));

    expect(session.exporting()).toBe(true);
    expect(session.failure()).toBeNull();

    pending.resolve();
    await attempt;
    expect(session.exporting()).toBe(false);
  });

  it('cancelling the picker after a failure attempts nothing and keeps the failure', async () => {
    const { session, pickSavePath, exportGeometry } = await failedSession();
    const before = session.failure();
    pickSavePath.mockResolvedValueOnce(null);

    await session.run('step');

    expect(pickSavePath).toHaveBeenCalledTimes(2);
    expect(exportGeometry).toHaveBeenCalledTimes(1);
    expect(session.open()).toBe(true);
    expect(session.failure()).toEqual(before);
    expect(session.failure()).not.toBeNull();
  });

  it('a picker rejection toasts, attempts nothing and keeps any earlier failure', async () => {
    const { session, pickSavePath, exportGeometry, notices } = await failedSession();
    const before = session.failure();
    pickSavePath.mockRejectedValueOnce(new Error('Plugin not registered'));

    await session.run('stl');

    expect(notices).toHaveLength(1);
    expect(notices[0].type).toBe('error');
    expect(notices[0].message).toContain('Could not open save dialog');
    expect(notices[0].message).toContain('Plugin not registered');
    expect(exportGeometry).toHaveBeenCalledTimes(1);
    expect(session.open()).toBe(true);
    expect(session.failure()).toEqual(before);
  });

  it('close() hides the dialog and clears the failure; show() then opens it clean', async () => {
    const { session } = await failedSession();

    session.close();
    expect(session.open()).toBe(false);
    expect(session.failure()).toBeNull();

    session.show();
    expect(session.open()).toBe(true);
    expect(session.failure()).toBeNull();
  });

  it('toggle() opens a closed dialog and closes an open one, clearing its failure', async () => {
    const { session } = await failedSession();

    session.toggle();
    expect(session.open()).toBe(false);
    expect(session.failure()).toBeNull();

    session.toggle();
    expect(session.open()).toBe(true);
    expect(session.failure()).toBeNull();
  });

  it('a failure that lands after the dialog was closed mid-attempt re-opens it with that failure', async () => {
    const { session, pickSavePath, exportGeometry } = setup();
    const pending = deferred<void>();
    session.show();
    pickSavePath.mockResolvedValueOnce('/out/export.stl');
    exportGeometry.mockReturnValueOnce(pending.promise);

    const attempt = session.run('stl');
    await vi.waitFor(() => expect(exportGeometry).toHaveBeenCalledTimes(1));
    session.close();
    expect(session.open()).toBe(false);

    pending.reject(new ExportError(EXPORT_ERROR_KINDS.noProductBody, NO_PRODUCT_BODY_MESSAGE));
    await attempt;

    expect(session.open()).toBe(true);
    expect(session.failure()).toEqual({
      format: 'stl',
      path: '/out/export.stl',
      detail: NO_PRODUCT_BODY_MESSAGE,
      kind: EXPORT_ERROR_KINDS.noProductBody,
    });
  });
});
