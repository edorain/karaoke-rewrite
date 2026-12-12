# D2 · Duplicate queue entries

Status: Accepted · 2026-12-12 · User decision

## Decision

Allow any singer to queue the same song repeatedly. Give each intentional add its own EntryId.

## Alternatives and consequences

A per-singer cap limits repetition but prevents intentional encores.

## Verification

UNVERIFIED acceptance check. Add the same song twice as one singer, then once as another. Retry one command ID and verify exactly three entries.
