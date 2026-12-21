*English · [Nederlands](../TEAM.md)*

# Team: skirmish calendar, date poll and carpooling

The **📅 Team** tab in the web app (also for ordinary players). The team uses it to agree on when and where to
play, who's coming and who rides with whom. Inspired by the escalatieplanner (a Dutch outing planner: availability,
outings, yes/maybe/no), but for airsoft and with the same accounts as ATAK and Mumble.

## How it works

1. **📆 Field calendar.** Every 6 hours the server fetches the open games (skirmishes) of the fields:

   | Field | Source | What is included |
   |---|---|---|
   | Balls & Arrows Lelystad | forms.skirmincontrol.nl (registration form) | date, admission, availability (time 10:00–16:00 fixed) |
   | Combat City Leiderdorp | onecheckin (calendar data in the page) | date, time, price, free spots; free private parties excluded |
   | Blood Bounds Lutjebroek | WooCommerce Store API | date (from the product name), price, free spots |
   | Gladiator Almere | fixed rule | last Sunday of the month (no online calendar; check the website) |

   Filter per field and on "weekends only". An administrator can **🔄 fetch now** and hide skirmishes (✖).
2. **📌 Into the poll.** Anyone can put a date from the calendar into the date poll, or add a private game or training
   under **➕ Own date**.
3. **🗳 Date poll.** A table with each team member's choice per date: ⭐ preferred (1.5), ✅ can make it (1),
   ❔ maybe (0.4), ❌ can't make it (−1). The highest score is green.
4. **✅ Confirm** (administrator). This automatically triggers:
   - a message to all connected phones in the ATAK chat;
   - the field's map package is put on the server (ATAK: Data Package Manager);
   - a reminder in the chat at 19:00 the evening before, with who is going and the carpool.
5. **Sign-up:** ✅ I'm going / ❔ maybe / ❌ I'm not going, and a checkbox "registered and paid at the field"
   (registration is done at the field itself, via the link). The overview shows who hasn't responded yet.
6. **🚗 Carpool:** drivers enter the number of free seats and the departure place/time; others tap
   **🙋 ride along**. A full car is refused; if someone ends up not driving after all, their passengers have to pick
   another car. **🧭 route** opens Google Maps to the field.

## Sharing in WhatsApp

In the date poll and for every confirmed game there is **📲 Share via WhatsApp**. It opens WhatsApp with a
ready-made message (the dates, or date/place/price) and a link; **📋 copy message** does the same via the
clipboard.

- The link (`https://tak.example.org/prik/<code>`, or `…/<code>/<skirm>`) works **without logging in**. Whoever
  opens it taps their name once (the phone remembers it; "not you?" to switch) and chooses with big
  buttons: ⭐ ✅ ❔ ❌ in the poll; going / maybe / not, registered, ride along and "I'm driving" for a
  confirmed game.
- WhatsApp shows a preview with title and dates (OpenGraph), e.g. "✅ za 9-1 10:00 · Skirm @ Balls & Arrows —
  4 gaan" (Sat 9 Jan 10:00 · Skirmish @ Balls & Arrows — 4 going).
- The ATAK message on confirmation and the reminder also include the link.
- **Trust:** anyone with the link can choose for any name (like with a paper list). Only share it in
  the team group. If it ends up elsewhere: **🔄 new link** (administrator), after which the old one stops working.
  Viewers are not in the list of names.

**Cancel** (administrator) also sends a message. Viewers see everything but can't choose anything.

## API

| | |
|---|---|
| `GET /api/team` | calendar, poll and confirmed games from yesterday onwards, with votes, drivers and score |
| `POST /api/team/skirms` | own date (`SkirmNieuw`), goes into the poll |
| `POST /api/team/skirms/{id}/status` | `{"status": "kandidaat" \| "agenda" \| "bevestigd" \| "afgelast", "melden": true}` |
| `POST /api/team/skirms/{id}/stem` | own choice: `beschikbaar`, `aanmelding`, `ingeschreven`, `rijdt_mee`, `opmerking` |
| `POST /api/team/skirms/{id}/rijder` | `{"plekken": 3, "vertrek": "Hoorn 8:30"}` (0 = no longer driving) |
| `DELETE /api/team/skirms/{id}` | administrator: delete own date, hide a fetched game |
| `POST /api/team/ophalen` | administrator: fetch the field calendar now |
| `POST /api/team/deellink` | administrator: new share link (the old one becomes invalid) |
| `GET /prik/{code}[/{id}]` | share page (without logging in) |
| `GET /prik/{code}/data`, `POST /prik/{code}/stem`, `POST /prik/{code}/rijder` | same, with `{"naam": …, "skirm": id, …}` |

Glossary of the Dutch identifiers: `kandidaat` = candidate (in the poll), `agenda` = calendar, `bevestigd` =
confirmed, `afgelast` = cancelled, `melden` = notify; `beschikbaar` = availability, `aanmelding` = sign-up,
`ingeschreven` = registered at the field, `rijdt_mee` = rides along, `opmerking` = remark; `plekken` = seats,
`vertrek` = departure, `naam` = name.

## Adding a field

`crates/skirmtak/src/team.rs` contains the list `BRONNEN` (sources). A field using skirmincontrol, onecheckin or
WooCommerce is one extra line (url, registration page, slug of the map package). The parsers are tested
against saved pages in `crates/skirmtak/tests/skirm/`. If a site changes, the calendar shows a ⚠ with
the error and the other fields keep working normally.
