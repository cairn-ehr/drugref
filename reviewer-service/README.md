# Drugref reviewer service

Authenticated service boundary between the native reviewer application and PostgreSQL.
Apply every migration (`uv run drugref --dsn ... migrate` from the repository root), then
run:

```sh
DATABASE_URL='postgresql://postgres@localhost:5532/drugref_reviewer_dev' cargo run
```

Use a dedicated persistent database for the GUI service. **Do not point it at
`drugref_test`**: the PostgreSQL-backed pytest suite recreates that schema and will
erase reviewer accounts and sessions stored there.

The service binds to `127.0.0.1:8787` by default. Set `DRUGREF_REVIEW_BIND` when it is
placed behind the production HTTPS reverse proxy. The desktop application reads
`DRUGREF_REVIEW_SERVICE_URL`; release builds require an `https://` URL, while debug
builds also accept loopback HTTP for local development.

On an empty account database, only the bootstrap status and one concurrency-guarded
first-administrator registration are useful. After that registration, the same endpoint
returns a conflict and administrators create users through authenticated `/v1/users`.
`PUT /v1/users/{reviewer_uuid}/profile` appends a stale-write-guarded complete profile
correction, while the corresponding `/password` route appends an Argon2id credential.
`POST /v1/users/{reviewer_uuid}/sessions/revoke` invalidates every live session. A
password rotation or disablement also revokes affected sessions in the same transaction,
and the last active administrator cannot be disabled or demoted.

Any authenticated reviewer can read `GET /v1/review-queue`. It returns the current gap
totals, database-derived source/relationship filters, stable review targets and a
bounded page of candidates. Supported query parameters are `page`, `pageSize`, `kind`,
`source`, `relationship` and literal substring `search`.

Any authenticated reviewer can also read `GET /v1/review-record` and append through
`POST /v1/review-annotations` or `POST /v1/review-evidence-references`. These routes
write attributed, immutable research history only. They do not update question state,
record an evidence verdict, create a curated assertion or sign anything.

`GET /v1/review-decision` returns immutable curated revision history for one canonical
target. `POST /v1/review-decision` records an interaction judgement or condition ruling
through the existing insert-then-supersede overlay transaction. The service derives
authorship and reviewed releases itself and rejects a stale `expectedRevisionId`; the
new row remains unsigned until the separate local-signing action succeeds.

Lab-effect rulings have their own routes, because `POST /v1/review-decision` refuses
them. For one drug and analyte, `GET /v1/lab-effect-record?targetKey=` returns the open
label readings, their quoted evidence, the drug's rulings and the class rulings that reach
it; `POST /v1/lab-effect-rulings` records, revises or withdraws a ruling. For a whole
class, `GET /v1/lab-effect-classes?q=` searches classes by name (those that reach a drug,
plus any left without members while a ruling of their own stands),
`GET /v1/lab-effect-class-record?classUuid=&analyteCode=` returns the members with their
readings and rulings (leave `analyteCode` out and the service picks the analyte with
readings from the most members, or, if no member has a reading on any analyte, the one the
class's standing ruling is on; the record names it), and
`POST /v1/lab-effect-class-rulings` records `holds`, `does_not_hold` or `withdrawn`. A
class `holds` or `does_not_hold` must echo the record's `reachDigest`, so it is refused if
the members changed since the record was read.

Both ruling writes have a dry run: `POST /v1/lab-effect-rulings/preview` and
`POST /v1/lab-effect-class-rulings/preview` take the same body, perform the write in a
transaction that is always rolled back, and answer which drugs it would rule out on all
four roles ("no effect") or stop ruling out. It also lists, as `unmasked`, every drug
whose four roles were already ruled out and which the write would leave reading "no
effect" by taking away what masked it (a "holds" or "cannot be established" taken back or
revised to "does not hold", or the last open label reading answered; issue 395). The
digest covers both lists. A write whose gains or unmasked drugs differ from the preview's
`expectedNoEffectDigest` (or that sends none while it has either) answers 409
`no_effect_changed` and writes nothing (issue 321).

A ruling write refused because someone else ruled first answers 409 with the code
`stale_form`, and the client reloads the record. That includes a ruling from the Python
CLI, which may only be noticed when the database checks the commit (since `db/100` that
check also catches two overlapping commits, #376).

A lab-effect ruling write reads its refreshed record back after commit (#397). If that
read fails it answers 500 with the code `recorded_not_reloaded`: the ruling **was**
recorded and is live, so a client must reload the record, not retry the write.

`GET` and `POST /v1/signing-keys/current` expose the authenticated reviewer's public
key enrolments; private key material never enters this service. `GET
/v1/pending-signatures` lists current GUI revisions awaiting their first signature.
`GET /v1/review-signature` prepares a short-lived canonical challenge and `POST
/v1/review-signature` independently rebuilds its bytes, verifies Ed25519 against an
active enrolled key, and inserts the detached signature.

`DELETE /v1/signing-keys/current` supports lost-passphrase recovery without erasing
audit history. It requires ownership, records the registry key as time-scoped
`rotated`, withdraws the enrolment, and reports how many prior signatures remain
valid. The native client deletes its fixed encrypted vault files only after that
transaction commits and can retry cleanup idempotently.

Administrators can read `GET /v1/signing-keys` to inspect the current public-key trust
projection and append `retired` or `compromised` through `PUT
/v1/signing-keys/{key_fingerprint}/status`. Retirement is time-scoped; compromise
objects to the fingerprint's entire history. Current revisions left with no
registry-unobjected signature return from `GET /v1/pending-signatures` as independent
counter-sign tasks, without withdrawing the clinical row.

`GET /v1/graded-pair-departures` lists graded pairs whose drug left a ruling's class
since review, and `POST /v1/graded-pair-departures/acknowledgements` records a
curator's acknowledgement (db/083, db/087). Acknowledgements are signed in batches
(db/088): `GET /v1/departure-acks/unsigned` lists those without a registry-trusted
signature, `POST /v1/departure-ack-signatures/challenges` prepares one challenge per
ack under one signing instant, and `POST /v1/departure-ack-signatures` rebuilds,
verifies and records every signature of the batch, or none of them.

`GET /v1/ingest-no-effect` lists every "no effect" an ingest created that nobody has seen
(db/105), with a digest of the list. `POST /v1/ingest-no-effect/confirmations` records that
the signed-in reviewer has read exactly that list: the body carries only the digest, and the
name and account come from the session (db/110, issue 406). It answers 409 `stale_form` when
the list changed, is empty, or another reviewer was first. `drugref publish` refuses while
anything on the list is unseen.

Run the live integration checks explicitly against any migrated database. Each one
seeds its own uniquely keyed rows and leaves them in place, so each can be rerun (#282).
The account-administration check needs a database with no administrator except those
the live tests created (usernames `live-admin-test-*`, which it retires before it
runs). It shares a lock with the signing check, so a full `-- --ignored` run is safe:

```sh
DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_queue_query_reads_pages_filters_and_metadata -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_working_record_round_trip -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_decision_revision_round_trip -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_decision_is_observed_as_a_graded_pair -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_detached_signing_round_trip -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_departure_is_listed_and_acknowledged -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_ack_is_signed_in_a_batch -- --ignored

DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_test' \
  cargo test live_account_administration_round_trip -- --ignored
```

The live tests need a database at `db/110` or later (the lab-effect checks and the
unsigned-ack list need `db/098`, the commit-wait test of #376 needs `db/100`, the class
"does not hold" tests of issue 321 need `db/103`, the lab-effect signing tests of issue
394 need `db/104`, and the ingest "no effect" tests of issue 406 need `db/110`), and `drugref_test` stops at `db/078`. Copy it, migrate the
copy, run the whole ignored set, then drop the copy. Never point these tests at a lab
database:

```sh
createdb -h localhost -p 5532 -U postgres -T drugref_test drugref_review_class_scratch
uv run python -c "import psycopg; from drugref import db; c = psycopg.connect('host=localhost port=5532 dbname=drugref_review_class_scratch user=postgres'); db.apply_migrations(c); c.commit()"
DRUGREF_REVIEW_TEST_DATABASE_URL='postgresql://postgres@localhost:5532/drugref_review_class_scratch' \
  cargo test -- --ignored --test-threads=1
dropdb -h localhost -p 5532 -U postgres drugref_review_class_scratch
```

`src/decision_targets/commit_tests.rs` runs each ruling write against a rival writer that
takes the same key first, and expects the 409 `stale_form` (#322).

The lab-effect tests are every `#[ignore]` test in `src/lab_effects_tests.rs`,
`src/class_lab_effects_tests.rs` (class search and record),
`src/class_lab_effects/default_analyte_tests.rs` (the analyte a class opens on),
`src/class_lab_effects/no_cover_tests.rs` (the members a class "no" does not cover, and
where a class "no" is listed), `src/class_lab_effect_write_tests.rs` (class rulings and
withdrawals), `src/class_lab_effect_signing_tests.rs` (with the drug arm's
`live_lab_effect_revision_of_another_pair_is_refused`), `src/no_effect_tests.rs`,
`src/no_effect_change_tests.rs`, `src/no_effect_unmask_tests.rs` (issue 395's unmasked
list), `src/lab_effect_write_tests.rs`,
`src/class_no_effect_tests.rs` and its child `src/no_effect_race_tests.rs` (the "no
effect" dry run of issue 321, and the drug and class writes' previews, guards and
overlapping-writes race), plus
`live_lab_effect_queue_rows` (`src/queue.rs`) and `live_lab_effect_signing_round_trip`
(`src/lab_effect_signing.rs`). Each runs alone too, for example
`cargo test live_class_withdraw_then_reassert -- --ignored`. `--test-threads=1` is the
safe default; the queue tests also pass in parallel because they read a page and its
counts in one `REPEATABLE READ` snapshot.

`live_only_a_live_session_of_an_active_reviewer_is_let_in`
(`src/router_session_tests.rs`) is the only test of which session tokens the service
accepts: unknown, expired, revoked and inactive-reviewer tokens get 401, and a reviewer
on an administrator route gets 403.

`live_every_validating_route_refuses_invalid_input_with_its_message`
(`src/router_validation_tests.rs`) sends one invalid request to every route that
validates its input, with a live administrator session, and expects 400 with the
validation's own message. For most routes it is the only test that fails when the
validation is removed. It seeds an administrator, so it holds the account tests' lock
and names the account `live-admin-test-*`. A new authenticated route must be added to
one of that file's three lists (refused with a message, parsed behind the handler, or
no input), or its database-free test fails.

`live_class_departure_lists_both_sides_leavers_by_name` (`src/departures.rs`) covers
the class grain of the departures list: a class ruling that loses one drug on each
side.

CI runs the whole ignored set on every pull request (the `rust` job in
`.github/workflows/ci.yml`), against an empty database it migrates with
`drugref migrate`. The live tests need no ingested data: each seeds its own rows.
