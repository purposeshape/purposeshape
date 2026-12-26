"""phase — the ledger phase of a verify plan step, shared by the planner (Step.phase) and scripts/verify-ledger.py."""

import enum


class Phase(enum.StrEnum):
    TEST_SLOT_ACQUIRE = "test_slot_acquire"
    TEST_SLOT_RELEASE = "test_slot_release"
    RELEASE_SKIP_MARKER = "release_skip_marker"
    INFRA_POOL = "infra_pool"
    INFRA_SELECTIVE = "infra_selective"
    INFRA_STATIC = "infra_static"
    GUI_FEATURE_NEXTEST = "gui_feature_nextest"
    RELEASE_NEXTEST = "release_nextest"
    DEBUG_NEXTEST = "debug_nextest"
    DEBUG_NEXTEST_BUILD = "debug_nextest_build"
    CLIPPY = "clippy"
    GUI_FEATURE_CHECK = "gui_feature_check"
    CARGO_CHECK = "cargo_check"
    RELEASE_PREBUILD = "release_prebuild"
    MESH_WORKER_PREBUILD = "mesh_worker_prebuild"
    PSI_GATE = "psi_gate"
    COMPILE_GATE = "compile_gate"
    GUI_NODE_LAUNCH = "gui_node_launch"
    GUI_NODE_JOIN = "gui_node_join"
    GUI_NODE = "gui_node"
    POSTFLIGHT = "postflight"
    BOOKKEEPING = "bookkeeping"
    PREFLIGHT = "preflight"

    @property
    def cargo_bearing(self) -> bool:
        """A step in this phase runs cargo, so the ledger snapshots sccache and concurrency around it."""
        return self in CARGO_BEARING

    @property
    def nextest(self) -> bool:
        """A step in this phase runs a nextest pass, whose JUnit report the ledger splits."""
        return self in NEXTEST


NEXTEST = frozenset({Phase.DEBUG_NEXTEST, Phase.RELEASE_NEXTEST, Phase.GUI_FEATURE_NEXTEST})
CARGO_BEARING = NEXTEST | frozenset(
    {
        Phase.DEBUG_NEXTEST_BUILD,
        Phase.CLIPPY,
        Phase.GUI_FEATURE_CHECK,
        Phase.CARGO_CHECK,
        Phase.RELEASE_PREBUILD,
        Phase.MESH_WORKER_PREBUILD,
    }
)
