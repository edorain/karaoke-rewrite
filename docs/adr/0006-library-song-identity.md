# D6 · Library song identity

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Use the validated UTF-8 path relative to the configured root as the stable SongId. Preserve filesystem spelling and case. Normalize only the search key. A rename produces a new ID.

## Alternatives and consequences

Content hashing could preserve identity across renames but requires reading the media and can collapse identical copies.

## Verification

VERIFIED in filesystem tests. Mixed-case MP4 extensions and original Unicode filenames preserve exact relative IDs. Canonically equivalent and case-fold-equivalent title queries match, and tied results use the exact relative path order. The scanner and playback opener resolve child paths relative to the opened library directory using Linux `openat2` with beneath and no-symlink restrictions. Tests confirm that a symlink substituted after scanning cannot be opened.

Revisit this decision if identity must survive external renames.
