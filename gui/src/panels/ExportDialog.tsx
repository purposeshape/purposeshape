import { type Component, Show, createEffect, createSignal, on } from 'solid-js';
import { EXPORT_ERROR_KINDS, type ExportFailure, type ExportFormat } from '../types';
import styles from './ExportDialog.module.css';

export interface ExportDialogProps {
  open: boolean;
  exporting: boolean;
  /** The last attempt's failure, shown until the dialog closes or another attempt starts. */
  failure?: ExportFailure | null;
  onExport: (format: ExportFormat) => void;
  onClose: () => void;
}

const FAILURE_ID = 'export-dialog-failure';

const FOCUSABLE_SELECTOR = 'button:not([disabled]), select:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])';

export const ExportDialog: Component<ExportDialogProps> = (props) => {
  const [format, setFormat] = createSignal<ExportFormat>('step');
  let exportButton: HTMLButtonElement | undefined;

  // An attempt disables every control, and a browser then drops focus to <body>. When the
  // attempt ends with the dialog still open (it failed), focus goes back to Export for a retry,
  // so Escape and the Tab trap work again without a click.
  createEffect(
    on(
      () => props.exporting,
      (exporting, wasExporting) => {
        if (wasExporting && !exporting && exportButton?.isConnected) exportButton.focus();
      },
      { defer: true },
    ),
  );

  function setupFocusTrap(dialogEl: HTMLDivElement) {
    // Auto-focus the first focusable element (deferred to ensure DOM is ready)
    queueMicrotask(() => {
      const focusable = dialogEl.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR);
      if (focusable.length > 0) {
        focusable[0].focus();
      }
    });
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !props.exporting) {
      props.onClose();
      return;
    }

    if (e.key === 'Tab') {
      const overlay = e.currentTarget as HTMLElement;
      const dialog = overlay.querySelector('[role="dialog"]');
      if (!dialog) return;

      const focusable = dialog.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR);
      if (focusable.length === 0) return;

      const first = focusable[0];
      const last = focusable[focusable.length - 1];

      if (e.shiftKey) {
        if (document.activeElement === first) {
          e.preventDefault();
          last.focus();
        }
      } else {
        if (document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    }
  }

  return (
    <Show when={props.open}>
      <div
        class={styles.overlay}
        data-testid="export-dialog"
        onKeyDown={handleKeyDown}
        onClick={() => {
          if (!props.exporting) {
            props.onClose();
          }
        }}
      >
        <div
          ref={(el) => setupFocusTrap(el)}
          class={styles.dialog}
          role="dialog"
          aria-modal="true"
          aria-labelledby="export-dialog-title"
          aria-describedby={props.failure ? FAILURE_ID : undefined}
          onClick={(e) => e.stopPropagation()}
        >
          <h2 id="export-dialog-title" class={styles.title}>Export Geometry</h2>

          <Show when={props.exporting}>
            <div class={styles.progress} data-testid="export-progress">
              <span class={styles.spinner} data-testid="export-spinner" />
              Exporting...
            </div>
          </Show>

          <Show when={props.failure}>
            {(failure) => (
              <div id={FAILURE_ID} class={styles.failure} role="alert" data-testid="export-failure">
                <p class={styles.failureSummary}>
                  {failure().format.toUpperCase()} export to <code>{failure().path}</code> failed. No export was saved.
                </p>
                <p class={styles.failureDetail}>Details: {failure().detail}</p>
                <Show when={failure().kind === EXPORT_ERROR_KINDS.noProductBody}>
                  <div class={styles.failureGuidance} data-testid="export-failure-guidance">
                    <p>
                      Export saves the design's final body: the last body each structure declares, counting aux
                      bodies. A final body marked aux is left out, so there was nothing to export, even though an
                      earlier body may be visible. Export does not substitute a helper body, the whole view or
                      another file.
                    </p>
                    <ul>
                      <li>Declare the body you want to export last, after any aux bodies, then export again.</li>
                      <li>
                        If the design declares outputs (such as STLOutput or STEPOutput), run{' '}
                        <code>reify build &lt;file&gt; --out-dir &lt;dir&gt;</code> without <code>-o</code> to write
                        them; Export does not run them.
                      </li>
                    </ul>
                  </div>
                </Show>
              </div>
            )}
          </Show>

          <div class={styles.field}>
            <label class={styles.label} for="export-format-select">Format</label>
            <select
              id="export-format-select"
              class={styles.select}
              value={format()}
              disabled={props.exporting}
              onChange={(e) => setFormat(e.currentTarget.value as ExportFormat)}
            >
              <option value="step">STEP</option>
              <option value="stl">STL</option>
            </select>
          </div>

          <div class={styles.actions}>
            <button
              class={`${styles.button} ${styles.secondary}`}
              disabled={props.exporting}
              onClick={() => props.onClose()}
            >
              Cancel
            </button>
            <button
              ref={exportButton}
              class={`${styles.button} ${styles.primary}`}
              disabled={props.exporting}
              onClick={() => props.onExport(format())}
            >
              Export
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
};
