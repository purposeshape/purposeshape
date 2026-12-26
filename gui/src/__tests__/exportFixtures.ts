/**
 * The no-product-body export refusal as the frontend receives it, shared by the
 * suites that drive it through the bridge, the export session, the Export dialog
 * and App. gui/src-tauri/src/tests/export_error_tests.rs pins the engine's wording
 * against a real EngineSession; this copy only feeds the frontend.
 * No `.test.` segment, so vitest does not collect this module as a suite.
 */
import { EXPORT_ERROR_KINDS, ExportError } from '../types';

/** The `export` command's message when the export set holds no product body. */
export const NO_PRODUCT_BODY_MESSAGE = 'Build error: all realized bodies are aux; no product geometry to export';

/** A fresh exportGeometry rejection for an export set with no product body. */
export function noProductBodyError(): ExportError {
  return new ExportError(EXPORT_ERROR_KINDS.noProductBody, NO_PRODUCT_BODY_MESSAGE);
}
