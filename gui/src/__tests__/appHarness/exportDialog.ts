/**
 * Drives App's Export dialog from the toolbar, for the App-level suites that
 * exercise export. Assumes App is rendered and ready.
 */
import { fireEvent, screen, waitFor, within } from '@solidjs/testing-library';
import type { ExportFormat } from '../../types';

/** Open the Export dialog from the toolbar. */
export async function openExportDialog(): Promise<HTMLElement> {
  fireEvent.click(screen.getByText('Export'));
  return waitFor(() => screen.getByTestId('export-dialog'));
}

/** Click the dialog's Export button, choosing `format` first unless it is the default STEP. */
export function clickExport(format: ExportFormat = 'step'): void {
  const dialog = screen.getByTestId('export-dialog');
  if (format !== 'step') {
    fireEvent.change(within(dialog).getByRole('combobox'), { target: { value: format } });
  }
  fireEvent.click(within(dialog).getByRole('button', { name: 'Export' }));
}
