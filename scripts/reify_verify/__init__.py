"""reify_verify — Reify's verify pipeline as typed records (PRD verify-structured-plan-and-role-table).

This package is the gate: scripts/verify.sh is a two-line shim that execs
scripts/verify.py (PRD D1; cut over by S18 ζ, task 9112). It is a port of the
bash body verify.sh held before that cutover. Where a docstring here says
"bash", or names one of verify.sh's functions, it means that replaced body,
whose behaviour the port keeps; the body itself is readable in the cutover
commit's parent.
"""
