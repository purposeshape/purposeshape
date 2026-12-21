"""reify_verify — Reify's verify pipeline as typed records (PRD verify-structured-plan-and-role-table).

This package is the gate. scripts/verify.sh is the exec shim that runs
scripts/verify.py, the gate's entry point (PRD D1). Each module states its own
behaviour. The history of the port from the shell body verify.sh once held,
and the divergences that port lists, live in the PRD's D8 and D13.
"""
