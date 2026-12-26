/**
 * The Export dialog's lifecycle: open/close, one attempt at a time, and the last
 * attempt's failure, kept until the dialog closes or another attempt starts.
 */
import { createSignal, type Accessor } from 'solid-js';
import { EXPORT_ERROR_KINDS, ExportError, type ExportFailure, type ExportFormat } from '../types';
import { errorMessage } from '../utils/errorClassifier';

export interface ExportSessionDeps {
  pickSavePath(defaultName: string, formatExtension: string): Promise<string | null>;
  exportGeometry(format: ExportFormat, path: string): Promise<void>;
  notify(message: string, type: 'success' | 'error'): void;
}

export interface ExportSession {
  readonly open: Accessor<boolean>;
  readonly exporting: Accessor<boolean>;
  readonly failure: Accessor<ExportFailure | null>;
  show(): void;
  toggle(): void;
  close(): void;
  run(format: ExportFormat): Promise<void>;
}

function failureOf(format: ExportFormat, path: string, err: unknown): ExportFailure {
  return {
    format,
    path,
    detail: errorMessage(err),
    noProductBody: err instanceof ExportError && err.kind === EXPORT_ERROR_KINDS.noProductBody,
  };
}

export function createExportSession(deps: ExportSessionDeps): ExportSession {
  const [open, setOpen] = createSignal(false);
  const [exporting, setExporting] = createSignal(false);
  const [failure, setFailure] = createSignal<ExportFailure | null>(null);

  function show(): void {
    setOpen(true);
  }

  function close(): void {
    setOpen(false);
    setFailure(null);
  }

  async function run(format: ExportFormat): Promise<void> {
    if (exporting()) return;

    let path: string | null;
    try {
      path = await deps.pickSavePath(`export.${format}`, format);
    } catch (err) {
      deps.notify(`Could not open save dialog: ${errorMessage(err)}`, 'error');
      return;
    }
    // A cancelled picker attempted nothing, so any earlier failure stays.
    if (!path) return;

    setFailure(null);
    setExporting(true);
    try {
      await deps.exportGeometry(format, path);
      deps.notify(`Exported ${format.toUpperCase()} to ${path}`, 'success');
      setOpen(false);
    } catch (err) {
      setFailure(failureOf(format, path, err));
      // Re-open a dialog closed mid-attempt, so the failure is never invisible.
      setOpen(true);
    } finally {
      setExporting(false);
    }
  }

  return {
    open,
    exporting,
    failure,
    show,
    toggle: () => (open() ? close() : show()),
    close,
    run,
  };
}
