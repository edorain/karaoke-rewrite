# D1 · Local host authority

Status: Accepted · 2026-12-12 · User decision

The user approved [session invitation and host authority](0015-session-invitation-authority.md) on 2026-12-21. Session admission now follows ADR 0015. This ADR governs Host authority until the remote Host mode cutover.

## Decision

Grant Host authority only on a dedicated loopback listener. Check the accepted socket peer, allowed Host and browser Origin on each upgrade. The LAN listener always assigns Guest, even for a previously local token.

## Alternatives and consequences

A PIN permits administration from another device but adds a secret to distribute. Loopback confines administration to the host machine.

## Verification

UNVERIFIED acceptance check. Exercise IPv4 and IPv6 loopback, LAN reconnect with the same token, forged role and forwarded headers. Derive authority per connection when constructing each command envelope. Keep the host listener outside any forwarding proxy.
