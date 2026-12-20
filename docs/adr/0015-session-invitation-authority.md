# Session invitation and host authority

Status: Accepted · 2026-12-21 · User decision (Option A). Session admission and remote Host mode implemented. Deployment guidance and relay checks verified. Live Compose rollout pending.

Supersedes [D1 local host authority](0001-local-host-authority.md).

## Decision

- Generate one cryptographically random invitation token at server startup. The idle TV, playback overlay and startup terminal QR use the same invitation link throughout the running session. A restart creates a new invitation and invalidates previous participant identities.
- Require a valid invitation to create a participant identity on the LAN. A valid existing participant token permits reconnect without another scan. The invitation can also be shared as a link. A browser without either credential displays a join prompt.
- All admitted participants are trusted to access host controls. Start new participants in Guest mode. The Session page offers Open Host Controls with no PIN or approval. Host controls offer a return to Guest mode. Multiple participants can use Host mode simultaneously.
- Preserve the individual server-issued identity, display name, picture and queued-song ownership when switching views. The server grants the requested role only after authenticating the participant. Existing per-command permission checks remain in force for each connection's granted role.
- Serve both interfaces at the LAN origin. Retain the existing loopback Host controls and bookmarks for local use. Keep local TV presentation and development diagnostics protected on the machine running the server. The TV must receive the invitation without exposing it through unauthenticated LAN routes or shared snapshots.

## Implementation plan

1. [x] Session admission. Generate and validate the invitation, introduce the join prompt, protect session data and catalog and YouTube endpoints, and update all QR presentations. Handle an expired identity by returning to the join prompt. Place the invitation in the URL fragment and remove it from the address bar after admission. Keep credentials out of ordinary logs and public state.
2. [x] Host access. Serve the host interface at a dedicated path on the LAN origin, authenticate role selection on each connection, preserve identity across views and add the Session navigation button and return link. Retain Host and Origin validation, server-side command authorization and the existing command deduplication rules.
3. [x] Deployment and documentation. Retain local TV access, launch configuration and bookmarks. Update the architecture, SPEC, release scenarios, configuration and Compose guidance. The reviewed admission test and protocol snapshot changes are in the preceding slices. The deployment smoke check covers the existing relay topology and LAN Host routes.
4. [ ] Live rollout and physical acceptance. Rebuild and restart the configured Compose stack while idle, then run the deployment smoke check and offline two-phone and TV walkthrough.

## Acceptance criteria

- Missing, incorrect and obsolete invitation tokens cannot create identities or access session state or private operations. A direct visit to either interface prompts for admission. A valid invitation admits two independent participants, including offline.
- All three join QR presentations resolve to the same valid invitation. The QR remains usable while playback advances or returns to idle.
- Refresh, reconnect and same-origin second tabs preserve the participant identity. Old invitation and identity tokens fail after a restart.
- Any admitted participant can open Host controls from Session on another LAN device, perform host commands and return to Guest mode. Two hosts can operate concurrently without duplicating singers or queue entries. Guest connections still reject host-only commands, including cached outcomes. An unauthenticated client cannot obtain Host by requesting a role or forging headers.
- Unauthenticated LAN requests cannot obtain the invitation via TV routes, diagnostics, snapshots or other endpoints. The local TV continues to show the QR and playing state; playback and queue synchronization remain intact.

## Consequences

Everyone who possesses the invitation link is trusted to administer the running session. This is the approved household policy. Sharing the link shares that authority until server restart. The existing LAN deployment uses HTTP, so the invitation assumes a trusted local network.

Verification: VERIFIED for LAN admission, protected HTTP operations, reconnect and invitation QR encoding. See [STATUS.md](../STATUS.md#session-admission-and-remote-host-access-approved-2026-12-21). Remote Host access is implemented using `/host` and `/host/ws`. VERIFIED against an isolated native server and two real socat relays for the deployment route contract, including unauthenticated catalog rejection, local TV and diagnostic isolation and legacy local bookmarks. Live Compose rollout and physical-device acceptance remain UNVERIFIED.
