# 0011 – Relays: n0 public relays by default, configurable

- Status: accepted
- Date: 2026-12-19

## Context

Spike [#1](https://github.com/mentalibra/mentalibra/issues/1) syncs with iroh
and Automerge using iroh's defaults: n0's public relays and DNS address
lookup. Relays forward end-to-end encrypted packets until hole punching finds
a direct path, or for the whole connection if none exists (common on mobile
data). Measured on real devices:

| Path | Connect | Sync |
| --- | --- | --- |
| Wi-Fi, direct | 226 ms | 398 ms |
| Mobile data, via relay | 256 ms | 571 ms |

n0 states that its public relays are for development and hobby use: no SLA,
rate-limited, only the latest iroh release supported, and not recommended
for sensitive data. Relays cannot read content, but they see IP addresses,
connection times and data volumes.

Project principles: no device and no server is required (ADR 0002); an
optional server peer comes in v2.

## Options

1. **Keep n0's public relays.** Nothing to run; against n0's own guidance
   for production, forces iroh updates on n0's schedule, metadata at a
   third party.
2. **Relays run by the Mentalibra project** (for example two small servers
   in Germany under `relay.mentalibra.org`, `iroh-relay` with Let's
   Encrypt). The relay is infrastructure, not a server role: it stores
   nothing and sees only encrypted traffic. Costs money and some operations
   work (donations).
3. **Household's own relay** (on the v2 server peer, a home server or a
   vServer). Best privacy, too much work as a default for families.
4. **No relay**, only direct and local connections. Breaks sync on mobile
   data, which the spike shows is the normal case for phones away from home.

## Decision

- **Default: n0's public relays (option 1).** The project runs no servers
  for now. Relays only see encrypted packets; what they can see is IP
  addresses, times and data volumes.
- The relay list is a setting per household, stored in the household
  document so every device uses the same list. A household can add its own
  relay (option 3); project or community relays (option 2) can be added
  later without changing the app's design.
- Local discovery (mDNS) is on, so devices on the same network sync without
  any relay or internet.
- Address lookup stays on iroh's defaults for now.

## Consequences

- Nothing to operate. In return there is no uptime guarantee, possible rate
  limits, and we must keep iroh on its latest release, since n0 only
  supports that one.
- The privacy note in the app must say what a relay can see (metadata, not
  content) and how to set an own relay.
- If n0's relays turn out unreliable or are restricted, revisit option 2.
- Sync still works without any relay on the same network; across networks
  it needs at least one reachable relay.
