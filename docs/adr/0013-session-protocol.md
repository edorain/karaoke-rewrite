# Session protocol and command receipts

Status: Accepted under delegated Phase 0 design authority.

## Decision

Adopt W01–W04 in SPEC.md. Return a first-join token privately in Welcome, publish each transition as one revisioned batch and send the requesting connection a separate command receipt. Serialize snapshot registration with command processing in the actor.

## Alternatives and consequences

Separate frames per domain event require an end-of-revision marker or fragment count to prevent partially rendered transitions. Inferring success from a broadcast leaves successful no-ops and lost acknowledgements ambiguous. A private receipt makes the outcome explicit. Clients must still install the snapshot on reconnect.

## Verification

UNVERIFIED. Snapshot-test the revised wire shapes and assert a contiguous revision sequence when a client joins during a mutation. Retry an acknowledged and an unacknowledged command and verify the same outcome within the bounded window.
