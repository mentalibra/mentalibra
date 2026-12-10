# 0001 – License AGPL-3.0-or-later

- Status: accepted
- Date: 2026-12-09

## Context

Mentalibra should stay free software for good, be funded by donations and grow as a community project. Derivatives offered as a service (for example a future optional server peer) should stay open as well.

## Decision

All code is licensed under the GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`). Dependencies must be compatible with it; `cargo deny` checks this in CI.

## Consequences

- Anyone who modifies Mentalibra and offers it, including over a network, must publish the source code.
- Some proprietary libraries are ruled out.
