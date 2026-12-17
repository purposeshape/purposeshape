#!/usr/bin/env python3
"""Construct ratchets for trampoline decode and result build.

PRD docs/prds/v0_6/trampoline-decode-and-result-build.md §4 C6; engine in
tests/infra/rust_construct_ratchet.py, whose contract suite is
tests/infra/test_rust_construct_ratchet.py. The discovered member is the wrapper
tests/infra/test_trampoline_decode_ratchet.sh. Later S15 leaves add their rows to
this file. Run this file directly to print each row's measured count.
"""

import re
import sys
import unittest
from pathlib import Path
from typing import NamedTuple

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]

sys.path.insert(0, str(INFRA_DIR))

import rust_construct_ratchet as rcr  # noqa: E402
from rust_construct_ratchet_fixtures import (  # noqa: E402
    TempRoot, appended_sample, cfg_test_module, reverted_edit, rust_fn, write_file)

RUST_SOURCES = "crates/*/src/**/*.rs"
GUI_SOURCES = "gui/src-tauri/src/**/*.rs"

IR_AND_CTOR_PATH = (
    "crates/reify-ir/",
    "crates/reify-compiler/src/expr.rs",
    "crates/reify-compiler/src/auto_type_param.rs",
    "crates/reify-expr/src/lib.rs",
)
TEST_ONLY = (
    "crates/reify-test-support/",
    "crates/reify-eval/src/engine_build/tests.rs",
    "crates/reify-stdlib/src/flexures/test_util.rs",
)
CTOR_EQUIVALENT_PLACEHOLDERS = (
    "crates/reify-eval/src/engine_eval.rs",
    "crates/reify-eval/src/engine_constraints.rs",
    "crates/reify-eval/src/unfold.rs",
    "crates/reify-stdlib/src/flexures/common.rs",
)
EXCLUSIONS = IR_AND_CTOR_PATH + TEST_ONLY + CTOR_EQUIVALENT_PLACEHOLDERS
GUI_TEST_ONLY = ("gui/src-tauri/src/tests/",)
MASS_PROPERTIES_OWNER = "crates/reify-stdlib/src/dynamics/mass_props.rs"
MODAL_RESULT_OWNER = "crates/reify-eval/src/compute_targets/modal_result.rs"
ELASTIC_RESULT_OWNER = "crates/reify-eval/src/compute_targets/elastic_result.rs"
# One result-type-literal row per result structure: (slug, structure, the one
# file whose builder writes its type_name, lowered_by).
RESULT_TYPE_STRUCTURES = (
    ("mass-properties", "MassProperties", MASS_PROPERTIES_OWNER, "η #8697"),
    ("modal-result", "ModalResult", MODAL_RESULT_OWNER, "ζ #8693"),
    ("mode", "Mode", MODAL_RESULT_OWNER, "ζ #8693"),
    ("elastic-result", "ElasticResult", ELASTIC_RESULT_OWNER, "ε #8690"),
)

REIFY_EVAL_SOURCES = "crates/reify-eval/src/**/*.rs"
SRC_TEST_ONLY_NAMES = ("*tests.rs", "*test_support*.rs")
COMPUTE_TARGETS = "crates/reify-eval/src/compute_targets/"
STDLIB_INPUTS = COMPUTE_TARGETS + "stdlib_inputs/"
MODAL_OPS = "crates/reify-eval/src/modal_ops.rs"
ELASTIC_STATIC = COMPUTE_TARGETS + "elastic_static.rs"
BUCKLING = COMPUTE_TARGETS + "buckling.rs"
AS_PRINTED_MATERIAL = COMPUTE_TARGETS + "as_printed_material.rs"
AS_PRINTED_MATERIAL_R0 = COMPUTE_TARGETS + "as_printed_material_r0.rs"
FDM_SLICE = COMPUTE_TARGETS + "fdm_slice.rs"
SHELL_EXTRACT = "crates/reify-eval/src/shell_extract_compute.rs"
SHELL_EXTRACT_DIR = "crates/reify-eval/src/shell_extract_compute/"
SHELL_EXTRACT_CHILDREN = SHELL_EXTRACT_DIR + "**/*.rs"
SHELL_EXTRACT_PHASE_DIAGNOSTICS = SHELL_EXTRACT_DIR + "phase_diagnostics.rs"
ELASTIC_MATERIAL_PARAMS = ("youngs_modulus", "poisson_ratio")
FEA_LOAD_PARAMS = ("force", "magnitude", "direction", "face")
SUPPORT_PARAMS = ("target",)
FDM_PROCESS_PARAMS = ("build_direction", "layer_height", "walls", "top_bottom_layers",
                      "infill_density", "infill_pattern", "material")
AS_PRINTED_OPTIONS_PARAMS = ("line_width", "coupon", "orthotropic")
FDM_COUPON_OVERRIDE_PARAMS = ("ex", "ey", "ez", "gxy",
                              "infill_gibson_ashby_c", "infill_gibson_ashby_n")
ELASTIC_OPTIONS_PARAMS = ("element_order", "mesh_size", "max_iter", "cg_tolerance", "threads",
                          "shell_threshold", "shell_voxel_size", "shell_branch_prune_ratio",
                          "shell_force", "force_tet", "require_hex_wedge", "deterministic",
                          "target_accuracy", "max_refinement_iterations", "max_dofs",
                          "target_quantity_of_interest", "adaptive")
MODAL_OPTIONS_PARAMS = ("n_modes", "boundary_conditions", "damping", "shift_frequency", "tol",
                        "max_iters", "reference_direction", "element_order")
BUCKLING_OPTIONS_PARAMS = ("n_modes", "mode", "sigma", "tol", "max_iters", "auto_dense",
                           "element_order")
TENSEGRITY_PARAMS = ("struts", "cables", "surfaces")
# One decoded-param-read row per (structure, param): (slug, params, lowered_by).
DECODED_PARAM_STRUCTURES = (
    ("elastic-material", ELASTIC_MATERIAL_PARAMS, "α #8674"),
    ("fea-loads", FEA_LOAD_PARAMS, "γ #8683"),
    ("support", SUPPORT_PARAMS, "γ #8683"),
    ("fdm-process", FDM_PROCESS_PARAMS, "υ #9293"),
    ("as-printed-options", AS_PRINTED_OPTIONS_PARAMS, "υ #9293"),
    ("fdm-coupon-override", FDM_COUPON_OVERRIDE_PARAMS, "υ #9293"),
    ("elastic-options", ELASTIC_OPTIONS_PARAMS, "β #8679"),
    ("modal-options", MODAL_OPTIONS_PARAMS, "β #8679"),
    ("buckling-options", BUCKLING_OPTIONS_PARAMS, "β #8679"),
    ("tensegrity", TENSEGRITY_PARAMS, "φ #9295"),
)
GEOMETRY_OPS = "crates/reify-eval/src/geometry_ops.rs"
SAMPLED_FIELD_LAYOUT_OWNER = "crates/reify-ir/src/sampled.rs"
# SampledField's own crate: home of with_data and the Clone impl.
SAMPLED_FIELD_HOME = "crates/reify-ir/"
PARAM_LABEL_ALLOWLIST = {
    "youngs_modulus": (COMPUTE_TARGETS + "membrane_load.rs",
                       COMPUTE_TARGETS + "tensegrity_load.rs"),
    "magnitude": (MODAL_OPS,),
    "direction": (GEOMETRY_OPS, MODAL_OPS),
    "face": (GEOMETRY_OPS, "crates/reify-eval/src/topology_attribute_propagation.rs"),
    "material": (ELASTIC_STATIC,
                 "crates/reify-eval/src/appearance.rs",
                 "crates/reify-eval/src/dynamics_ops.rs",
                 "crates/reify-eval/src/engine_build.rs"),
    # Builtin argument names, not options params.
    "tol": (GEOMETRY_OPS,),
    "adaptive": (GEOMETRY_OPS,),
}

REGISTRY_FREE_LITERAL = re.compile(r"StructureTypeId\(\s*(?:u32::MAX|0)\s*\)")
REGISTRY_META_BY_ID = re.compile(
    r"\.(?:meta|declared_bounds|name_for)\(\s*&?\s*"
    r"[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)*\.type_id\b")
READ_SCALAR_SI = re.compile(r"\bread_scalar_si\b")
FLOAT_ZERO = r"(?:0\.0*(?:_?f64)?|0_?f64)(?![\w.])"
# `unwrap_or_default()` counts whatever its type: the lexer cannot see an f64.
SILENT_ZERO = re.compile(r"unwrap_or\(\s*" + FLOAT_ZERO + r"\s*\)|unwrap_or_default\(\)"
                         r"|=>\s*" + FLOAT_ZERO + r"|\[\s*0\.0\s*;\s*3\s*\]")
# A hand-spelled Regular3D flattening: the three-term `i * nj * nk + j * nk + k`,
# its Horner form `(i * nj + j) * nk + k`, or a call to a private `index_3d`. The
# word boundary keeps `flat_index_3d`, the shared layout's name, out of it.
# An operand is an identifier or field path (`self.nz`, `dims.0`) or an integer
# literal, optionally indexed (`idx[0]`). A float literal is never a stride, and
# no match starts inside one or inside a field path.
# The strides are not required to differ, since a cubic grid flattens with one
# (`i * n * n + j * n + k`), so a quadratic in `t` (`a2 * t * t + a1 * t + a0`,
# or Horner `(a2 * t + a1) * t + a0`) counts too. Write such a quadratic as
# `a0 + t * (a1 + a2 * t)`, which does not.
_OPERAND = r"(?:[A-Za-z_]\w*(?:\.\w+)*|\d\w*)(?:\[[^\[\]]*\])*"
_TIMES = r"\s*\*\s*"
_PLUS = r"\s*\+\s*"
GRID_INDEX = re.compile(
    rf"(?<![\w.]){_OPERAND}{_TIMES}{_OPERAND}{_TIMES}{_OPERAND}"
    rf"{_PLUS}{_OPERAND}{_TIMES}{_OPERAND}{_PLUS}{_OPERAND}"
    rf"|\(\s*{_OPERAND}{_TIMES}{_OPERAND}{_PLUS}{_OPERAND}\s*\)"
    rf"{_TIMES}{_OPERAND}{_PLUS}{_OPERAND}"
    r"|\bindex_3d\b")
# A struct-literal field init that copies another value's axis grids, however
# it clones them. Every metadata copy copies the axes, so this counts one hit
# per hand-built copy of a SampledField's grid.
GRID_METADATA_COPY = re.compile(r"\baxis_grids\s*:\s*[A-Za-z_]\w*(?:\.\w+)*\.axis_grids\b")
# A `ComputeOutcome::Failed {` literal, or the ComputeOutcome::failed constructor,
# called or passed point-free (`r.map_err(ComputeOutcome::failed)`). The literal's
# look-arounds skip a pattern, not a construction: the path a `let` binds, or a
# one-line body that ends in a rest `..` or is followed by `=>`, `=` or `|`. The
# constructor's closing word boundary keeps `failed_quietly` out of it.
FAILED_LITERAL = (r"(?<!\blet )(?<!\blet crate::)\bComputeOutcome::Failed\s*\{"
                  r"(?![^{}]*\.\.\s*\})(?![^{}]*\}\s*(?:=>|=(?!=)|\|))")
FAILED_CONSTRUCTOR = r"\bComputeOutcome::failed\b"
INLINE_FAILED = re.compile(FAILED_LITERAL + "|" + FAILED_CONSTRUCTOR)


def result_type_write(structure):
    """A write of `structure`'s type_name literal: a `type_name:` field, a
    `registry_free(` / `mint_[registry_free_]instance(` argument, or rustfmt's
    multi-line argument -- the literal, optionally converted to a `String`,
    alone on its line and ended by a comma. Reads such as
    `d.type_name == "<S>"`, `StructureRef("<S>")` and a match arm
    `"<S>" => ...` match none of these."""
    literal = '"' + re.escape(structure) + '"'
    return re.compile(r'(?:type_name\s*:\s*|registry_free\(\s*|instance\(\s*)' + literal
                      + r'|^\s*' + literal
                      + r'(?:\.(?:to_string|to_owned|into)\(\))?\s*,')


def reify_eval_production(root, excluded=()):
    """reify-eval's src/ files minus its test-only files (a `#[cfg(test)] mod`
    declared from a parent, which the lexer cannot see) and `excluded`."""
    return rcr.scan_set(root, (REIFY_EVAL_SOURCES,), excluded, SRC_TEST_ONLY_NAMES)


def param_literal(param):
    return re.compile('"' + re.escape(param) + '"')


def decoded_param_row_id(structure_slug, param):
    return f"decoded-param-read-{structure_slug}-{param.replace('_', '-')}"


# The rows a measured residual holds above 0: row id -> (baseline, target, lowered_by).
# compute_targets/modal_result.rs spells `damping` and `boundary_conditions` three
# times each, and all three are ModalResult field labels: the key build_modal_result
# writes, plus one label in each ModalResult producer's FieldDispositionDeclaration
# (modal::free_vibration and modal::mechanism_modal, #7099). They are permanent
# labels, not residuals to lower, so the row holds at them. The row counts the file
# rather than exempting it, so a ModalOptions read added there still reds it.
MODAL_RESULT_KEY_WRITES = (3, 3, "hold: build_modal_result's ModalResult key write "
                                 "(ζ #8693 moved modal_ops.rs's two into it) and one "
                                 "label in each ModalResult producer's "
                                 "FieldDispositionDeclaration, modal::free_vibration "
                                 "and modal::mechanism_modal (#7099)")
# dynamics_ops.rs spells `magnitude` twice, both permanent field-disposition labels:
# the `magnitude` field of ScalarTorque and of ScalarForce in the
# dynamics::inverse_dynamics FieldDispositionDeclarations (#7101). The row holds at
# them and still counts the file, so an FEA-load read added there reds it.
JOINT_FORCE_VALUE_LABELS = (2, 2, "hold: the ScalarTorque and ScalarForce `magnitude` "
                                  "labels in dynamics_ops.rs's dynamics::inverse_dynamics "
                                  "FieldDispositionDeclarations (#7101)")
DECODED_PARAM_RESIDUALS = {
    decoded_param_row_id("modal-options", "damping"): MODAL_RESULT_KEY_WRITES,
    decoded_param_row_id("modal-options", "boundary_conditions"): MODAL_RESULT_KEY_WRITES,
    decoded_param_row_id("fea-loads", "magnitude"): JOINT_FORCE_VALUE_LABELS,
}


# (row id, param, lowered_by) for every decoded-param-read row, in table order.
DECODED_PARAMS = tuple((decoded_param_row_id(slug, param), param, lowered_by)
                       for slug, params, lowered_by in DECODED_PARAM_STRUCTURES
                       for param in params)


def decoded_param_read_row(production, row_id, param, lowered_by):
    """C1 inv 1: a declared param is read only by its decoder, in stdlib_inputs or,
    for Tensegrity, reify-stdlib's tensegrity_topology. `production` is
    reify-eval's production files outside stdlib_inputs."""
    baseline, target, lowered_by = DECODED_PARAM_RESIDUALS.get(row_id, (0, 0, lowered_by))
    return rcr.Row(row_id=row_id,
                   construct=param_literal(param),
                   view=rcr.View.STARTS_IN_CODE,
                   paths=tuple(path for path in production
                               if not rcr.is_excluded(path, PARAM_LABEL_ALLOWLIST.get(param, ()))),
                   baseline=baseline, target=target, lowered_by=lowered_by)


def decoded_param_rows(root):
    # One scan for every row: the rows differ only by their param's allowlist.
    production = reify_eval_production(root, (STDLIB_INPUTS,))
    return tuple(decoded_param_read_row(production, row_id, param, lowered_by)
                 for row_id, param, lowered_by in DECODED_PARAMS)


# (row id, structure, owner, lowered_by) for every result-type-literal row.
RESULT_TYPE_LITERALS = tuple((f"result-type-literal-{slug}", structure, owner, lowered_by)
                             for slug, structure, owner, lowered_by in RESULT_TYPE_STRUCTURES)

# The rows a measured residual holds above 0: row id -> (baseline, target, lowered_by).
# reify-expr's invoke_solve_elastic_static writes an empty ElasticResult as its
# contract-body fallback; reify-expr sits below reify-eval, so it cannot call the
# builder. The residual is counted, not excluded: excluding crates/reify-expr/src/lib.rs
# would hide a second ElasticResult write there.
RESULT_TYPE_RESIDUALS = {
    "result-type-literal-elastic-result": (
        1, 0, "#5961 deletes reify-expr's invoke_solve_elastic_static contract-body "
              "ElasticResult fallback"),
}


def result_type_literal_rows(root):
    """C3: a result structure's type_name is written only by its owner's builder.
    The scan drops the test-only trees and every `#[cfg(test)]`-declared
    `*tests.rs` / `*test_support*.rs` file, which the lexer cannot see."""
    # One scan for every row: the rows differ only by their owner.
    production = rcr.scan_set(root, (RUST_SOURCES, GUI_SOURCES), TEST_ONLY + GUI_TEST_ONLY,
                              SRC_TEST_ONLY_NAMES)
    return tuple(result_type_literal_row(production, row_id, structure, owner, lowered_by)
                 for row_id, structure, owner, lowered_by in RESULT_TYPE_LITERALS)


def result_type_literal_row(production, row_id, structure, owner, lowered_by):
    """One structure's row: every production write outside `owner` counts."""
    baseline, target, lowered_by = RESULT_TYPE_RESIDUALS.get(row_id, (0, 0, lowered_by))
    return rcr.Row(row_id=row_id,
                   construct=result_type_write(structure),
                   view=rcr.View.STARTS_IN_CODE,
                   paths=tuple(path for path in production if path != owner),
                   baseline=baseline, target=target, lowered_by=lowered_by)


# C6: one inline-failed row per scanned file, each capped by this one rule, which
# every row's lowered_by carries so that each printed row states it.
FAILURE_POINT_SHAPE = (
    "cap: the file's one non-decode failure function (a `ComputeOutcome::Failed {` "
    "literal, or a `ComputeOutcome::failed` call or reference); decode failures, "
    "quiet ones included, go through InputDecodeError::into_failed under "
    "stdlib_inputs/, which no row scans; a new solver family arrives as a new entry "
    "at 1/1")
# The one file whose cap admits a second, quiet Failed: κ's pre-hydration guard has
# no decode error to carry, so it stays a literal beside the family's one site.
ELASTIC_STATIC_FAILURE_POINTS = (
    "target 2 is λ #9118's one RouteFailure→ComputeOutcome site (factoring PRD C3 "
    "inv 2) plus, for this file only, κ #9102's one quiet empty-diagnostics Failed "
    "for a body not yet hydrated (C1 inv 3, BodyDecode::NotYetRealized); above target, κ #9102 removes the AsPrintedZones "
    "degraded-field quiet Failed (the Field row decodes through into_failed), "
    "λ #9118 routes the ShellTooThick refusal and fea_failure_outcome through its one "
    "site, λ #9118 and μ #9119 route the accrued route-Error refusal there, and "
    "μ #9119 turns the non-isotropic ShellForce::On refusal into "
    "FeaShellRouteInputRequiresTet through the planner")
# (slug, paths, baseline, target, note): one entry per scanned file.
FAILURE_POINT_FILES = (
    ("elastic-static", (ELASTIC_STATIC,), 6, 2, ELASTIC_STATIC_FAILURE_POINTS),
    ("buckling", (BUCKLING,), 1, 1, "eigensolve_failure_outcome, γ #7260"),
    ("as-printed-material", (AS_PRINTED_MATERIAL,), 0, 0, "decode failures only"),
    ("as-printed-material-r0", (AS_PRINTED_MATERIAL_R0,), 0, 0, "decode failures only"),
    ("fdm-slice", (FDM_SLICE,), 1, 1, "slice_failure, #12001"),
    ("modal-ops", (MODAL_OPS,), 1, 1, "modal_failure, ζ₀ #9287"),
    ("shell-extract", (SHELL_EXTRACT, SHELL_EXTRACT_CHILDREN), 1, 1,
     "shell_extract_compute_fn's Halt::Failed arm, λ #8706"),
)
# (row id, paths, baseline, target, note) for every inline-failed row, in table order.
INLINE_FAILED_ROWS = tuple((f"inline-failed-{slug}", paths, baseline, target, note)
                           for slug, paths, baseline, target, note in FAILURE_POINT_FILES)


def inline_failed_rows():
    return tuple(rcr.Row(row_id=row_id,
                         construct=INLINE_FAILED,
                         view=rcr.View.CODE,
                         paths=paths,
                         baseline=baseline, target=target,
                         lowered_by=f"{note}; {FAILURE_POINT_SHAPE}")
                 for row_id, paths, baseline, target, note in INLINE_FAILED_ROWS)


def rows(root):
    return (
        rcr.Row(row_id="registry-free-literal",
                construct=REGISTRY_FREE_LITERAL,
                view=rcr.View.STARTS_IN_CODE,
                paths=rcr.scan_set(root, (RUST_SOURCES,), EXCLUSIONS),
                baseline=1, target=0,
                lowered_by="#9899 lowers modal_ops.rs's DisplacementTimeHistory literal; "
                           "ε #8690, ζ₀ #9287 and ζ #8693 lowered it"),
        rcr.Row(row_id="registry-free-placeholder",
                construct=REGISTRY_FREE_LITERAL,
                view=rcr.View.STARTS_IN_CODE,
                paths=CTOR_EQUIVALENT_PLACEHOLDERS,
                baseline=5, target=5,
                lowered_by="R5 M5 exempt ctor-equivalent; #7867 retires the field"),
        rcr.Row(row_id="registry-free-gui",
                construct=REGISTRY_FREE_LITERAL,
                view=rcr.View.STARTS_IN_CODE,
                paths=rcr.scan_set(root, (GUI_SOURCES,), GUI_TEST_ONLY),
                baseline=2, target=2,
                lowered_by="exempt gui display defaults; S25 splits engine.rs, "
                           "#7867 retires the field"),
        rcr.Row(row_id="registry-meta-by-id",
                construct=REGISTRY_META_BY_ID,
                view=rcr.View.STARTS_IN_CODE,
                paths=(RUST_SOURCES, GUI_SOURCES),
                baseline=0, target=0, lowered_by="δ #8686"),
    ) + result_type_literal_rows(root) + decoded_param_rows(root) + (
        rcr.Row(row_id="read-scalar-si",
                construct=READ_SCALAR_SI,
                view=rcr.View.CODE,
                paths=reify_eval_production(root),
                baseline=0, target=0, lowered_by="α #8674"),
        rcr.Row(row_id="modal-silent-zero",
                construct=SILENT_ZERO,
                view=rcr.View.CODE,
                paths=(MODAL_OPS,),
                baseline=2, target=2,
                lowered_by="β #8679 removed ModalOptions.shift_frequency's; ζ #8693 "
                           "removed Mode.participation_mass's; the rest are "
                           "non-input index/sampler residuals"),
    ) + inline_failed_rows() + (
        rcr.Row(row_id="grid-index",
                construct=GRID_INDEX,
                view=rcr.View.CODE,
                paths=rcr.scan_set(root, (RUST_SOURCES, GUI_SOURCES),
                                   (SAMPLED_FIELD_LAYOUT_OWNER,) + GUI_TEST_ONLY,
                                   SRC_TEST_ONLY_NAMES),
                baseline=4, target=2,
                lowered_by="#8789 routes resample.rs's classify_grid_misses read and gui "
                           "engine.rs's sample_stride_field_nearest read; hold: "
                           "elastic_static.rs and modal_ops.rs number FE hex-mesh nodes "
                           "z-outermost, not a SampledField grid; μ #8711 routed medial.rs "
                           "and interp.rs through flat_index_3d; a quadratic in t counts "
                           "too, write it a0 + t * (a1 + a2 * t)"),
        rcr.Row(row_id="grid-metadata-copy",
                construct=GRID_METADATA_COPY,
                view=rcr.View.CODE,
                paths=rcr.scan_set(root, (RUST_SOURCES, GUI_SOURCES),
                                   (SAMPLED_FIELD_HOME,) + TEST_ONLY + GUI_TEST_ONLY,
                                   SRC_TEST_ONLY_NAMES),
                baseline=0, target=0,
                lowered_by="ξ #8717 routed every metadata copy through SampledField::with_data"),
    )


FAILED_CONSTRUCTION = "\n".join((
    "    return ComputeOutcome::Failed {",
    "        diagnostics,",
    "        structured_detail: vec![],",
    "    };"))

FIXTURE_LINES = {
    "registry-free-literal": "    let id = StructureTypeId(u32::MAX);",
    "registry-free-placeholder": "    let id = StructureTypeId(0);",
    "registry-free-gui": "    let id = StructureTypeId(u32::MAX);",
    "registry-meta-by-id": "    let m = registry.meta(data.type_id);",
    **{row_id: f'    let v = mint_instance("{structure}", fields);'
       for row_id, structure, _, _ in RESULT_TYPE_LITERALS},
    **{row_id: f'    let v = data.fields.get("{param}");' for row_id, param, _ in DECODED_PARAMS},
    "read-scalar-si": "    let x = read_scalar_si(v);",
    "modal-silent-zero": "    let m = masses.get(i).copied().unwrap_or(0.0);",
    **{row_id: FAILED_CONSTRUCTION for row_id, _, _, _, _ in INLINE_FAILED_ROWS},
    "grid-index": "    let n = i * nj * nk + j * nk + k;",
    "grid-metadata-copy": "        axis_grids: sf.axis_grids.clone(),",
}

PRODUCER = "crates/demo/src/producer.rs"
GUI_FILE = "gui/src-tauri/src/demo.rs"
GUI_TEST_FILE = "gui/src-tauri/src/tests/demo_tests.rs"
EXCLUDED_FILE = "crates/reify-ir/src/v.rs"
EVAL_TRAMPOLINE = COMPUTE_TARGETS + "demo_trampoline.rs"
MEMBRANE_LOAD = PARAM_LABEL_ALLOWLIST["youngs_modulus"][0]


def sample_file(row_id):
    return {"registry-free-literal": PRODUCER,
            "registry-free-placeholder": CTOR_EQUIVALENT_PLACEHOLDERS[-1],
            "registry-free-gui": GUI_FILE,
            "registry-meta-by-id": GUI_FILE,
            **{row_id: PRODUCER for row_id, _, _, _ in RESULT_TYPE_LITERALS},
            **{row_id: EVAL_TRAMPOLINE for row_id, _, _ in DECODED_PARAMS},
            "read-scalar-si": MODAL_OPS,
            "modal-silent-zero": MODAL_OPS,
            **{row_id: paths[0] for row_id, paths, _, _, _ in INLINE_FAILED_ROWS},
            "grid-index": PRODUCER,
            "grid-metadata-copy": PRODUCER}[row_id]


def write_clean_twin(root):
    """Every row's scope, holding exactly `baseline` samples per row."""
    for rel in ((PRODUCER, GUI_FILE, MASS_PROPERTIES_OWNER, MODAL_RESULT_OWNER,
                 ELASTIC_RESULT_OWNER, EVAL_TRAMPOLINE, SHELL_EXTRACT_PHASE_DIAGNOSTICS)
                + CTOR_EQUIVALENT_PLACEHOLDERS
                + tuple(paths[0] for _, paths, _, _, _ in INLINE_FAILED_ROWS)):
        write_file(root, rel, rust_fn())
    for row in rows(root):
        if row.baseline:
            samples = [FIXTURE_LINES[row.row_id]] * row.baseline
            write_file(root, sample_file(row.row_id), rust_fn(*samples), mode="a")


def evaluate_by_id(root):
    return {result.row.row_id: result for result in rcr.evaluate(rows(root), root)}


def evaluate_row(root, row_id):
    (result,) = rcr.evaluate([row for row in rows(root) if row.row_id == row_id], root)
    return result


class EveryRowHasAFlagClearFixture(TempRoot):

    def test_fixture_ids_match_row_ids(self):
        write_clean_twin(self.root)
        self.assertEqual(sorted(row.row_id for row in rows(self.root)), sorted(FIXTURE_LINES))

    def test_every_extra_counted_case_names_a_decoded_param_row(self):
        row_ids = {row_id for row_id, _, _ in DECODED_PARAMS}
        self.assertLessEqual(set(DECODED_PARAM_EXTRA_COUNTED), row_ids)

    def test_every_extra_counted_case_names_an_inline_failed_row(self):
        row_ids = {row_id for row_id, *_ in INLINE_FAILED_ROWS}
        self.assertLessEqual(set(INLINE_FAILED_EXTRA_COUNTED), row_ids)


class ScanSet(TempRoot):

    def test_keeps_producers_and_drops_every_exclusion_class(self):
        kept = ("crates/reify-eval/src/compute_targets/demo.rs",
                "crates/reify-compiler/src/other.rs")
        dropped = ("crates/reify-ir/src/v.rs",
                   "crates/reify-compiler/src/expr.rs",
                   "crates/reify-expr/src/lib.rs",
                   "crates/reify-test-support/src/f.rs",
                   "crates/reify-eval/src/engine_build/tests.rs",
                   "crates/reify-eval/src/engine_eval.rs")
        for rel in kept + dropped:
            self.write(rel, rust_fn())
        self.assertEqual(rcr.scan_set(self.root, (RUST_SOURCES,), EXCLUSIONS),
                         tuple(sorted(kept)))

    def test_gui_scan_keeps_production_and_drops_the_test_tree(self):
        kept = ("gui/src-tauri/src/engine.rs", "gui/src-tauri/src/debug_server/tools.rs")
        dropped = ("gui/src-tauri/src/tests/engine_tests.rs",)
        for rel in kept + dropped:
            self.write(rel, rust_fn())
        self.assertEqual(rcr.scan_set(self.root, (GUI_SOURCES,), GUI_TEST_ONLY),
                         tuple(sorted(kept)))

    def test_reify_eval_production_drops_test_only_names_and_other_crates(self):
        kept = (MODAL_OPS, ELASTIC_STATIC, STDLIB_INPUTS + "mod.rs")
        dropped = ("crates/reify-eval/src/engine_build/tests.rs",
                   COMPUTE_TARGETS + "elastic_static_tests.rs",
                   STDLIB_INPUTS + "test_support.rs",
                   "crates/reify-eval/src/realization_read_test_support.rs",
                   "crates/reify-compiler/src/other.rs")
        for rel in kept + dropped:
            self.write(rel, rust_fn())
        self.assertEqual(reify_eval_production(self.root), tuple(sorted(kept)))

    def test_reify_eval_production_drops_excluded_entries(self):
        kept = (MODAL_OPS,)
        dropped = (STDLIB_INPUTS + "mod.rs", MEMBRANE_LOAD)
        for rel in kept + dropped:
            self.write(rel, rust_fn())
        self.assertEqual(reify_eval_production(self.root, (STDLIB_INPUTS, MEMBRANE_LOAD)),
                         kept)


class RowsFlagAndClear(TempRoot):

    def test_clean_twin_at_baseline_is_green(self):
        write_clean_twin(self.root)
        for row_id, result in evaluate_by_id(self.root).items():
            with self.subTest(row_id):
                self.assertEqual(result.count, result.row.baseline)
                self.assertIsNone(result.violation, result.violation)

    def test_one_more_in_a_scanned_file_reds(self):
        write_clean_twin(self.root)
        for row_id, line in FIXTURE_LINES.items():
            with self.subTest(row_id):
                with appended_sample(self.root, sample_file(row_id), line) as location:
                    result = evaluate_row(self.root, row_id)
                self.assertEqual(result.count, result.row.baseline + 1)
                self.assertIsNotNone(result.violation)
                self.assertIn(row_id, result.violation)
                self.assertIn(location, result.violation)


class Case(NamedTuple):
    text: str
    rel: str | None = None


REGISTRY_FREE_NOT_COUNTED = (
    Case(rust_fn("    // StructureTypeId(0)")),
    Case(rust_fn("    /// StructureTypeId(u32::MAX)")),
    Case(rust_fn('    let s = "StructureTypeId(0)";')),
    Case(rust_fn("    let id = StructureTypeId::REGISTRY_FREE;")),
    Case(rust_fn("    let id = StructureTypeId(7);")),
    Case(cfg_test_module("let id = StructureTypeId(0);")),
    Case(rust_fn("    let id = StructureTypeId(0);"), rel=EXCLUDED_FILE),
)

# The declaration fixtures spell the real Rust header literally, never through
# FIELD_DISPOSITION_DECLARATION, so a typo in that constant reds the cases below.
def field_disposition_declaration(*entry_lines):
    return ("#[rustfmt::skip]\n"
            "pub(crate) const DEMO_DISPOSITIONS: FieldDispositionDeclaration = "
            "FieldDispositionDeclaration {\n"
            '    producer: "demo::producer",\n'
            '    structure: "DemoResult",\n'
            + "".join(f"    {line}\n" for line in entry_lines)
            + "};\n")


def split_header_field_disposition_declaration(*entry_lines):
    """The same literal with its header split by rustfmt: no declaration to the
    PVAC reader, so none to the rows either."""
    return ("pub(crate) const DEMO_DISPOSITIONS: FieldDispositionDeclaration =\n"
            "    FieldDispositionDeclaration {\n"
            '        producer: "demo::producer",\n'
            '        structure: "DemoResult",\n'
            + "".join(f"        {line}\n" for line in entry_lines)
            + "    };\n")


def honored_set_declaration(param):
    """An input-side declaration: it names an input param, so it is not cut."""
    return ("#[rustfmt::skip]\n"
            "pub(crate) const DEMO_HONORED_SET: HonoredSetDeclaration = "
            "HonoredSetDeclaration {\n"
            '    trampoline: "demo::trampoline",\n'
            '    structure: "DemoOptions",\n'
            "    honored: &[\n"
            f'        "{param}",\n'
            "    ],\n"
            "    ignored: &[],\n"
            "    not_applicable: &[],\n"
            "};\n")


def populated_entries(param):
    return ("populated: &[", f'    "{param}",', "],", "degraded: &[],", "allowlisted: &[],")


def degraded_entries(param):
    return ("populated: &[],", "degraded: &[",
            f'    DegradedField {{ field: "{param}", reason: "no value on this path", '
            "upgrade: None },",
            "],", "allowlisted: &[],")


def decoded_param_not_counted(param):
    read = f'let v = data.fields.get("{param}");'
    return (
        Case(rust_fn(f'    // data.fields.get("{param}")')),
        Case(rust_fn(f'    /// read_field(material, "{param}", &spec)')),
        Case(rust_fn(f'    let s = r#"fields.get("{param}")"#;')),
        Case(cfg_test_module(read)),
        Case(rust_fn("    " + read), rel=STDLIB_INPUTS + "elastic_material.rs"),
        Case(rust_fn("    " + read), rel=COMPUTE_TARGETS + "elastic_static_tests.rs"),
        Case(rust_fn("    " + read), rel="crates/reify-eval/src/realization_read_test_support.rs"),
        Case(rust_fn("    " + read), rel="crates/reify-solver-elastic/src/material.rs"),
        Case(field_disposition_declaration(*populated_entries(param))),
        Case(field_disposition_declaration(*degraded_entries(param))),
    ) + tuple(Case(rust_fn("    " + read), rel=rel)
              for rel in PARAM_LABEL_ALLOWLIST.get(param, ()))


def result_type_literal_not_counted(structure, owner):
    write = f'let v = mint_instance("{structure}", fields);'
    return (
        Case(rust_fn(f'    let is_it = d.type_name == "{structure}";')),
        Case(rust_fn(f'    let t = Type::StructureRef("{structure}".to_string());')),
        Case(rust_fn(f'    // type_name: "{structure}"')),
        Case(rust_fn(f'    let s = r#"type_name: "{structure}""#;')),
        Case(rust_fn("    match d.type_name.as_str() {",
                     f'        "{structure}" => true,',
                     f'        "{structure}" | "Frame3" => true,',
                     "        _ => false,",
                     "    };")),
        Case(cfg_test_module(write)),
        Case(rust_fn("    " + write), rel=owner),
        Case(rust_fn("    " + write), rel=COMPUTE_TARGETS + "modal_result/tests.rs"),
        Case(rust_fn("    " + write), rel="crates/reify-stdlib/src/trajectory/test_support.rs"),
    )


INLINE_FAILED_NOT_COUNTED = (
    Case(rust_fn("    let failed = matches!(o, ComputeOutcome::Failed { .. });")),
    Case(rust_fn("    if let ComputeOutcome::Failed { diagnostics, .. } = o {",
                 "        drop(diagnostics);",
                 "    }")),
    Case(rust_fn("    // return ComputeOutcome::Failed {")),
    Case(rust_fn('    let s = "ComputeOutcome::Failed { diagnostics: vec![] }";')),
    Case(cfg_test_module("let o = ComputeOutcome::Failed { diagnostics: vec![], "
                         "structured_detail: vec![] };")),
    Case(rust_fn("    return e.into_failed(TARGET);")),
    Case(rust_fn("    match o {",
                 "        ComputeOutcome::Failed { diagnostics, .. } => drop(diagnostics),",
                 "        _ => {}",
                 "    }")),
    Case(rust_fn("    let ComputeOutcome::Failed { diagnostics, structured_detail } = o else {",
                 "        return;",
                 "    };")),
    Case(rust_fn("    match o {",
                 "        ComputeOutcome::Failed { diagnostics, structured_detail } => {}",
                 "        _ => {}",
                 "    }")),
    Case(rust_fn("    let n = matches!(r, Ok(crate::ComputeOutcome::Failed { .. }));")),
    Case(rust_fn("    // return ComputeOutcome::failed(d);")),
    Case(rust_fn('    let s = "ComputeOutcome::failed(d)";')),
    Case(rust_fn("    return ComputeOutcome::completed(r, d);")),
    Case(rust_fn("    return ComputeOutcome::failed_quietly();")),
    Case("impl ComputeOutcome {\n"
         "    pub fn failed(diagnostics: Vec<Diagnostic>) -> Self {\n"
         "        Self::Failed { diagnostics, structured_detail: Vec::new() }\n"
         "    }\n"
         "}\n"),
    Case(cfg_test_module("let o = ComputeOutcome::failed(vec![d]);")),
)


def inline_failed_not_counted(neighbour):
    """A Failed in stdlib_inputs (the decode point) or in `neighbour`, another
    row's file, is not this row's."""
    return INLINE_FAILED_NOT_COUNTED + (
        Case(rust_fn(FAILED_CONSTRUCTION), rel=STDLIB_INPUTS + "mod.rs"),
        Case(rust_fn(FAILED_CONSTRUCTION), rel=neighbour),
    )


# Each inline-failed row beside the next row's first file, the last beside the first's.
INLINE_FAILED_NEIGHBOURS = tuple(
    (row_id, INLINE_FAILED_ROWS[(index + 1) % len(INLINE_FAILED_ROWS)][1][0])
    for index, (row_id, _, _, _, _) in enumerate(INLINE_FAILED_ROWS))

NOT_COUNTED = {
    "registry-free-literal": REGISTRY_FREE_NOT_COUNTED,
    "registry-free-placeholder": REGISTRY_FREE_NOT_COUNTED,
    "registry-free-gui": REGISTRY_FREE_NOT_COUNTED + (
        Case(rust_fn("    let id = StructureTypeId(0);"), rel=GUI_TEST_FILE),),
    "registry-meta-by-id": (
        Case(rust_fn("    let m = registry.meta(id);")),
        Case(rust_fn("    let m = registry.meta_for(data);")),
        Case(rust_fn("    let m = reg.meta(reg.id_for(&d.type_name)?);")),
        Case(rust_fn("    // registry.meta(data.type_id)")),
    ),
    **{row_id: result_type_literal_not_counted(structure, owner)
       for row_id, structure, owner, _ in RESULT_TYPE_LITERALS},
    **{row_id: decoded_param_not_counted(param) for row_id, param, _ in DECODED_PARAMS},
    "read-scalar-si": (
        Case(rust_fn("    // read_scalar_si(v) is gone")),
        Case(rust_fn('    let s = "read_scalar_si";')),
        Case(rust_fn("    let x = read_scalar_si_checked(v);")),
        Case(cfg_test_module("let x = read_scalar_si(v);")),
        Case(rust_fn("    let x = read_scalar_si(v);"),
             rel="crates/reify-eval/src/geometry_ops/tests.rs"),
        Case(rust_fn("    let x = read_scalar_si(v);"), rel="crates/reify-eval-fea/src/lib.rs"),
    ),
    "modal-silent-zero": (
        Case(rust_fn("    // unwrap_or(0.0)")),
        Case(rust_fn('    let s = "unwrap_or(0.0) / _ => 0.0, / [0.0; 3]";')),
        Case(rust_fn("    let x = v.unwrap_or(0.05);")),
        Case(rust_fn("    let a = [0.05; 3];")),
        Case(rust_fn("    let x = match v {",
                     "        Some(x) => x,",
                     "        _ => 0.05,",
                     "    };")),
        Case(rust_fn("    let acc = vec![0.0_f64; n];")),
        Case(rust_fn("    let i = v.unwrap_or(0);")),
        Case(rust_fn("    let x = v.unwrap_or(0.05_f64);")),
        Case(rust_fn("    let x = match v {",
                     "        Some(x) => x,",
                     "        _ => 0,",
                     "    };")),
        Case(cfg_test_module("let x = v.unwrap_or(0.0);")),
        Case(rust_fn("    let x = v.unwrap_or(0.0);"), rel=ELASTIC_STATIC),
    ),
    **{row_id: inline_failed_not_counted(neighbour)
       for row_id, neighbour in INLINE_FAILED_NEIGHBOURS},
    "grid-index": (
        Case(rust_fn("    // let n = i * nj * nk + j * nk + k;")),
        Case(rust_fn('    let s = "i * nj * nk + j * nk + k";')),
        Case(rust_fn("    let n = sdf.flat_index_3d([i, j, k]);")),
        Case(rust_fn("    let n = flat_index_3d(counts, [i, j, k]);")),
        Case(rust_fn("    let n = i * nj + j;")),
        Case(cfg_test_module("let n = i * nj * nk + j * nk + k;")),
        Case(rust_fn("    let n = i * nj * nk + j * nk + k;"), rel=SAMPLED_FIELD_LAYOUT_OWNER),
        Case(rust_fn("    let n = i * nj * nk + j * nk + k;"),
             rel="crates/reify-shell-extract/src/medial_tests.rs"),
        Case(rust_fn("    let n = i * nj * nk + j * nk + k;"), rel=GUI_TEST_FILE),
        # The rewrite GRID_INDEX's comment names for a quadratic it counts.
        Case(rust_fn("    let x = a0 + t * (a1 + a2 * t);")),
        # A float literal is never a stride, so these operands end the match.
        Case(rust_fn("    let x = a2 * t * t + 2.0 * t + 1.0;")),
        Case(rust_fn("    let x = (2.5 * t + 1.0) * t + 0.5;")),
    ),
    "grid-metadata-copy": (
        Case(rust_fn("    // axis_grids: sf.axis_grids.clone(),")),
        Case(rust_fn('    let s = "axis_grids: sf.axis_grids.clone(),";')),
        Case(rust_fn('    let f = sf.with_data("x", data);')),
        Case(rust_fn("        axis_grids: grids,")),
        Case(rust_fn("        axis_grids: build_axis_grids(&spec),")),
        Case(cfg_test_module("axis_grids: sf.axis_grids.clone(),")),
        Case(rust_fn("        axis_grids: sf.axis_grids.clone(),"), rel=EXCLUDED_FILE),
        Case(rust_fn("        axis_grids: sf.axis_grids.clone(),"),
             rel="crates/reify-expr/src/sampled_fd_tests.rs"),
        Case(rust_fn("        axis_grids: sf.axis_grids.clone(),"),
             rel="crates/reify-stdlib/src/fea/test_support.rs"),
        Case(rust_fn("        axis_grids: sf.axis_grids.clone(),"), rel=GUI_TEST_FILE),
    ),
}

REGISTRY_FREE_COUNTED = ((3, Case(rust_fn(
    "    let a = StructureTypeId(u32::MAX);",
    "    let b = StructureTypeId( 0 );",
    "    let c = reify_ir::StructureTypeId(0);"))),)

def result_type_literal_counted(structure):
    return ((3, Case(rust_fn(
        "    let a = StructureInstanceData {",
        f'        type_name: "{structure}".to_string(),',
        "    };",
        f'    let b = StructureInstanceData::registry_free("{structure}", f);',
        "    let c = mint_instance(",
        f'        "{structure}",',
        "        fields,",
        "    );"))),
        (1, Case(rust_fn(
            "    let d = StructureInstanceData::registry_free(",
            f'        "{structure}".to_string(),',
            "        f,",
            "    );"))),
    )


def decoded_param_counted(param):
    return ((4, Case(rust_fn(
        f'    let a = data.fields.get("{param}");',
        f'    let b = read_field(material, "{param}", &spec);',
        f'    let c = accept_field(data, "{param}", &spec);',
        "    let d = modulus_field(",
        "        data,",
        f'        "{param}",',
        "    );"))),
        # A read after a declaration counts: the cut closes at the declaration's `};`.
        (1, Case(field_disposition_declaration(*populated_entries(param))
                 + rust_fn(f'    let v = data.fields.get("{param}");'))),
        (2, Case(split_header_field_disposition_declaration(*populated_entries(param))
                 + honored_set_declaration(param))),
    )


def declaration_beside_a_read(param):
    """A ModalOptions read added to modal_result.rs beside a declaration naming
    the same field: the declaration is cut, the read counts."""
    return (1, Case(field_disposition_declaration(*populated_entries(param))
                    + rust_fn(f'    let d = data.fields.get("{param}");'),
                    rel=MODAL_RESULT_OWNER))


# A read in a file the scan keeps, beside an allowlisted label of another param.
DECODED_PARAM_EXTRA_COUNTED = {
    "decoded-param-read-elastic-material-poisson-ratio": (
        (1, Case(rust_fn('    let nu = data.fields.get("poisson_ratio");'), rel=MEMBRANE_LOAD)),
    ),
    "decoded-param-read-fea-loads-direction": (
        (1, Case(rust_fn('    let d = data.fields.get("direction");'), rel=ELASTIC_STATIC)),
    ),
    "decoded-param-read-fea-loads-face": (
        (1, Case(rust_fn('    let f = data.fields.get("face");'), rel=MODAL_OPS)),
    ),
    "decoded-param-read-support-target": (
        (1, Case(rust_fn('    let t = data.fields.get("target");'), rel=MODAL_OPS)),
    ),
    "decoded-param-read-fdm-process-layer-height": (
        (1, Case(rust_fn('    let h = data.fields.get("layer_height");'), rel=ELASTIC_STATIC)),
    ),
    "decoded-param-read-modal-options-n-modes": (
        (1, Case(rust_fn('    let n = data.fields.get("n_modes");'), rel=GEOMETRY_OPS)),
    ),
    "decoded-param-read-modal-options-damping": (
        (1, Case(rust_fn('    let d = data.fields.get("damping");'), rel=MODAL_OPS)),
        declaration_beside_a_read("damping"),
    ),
    "decoded-param-read-modal-options-boundary-conditions": (
        (1, Case(rust_fn('    let b = field_or(options, "boundary_conditions", none);'),
                 rel=MODAL_OPS)),
        declaration_beside_a_read("boundary_conditions"),
    ),
}


INLINE_FAILED_COUNTED = ((2, Case(rust_fn(
    "    return ComputeOutcome::Failed {",
    "        diagnostics: vec![d],",
    "        structured_detail: vec![],",
    "    };",
    "    let q = crate::ComputeOutcome::Failed { diagnostics: vec![], structured_detail: vec![] };"))),
    (3, Case(rust_fn(
        "    return ComputeOutcome::Failed { diagnostics, structured_detail: vec![] };",
        "    let o = ComputeOutcome::Failed { diagnostics, structured_detail };",
        "    let r = match e {",
        "        Some(e) => ComputeOutcome::Failed { diagnostics: vec![e], structured_detail },",
        "        None => o,",
        "    };"))),
    (3, Case(rust_fn(
        "    return ComputeOutcome::failed(vec![d]);",
        "    let o = crate::ComputeOutcome::failed(diagnostics);",
        "    let r = ComputeOutcome::failed(",
        "        diagnostics,",
        "    );"))),
    (2, Case(rust_fn(
        "    let o = r.unwrap_or_else(ComputeOutcome::failed);",
        "    let p = q.map_err(crate::ComputeOutcome::failed);"))),
)
# A Failed in a child of shell_extract_compute.rs is the shell-extract row's too.
INLINE_FAILED_EXTRA_COUNTED = {
    "inline-failed-shell-extract": (
        (1, Case(rust_fn(FAILED_CONSTRUCTION), rel=SHELL_EXTRACT_PHASE_DIAGNOSTICS)),
    ),
}

COUNTED = {
    "registry-free-literal": REGISTRY_FREE_COUNTED,
    "registry-free-placeholder": REGISTRY_FREE_COUNTED,
    "registry-free-gui": REGISTRY_FREE_COUNTED,
    "registry-meta-by-id": (
        (3, Case(rust_fn(
            "    let a = registry.meta(data.type_id);",
            "    let b = registry.declared_bounds(inst.type_id);",
            "    let c = registry.meta(&self.data.type_id);"))),
        (1, Case(rust_fn("    let m = registry.meta(data.type_id);"), rel=PRODUCER)),
    ),
    **{row_id: result_type_literal_counted(structure)
       for row_id, structure, _, _ in RESULT_TYPE_LITERALS},
    **{row_id: decoded_param_counted(param) + DECODED_PARAM_EXTRA_COUNTED.get(row_id, ())
       for row_id, param, _ in DECODED_PARAMS},
    "read-scalar-si": (
        (2, Case("fn read_scalar_si(v: &Value) -> f64 {\n    1.0\n}\n"
                 + rust_fn("    let x = read_scalar_si(v);"))),
        (1, Case(rust_fn("    let x = read_scalar_si(v);"), rel=STDLIB_INPUTS + "mod.rs")),
    ),
    "modal-silent-zero": ((3, Case(rust_fn(
        "    let a = v.unwrap_or(0.0);",
        "    let b = match v {",
        "        Some(x) => x,",
        "        _ => 0.0,",
        "    };",
        "    let c = shape.get(node).copied().unwrap_or([0.0; 3]);"))),
        (5, Case(rust_fn(
            "    let a = v.unwrap_or(0.0_f64);",
            "    let b = v.unwrap_or(0.);",
            "    let c = v.unwrap_or(0f64);",
            "    let d = v.unwrap_or_default();",
            "    let e = match v {",
            "        Some(x) => x,",
            "        _ => 0.0_f64,",
            "    };"))),
    ),
    **{row_id: INLINE_FAILED_COUNTED + INLINE_FAILED_EXTRA_COUNTED.get(row_id, ())
       for row_id, _, _, _, _ in INLINE_FAILED_ROWS},
    "grid-index": (
        (3, Case(rust_fn(
            "    let a = i * nj * nk + j * nk + k;",
            "    let b = (i * nj + j) * nk + k;",
            "    let c = index_3d(i, j, k, ny, nz);"))),
        (2, Case("fn index_3d(i: usize, j: usize, k: usize, ny: usize, nz: usize) -> usize "
                 "{ i * ny * nz + j * nz + k }\n")),
        # Indexed and field-path operands, and a Horner read scaled by a stride.
        (4, Case(rust_fn(
            "    let a = idx[0] * ny * nz + idx[1] * nz + idx[2];",
            "    let b = i * self.ny * self.nz + j * self.nz + k;",
            "    let c = (self.ix * dims[1] + iy) * dims[2] + iz;",
            "    let d = ((ix * ny + iy) * nz + iz) * stride;"))),
        # A cubic grid flattens with one stride; this is why the strides are
        # not required to differ.
        (2, Case(rust_fn(
            "    let a = i * n * n + j * n + k;",
            "    let b = (i * n + j) * n + k;"))),
        # Known false positive: a quadratic in `t` has the same shape.
        (3, Case(rust_fn(
            "    let a = a2 * t * t + a1 * t + a0;",
            "    let b = (a2 * t + a1) * t + a0;",
            "    let c = 0.5 * acc * t * t + vel * t + x0;"))),
        (1, Case(rust_fn("    let flat = ((ix * ny + iy) * nz + iz) * stride;"), rel=GUI_FILE)),
    ),
    "grid-metadata-copy": (
        (3, Case(rust_fn(
            "        axis_grids: source.axis_grids.clone(),",
            "        axis_grids: self.grid.axis_grids.to_vec(),",
            "        axis_grids: sf.axis_grids.iter().cloned().collect(),"))),
        (1, Case(rust_fn("        axis_grids: sf.axis_grids.clone(),"), rel=GUI_FILE)),
    ),
}


class RowExclusions(TempRoot):

    def setUp(self):
        super().setUp()
        write_clean_twin(self.root)

    def evaluate_case(self, row_id, case):
        with reverted_edit(self.root, case.rel or sample_file(row_id), case.text):
            return evaluate_row(self.root, row_id)

    def test_excluded_spellings_do_not_count(self):
        for row_id, cases in NOT_COUNTED.items():
            for case in cases:
                with self.subTest(row_id, text=case.text, rel=case.rel):
                    result = self.evaluate_case(row_id, case)
                    self.assertEqual(result.count, result.row.baseline)
                    self.assertIsNone(result.violation, result.violation)

    def test_counted_spellings_count_every_occurrence(self):
        for row_id, cases in COUNTED.items():
            for added, case in cases:
                with self.subTest(row_id, text=case.text, rel=case.rel):
                    result = self.evaluate_case(row_id, case)
                    self.assertEqual(result.count, result.row.baseline + added)


class LiveTree(unittest.TestCase):

    def test_every_exclusion_names_a_live_path(self):
        allowlisted = tuple(rel for rels in PARAM_LABEL_ALLOWLIST.values() for rel in rels)
        owners = tuple(owner for _, _, owner, _ in RESULT_TYPE_STRUCTURES)
        for entry in (EXCLUSIONS + GUI_TEST_ONLY + owners + (STDLIB_INPUTS, SAMPLED_FIELD_LAYOUT_OWNER)
                      + allowlisted):
            with self.subTest(entry):
                self.assertTrue((REPO_ROOT / entry).exists(), f"{entry} names no path")

    def test_every_allowlisted_pair_still_spells_its_param(self):
        pairs = tuple((param, rel) for param, rels in PARAM_LABEL_ALLOWLIST.items()
                      for rel in rels)
        probes = tuple(rcr.Row(row_id=f"allowlist-probe-{param}-{rel}",
                               construct=param_literal(param),
                               view=rcr.View.STARTS_IN_CODE, paths=(rel,),
                               baseline=0, target=0, lowered_by="allowlist liveness")
                       for param, rel in pairs)
        for (param, rel), result in zip(pairs, rcr.evaluate(probes, REPO_ROOT), strict=True):
            with self.subTest(param=param, rel=rel):
                self.assertGreater(result.count, 0,
                                   f"stale allowlist entry: {rel} no longer spells {param!r}")

    def test_every_row_sits_exactly_at_its_baseline(self):
        for result in rcr.evaluate(rows(REPO_ROOT), REPO_ROOT):
            print(result.summary)
            with self.subTest(result.row.row_id):
                self.assertIsNone(result.violation, result.violation)


if __name__ == "__main__":
    unittest.main()
