# National association (e.g. NABV) as a root server

> Status: **concept / idea** (2026-12-22). Builds on [Event mode](EVENTS.md). Dutch: [nl/NABV.md](nl/NABV.md).

A three-tier federation where a national airsoft association (like NABV in the Netherlands) optionally runs a **root
server** for fields and events:

1. **Association root server:** directory of registered fields and events, membership verification and event sign-ups
   via a standard **OIDC / REST API** (never storing passwords at fields or teams), optional approved tournament
   results, and aggregated safety stats — **without** collecting live GPS tracks of players.
2. **Field / event server:** runs the game day, clock, scoreboard and marshals; fetches the authorised attendee list
   and field kit; lets team servers link with enforced rules and sides (red/blue).
3. **Team server:** keeps its own accounts, internal chat, plans, voice, PMR and LoRa.

**Honest prerequisites:** GDPR/privacy minimisation (short-lived claim/token: "member X may play at field Y today"),
a clear open OIDC/REST API contract, and proving event mode at a single field first before pitching the association.
