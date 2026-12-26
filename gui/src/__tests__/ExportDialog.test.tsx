import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { ExportDialog } from '../panels/ExportDialog';
import { EXPORT_ERROR_KINDS, type ExportFailure } from '../types';
import { NO_PRODUCT_BODY_MESSAGE } from './exportFixtures';

describe('ExportDialog', () => {
  it('renders modal with data-testid="export-dialog" when open=true', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    expect(screen.getByTestId('export-dialog')).toBeTruthy();
  });

  it('is not in DOM when open=false', () => {
    render(() => (
      <ExportDialog open={false} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    expect(screen.queryByTestId('export-dialog')).toBeNull();
  });

  it('format selector has only STEP and STL options (no 3MF)', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const select = screen.getByTestId('export-dialog').querySelector('select')!;
    const options = Array.from(select.querySelectorAll('option'));
    const values = options.map((o) => o.value);
    expect(values).toContain('step');
    expect(values).toContain('stl');
    expect(values).not.toContain('3mf');
    expect(values).toHaveLength(2);
  });

  it('default selected format is "step"', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const select = screen.getByTestId('export-dialog').querySelector('select') as HTMLSelectElement;
    expect(select.value).toBe('step');
  });

  it('clicking Export button calls onExport(selectedFormat)', () => {
    const onExport = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={onExport} onClose={vi.fn()} />
    ));
    fireEvent.click(screen.getByText('Export'));
    expect(onExport).toHaveBeenCalledWith('step');
  });

  it('clicking Cancel calls onClose', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={onClose} />
    ));
    fireEvent.click(screen.getByText('Cancel'));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('changing format selector updates selection', () => {
    const onExport = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={onExport} onClose={vi.fn()} />
    ));
    const select = screen.getByTestId('export-dialog').querySelector('select')!;
    fireEvent.change(select, { target: { value: 'stl' } });
    fireEvent.click(screen.getByText('Export'));
    expect(onExport).toHaveBeenCalledWith('stl');
  });

  it('shows progress indicator when exporting=true prop set', () => {
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    expect(screen.getByTestId('export-progress')).toBeTruthy();
  });

  it('Export button is disabled when exporting=true', () => {
    const onExport = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={onExport} onClose={vi.fn()} />
    ));
    const exportBtn = screen.getByText('Export') as HTMLButtonElement;
    expect(exportBtn.disabled).toBe(true);
    fireEvent.click(exportBtn);
    expect(onExport).not.toHaveBeenCalled();
  });

  it('Cancel button is disabled when exporting=true', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={vi.fn()} onClose={onClose} />
    ));
    const cancelBtn = screen.getByText('Cancel') as HTMLButtonElement;
    expect(cancelBtn.disabled).toBe(true);
    fireEvent.click(cancelBtn);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('Export button is enabled when exporting=false', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const exportBtn = screen.getByText('Export') as HTMLButtonElement;
    expect(exportBtn.disabled).toBe(false);
  });

  it('format selector is disabled when exporting=true', () => {
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const select = screen.getByTestId('export-dialog').querySelector('select') as HTMLSelectElement;
    expect(select.disabled).toBe(true);
  });

  // ── ARIA attributes (E-4) ──────────────────────────────────────────

  it('inner dialog div has role="dialog"', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const dialog = screen.getByRole('dialog');
    expect(dialog).toBeTruthy();
  });

  it('inner dialog div has aria-modal="true"', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const dialog = screen.getByRole('dialog');
    expect(dialog.getAttribute('aria-modal')).toBe('true');
  });

  it('inner dialog div has aria-labelledby matching the title element id', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const dialog = screen.getByRole('dialog');
    const labelledBy = dialog.getAttribute('aria-labelledby');
    expect(labelledBy).toBeTruthy();
    const title = document.getElementById(labelledBy!);
    expect(title).toBeTruthy();
    expect(title!.textContent).toBe('Export Geometry');
  });

  // ── Label-select association (E-5) ─────────────────────────────────

  it('label for attribute matches the select element id', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const label = screen.getByText('Format');
    const forAttr = label.getAttribute('for');
    expect(forAttr).toBeTruthy();
    const select = document.getElementById(forAttr!) as HTMLSelectElement;
    expect(select).toBeTruthy();
    expect(select.tagName).toBe('SELECT');
  });

  // ── Escape key closes dialog (E-2) ────────────────────────────────

  it('pressing Escape calls onClose when not exporting', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={onClose} />
    ));
    const overlay = screen.getByTestId('export-dialog');
    fireEvent.keyDown(overlay, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('pressing Escape does NOT call onClose when exporting', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={vi.fn()} onClose={onClose} />
    ));
    const overlay = screen.getByTestId('export-dialog');
    fireEvent.keyDown(overlay, { key: 'Escape' });
    expect(onClose).not.toHaveBeenCalled();
  });

  // ── Overlay click dismiss (E-3) ───────────────────────────────────

  it('clicking overlay background calls onClose', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={onClose} />
    ));
    const overlay = screen.getByTestId('export-dialog');
    fireEvent.click(overlay);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('clicking inside dialog does NOT call onClose', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={onClose} />
    ));
    const dialog = screen.getByRole('dialog');
    fireEvent.click(dialog);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('clicking overlay does NOT call onClose when exporting', () => {
    const onClose = vi.fn();
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={vi.fn()} onClose={onClose} />
    ));
    const overlay = screen.getByTestId('export-dialog');
    fireEvent.click(overlay);
    expect(onClose).not.toHaveBeenCalled();
  });

  // ── Focus trap (E-1) ──────────────────────────────────────────────

  it('focuses the first focusable element when dialog opens', async () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    // Wait for the queued microtask that sets initial focus
    await new Promise<void>((r) => queueMicrotask(r));
    const select = document.getElementById('export-format-select');
    expect(document.activeElement).toBe(select);
  });

  it('Tab on last focusable element cycles to first', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const exportBtn = screen.getByText('Export');
    exportBtn.focus();
    fireEvent.keyDown(exportBtn, { key: 'Tab' });
    const select = document.getElementById('export-format-select');
    expect(document.activeElement).toBe(select);
  });

  it('Shift+Tab on first focusable element cycles to last', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const select = document.getElementById('export-format-select')!;
    select.focus();
    fireEvent.keyDown(select, { key: 'Tab', shiftKey: true });
    const exportBtn = screen.getByText('Export');
    expect(document.activeElement).toBe(exportBtn);
  });

  it('puts focus back on Export when an attempt ends with the dialog still open', () => {
    const [exporting, setExporting] = createSignal(false);
    render(() => (
      <ExportDialog open={true} exporting={exporting()} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const exportBtn = screen.getByRole('button', { name: 'Export' });
    exportBtn.focus();

    // A browser's focus fixup drops focus from the button to <body> once it is disabled. jsdom
    // neither does that nor blurs a disabled element, so drop focus first, then disable.
    exportBtn.blur();
    setExporting(true);
    expect(document.activeElement).toBe(document.body);

    setExporting(false);

    expect(document.activeElement).toBe(exportBtn);
    expect(screen.getByRole('dialog').contains(document.activeElement)).toBe(true);
  });

  // ── Format persistence across open/close (E-7) ──────────────────

  it('format selection persists across close/reopen', () => {
    const [open, setOpen] = createSignal(true);
    render(() => (
      <ExportDialog open={open()} exporting={false} onExport={vi.fn()} onClose={() => setOpen(false)} />
    ));

    // Change format to stl
    const select = screen.getByTestId('export-dialog').querySelector('select')!;
    fireEvent.change(select, { target: { value: 'stl' } });
    expect((select as HTMLSelectElement).value).toBe('stl');

    // Close the dialog
    setOpen(false);
    expect(screen.queryByTestId('export-dialog')).toBeNull();

    // Reopen the dialog
    setOpen(true);
    const selectAfter = screen.getByTestId('export-dialog').querySelector('select') as HTMLSelectElement;
    expect(selectAfter.value).toBe('stl');
  });

  // ── CSS spinner (E-8) ─────────────────────────────────────────────

  it('shows a spinner element when exporting', () => {
    render(() => (
      <ExportDialog open={true} exporting={true} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    const spinner = screen.getByTestId('export-spinner');
    expect(spinner).toBeTruthy();
  });

  it('does not show spinner when not exporting', () => {
    render(() => (
      <ExportDialog open={true} exporting={false} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    expect(screen.queryByTestId('export-spinner')).toBeNull();
  });
});

describe('ExportDialog failure state', () => {
  const NO_PRODUCT_BODY: ExportFailure = {
    format: 'step',
    path: '/out/export.step',
    detail: NO_PRODUCT_BODY_MESSAGE,
    kind: EXPORT_ERROR_KINDS.noProductBody,
  };
  const WRITE_FAILURE: ExportFailure = {
    format: 'stl',
    path: '/out/x.stl',
    detail: 'Error writing /out/x.stl: Permission denied',
    kind: EXPORT_ERROR_KINDS.failed,
  };

  function renderWith(failure: ExportFailure | null | undefined) {
    render(() => (
      <ExportDialog open={true} exporting={false} failure={failure} onExport={vi.fn()} onClose={vi.fn()} />
    ));
    return screen.getByRole('dialog');
  }

  it('shows the failure as an alert inside the dialog naming the format, the path and the detail', () => {
    const dialog = renderWith(NO_PRODUCT_BODY);

    const alert = within(dialog).getByRole('alert');
    expect(alert.dataset.testid).toBe('export-failure');
    expect(alert.textContent).toContain('STEP');
    expect(alert.textContent).toContain('/out/export.step');
    expect(alert.textContent).toContain('No export was saved');
    expect(alert.textContent).toContain(NO_PRODUCT_BODY.detail);
    expect(alert.id).not.toBe('');
    expect(dialog.getAttribute('aria-describedby')).toBe(alert.id);
  });

  it('explains the final-body rule and the recoveries only for a no-product-body failure', () => {
    const dialog = renderWith(NO_PRODUCT_BODY);

    const guidance = within(dialog).getByTestId('export-failure-guidance');
    expect(guidance.textContent).toContain('last');
    expect(guidance.textContent).toContain('reify build');
    expect(guidance.textContent).toContain('--out-dir');
  });

  it('a failure of another kind names the format, the path and the detail, with no guidance', () => {
    const dialog = renderWith(WRITE_FAILURE);

    const alert = within(dialog).getByTestId('export-failure');
    expect(alert.textContent).toContain('STL');
    expect(alert.textContent).toContain('/out/x.stl');
    expect(alert.textContent).toContain(WRITE_FAILURE.detail);
    expect(within(dialog).queryByTestId('export-failure-guidance')).toBeNull();
  });

  it('the guidance text does not depend on the requested format', () => {
    const guidanceFor = (failure: ExportFailure) => {
      const { unmount } = render(() => (
        <ExportDialog open={true} exporting={false} failure={failure} onExport={vi.fn()} onClose={vi.fn()} />
      ));
      const text = screen.getByTestId('export-failure-guidance').textContent;
      unmount();
      return text;
    };

    const stepGuidance = guidanceFor(NO_PRODUCT_BODY);
    const stlGuidance = guidanceFor({ ...NO_PRODUCT_BODY, format: 'stl', path: '/out/export.stl' });

    expect(stepGuidance).not.toBe('');
    expect(stlGuidance).toBe(stepGuidance);
  });

  it.each([
    ['null', null],
    ['omitted', undefined],
  ])('with the failure %s there is no alert and no aria-describedby', (_name, failure) => {
    const dialog = renderWith(failure);

    expect(within(dialog).queryByRole('alert')).toBeNull();
    expect(dialog.hasAttribute('aria-describedby')).toBe(false);
  });

  it('the failure region stays rendered past the toast auto-dismiss window', () => {
    // The fake clock goes in before render, so a timer the region schedules on mount is on it.
    vi.useFakeTimers();
    try {
      const dialog = renderWith(NO_PRODUCT_BODY);
      const alert = within(dialog).getByRole('alert');

      vi.advanceTimersByTime(10_000);

      expect(within(dialog).getByRole('alert')).toBe(alert);
      expect(within(dialog).getByTestId('export-failure-guidance')).toBeTruthy();
      expect(dialog.getAttribute('aria-describedby')).toBe(alert.id);
    } finally {
      vi.useRealTimers();
    }
  });

  it('the failure adds no focusable element: Tab on Export still cycles to the format select', () => {
    const dialog = renderWith(NO_PRODUCT_BODY);

    const exportBtn = within(dialog).getByRole('button', { name: 'Export' });
    exportBtn.focus();
    fireEvent.keyDown(exportBtn, { key: 'Tab' });

    expect(document.activeElement).toBe(document.getElementById('export-format-select'));
  });
});
