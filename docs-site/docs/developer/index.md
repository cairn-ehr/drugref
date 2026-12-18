# Developer guide

drugref is one repository with three execution surfaces: the Python ingest/operator
tooling, the Rust reviewer service, and the Tauri/Svelte reviewer application. They
share PostgreSQL as the integrity boundary but are built and tested independently.

## Prerequisites

- Python 3.12 or newer and [uv](https://docs.astral.sh/uv/)
- PostgreSQL 18 or newer
- Rust (CI pins the toolchain in `.github/workflows/ci.yml`, currently 1.98.0)
- Node.js and npm for the reviewer frontend
- the [Tauri 2 platform prerequisites](https://v2.tauri.app/start/prerequisites/) for
  native application builds

## House rules

These hold for every language and layer, tests and migrations included:

- **Test first.** Write the failing test, then the code. All tests pass before a commit.
- **Licensing is a blocker.** All code is AGPL-3.0. Check every new dependency and every
  bundled data source for AGPL compatibility *before* adding it; encumbered sources
  attach only as node-local, separately licensed plug-ins. See
  [licensing is a blocker](../decisions/licensing-is-a-blocker.md).
- **Small, pure, documented.** Prefer pure functions in small reusable modules; keep
  files under about 500 lines (a test sweeps every Python module); give every module,
  public type and function a docstring a junior contributor can follow; name every
  behavioural constant.
- **No technical debt.** Fix an error where you find it, or file a GitHub issue.

The full wording—docstrings, named constants, complete typing—is in
[`CONTRIBUTING.md`](https://github.com/cairn-ehr/drugref/blob/main/CONTRIBUTING.md).

## Where the working notes are

The public site holds decisions that currently stand. The repository holds the working
state, and a new contributor (or coding agent) reads it in this order:

| file | what it holds |
| --- | --- |
| [`CLAUDE.md`](https://github.com/cairn-ehr/drugref/blob/main/CLAUDE.md) | the stable rules and commands, short on purpose |
| [`docs/HANDOVER.md`](https://github.com/cairn-ehr/drugref/blob/main/docs/HANDOVER.md) | where the work stands now: the next steps, open owner questions and the current test database; rewritten every session and kept under the line bound its header states |
| [`docs/PROJECT-NOTES.md`](https://github.com/cairn-ehr/drugref/blob/main/docs/PROJECT-NOTES.md) | traps, state by layer, how to run and test, the schema and code map, the open-issue ledger; edited in place |
| [`docs/ROADMAP.md`](https://github.com/cairn-ehr/drugref/blob/main/docs/ROADMAP.md) | slice order, with every measured figure |
| [`docs/superpowers/specs/`](https://github.com/cairn-ehr/drugref/tree/main/docs/superpowers/specs) | the dated, immutable design specs and results records; where a spec and the notes disagree, the spec wins |

## Python and PostgreSQL

Install the locked development environment, apply the ordered migrations to a database
you control, and inspect its ingest state:

```sh
uv sync
uv run drugref --dsn 'postgresql://localhost/drugref_dev' migrate
uv run drugref --dsn 'postgresql://localhost/drugref_dev' status
```

The migration command records checksums and refuses drift. Merged migration files are
immutable; schema corrections belong in a new numbered migration. Read the latest
migration that touches an object for its actual shape.

Ingest parsers under `src/drugref/ingest/` are pure and streaming and never touch the
database; the matching `*_run.py` orchestrator owns the transaction and is the only
writer for its source. A per-source rebuild deletes and rebuilds only that source's
projection.

Install the commit-message guard once per clone. It refuses a commit body in which a
GitHub closing keyword sits next to an issue reference, so an issue is never closed by
accident (`git commit --no-verify` is the escape for a deliberate close):

```sh
git config core.hooksPath .githooks
```

The main Python checks are:

```sh
scripts/run-db-gated-tests.sh      # the full suite, with DRUGREF_TEST_DSN set
uv run ruff check .
```

Most of the suite needs a database. Without `DRUGREF_TEST_DSN` those tests **skip** and
a bare `uv run pytest` still exits 0, so use the script (or set the variable yourself):
a skip is not a pass. In CI, the suite fails rather than skips when the database is
missing.

The PostgreSQL-backed tests do not run in the database `DRUGREF_TEST_DSN` names. Each
pytest session creates its own `<dbname>_pid<pid>_<token>` database beside it, migrates
that, and drops it at teardown, so two sessions at once are safe. The DSN's role
therefore needs the `CREATEDB` privilege; without it every database-backed test errors
on `CREATE DATABASE`. Still keep the test DSN separate from any database holding
reviewer accounts, signing keys or work you intend to keep.

### The role that runs an ingest

If you split roles — an administrator applying migrations, a separate application role
running the ingests — the ingest role must be able to `ANALYZE` the tables it writes.
Grant it ownership, or `MAINTAIN`:

```sql
GRANT MAINTAIN ON ALL TABLES IN SCHEMA drugref TO drugref_app;   -- PostgreSQL 17+
```

This is not tidiness. Several ingests analyse a table immediately after bulk-loading it,
because PostgreSQL plans a foreign-key check at first use — while the parent still looks
empty — and pins that plan for the rest of the load. One measured run spent **630 s** on
a single `COPY` for want of statistics that cost 112 ms to gather.

PostgreSQL does not raise when a role may not analyse a table named in an explicit
`ANALYZE`: it emits a warning, skips the table, and reports success. drugref installs a
server-message handler on every connection — so warnings and notices from the database
appear in the log rather than being discarded — and an ingest **refuses to continue**
when the server says it skipped an `ANALYZE`, naming the role and quoting the server. A
run that could not gather its statistics is not allowed to look like a run that did.

Two server settings decide whether drugref can tell:

| setting | default | if it is changed |
| --- | --- | --- |
| `client_min_messages` | `notice` | above `warning`, the server never sends the warning, so drugref cannot quote it |
| `track_counts` | `on` | off, and `pg_stat_all_tables.analyze_count` cannot witness the work either |

Either one alone is fine — drugref checks the statistics three independent ways and
each covers where another is blind. **If both are changed, an ingest refuses before it
starts**, rather than running on evidence it already knows it cannot collect. If you
silence server messages for the ingest role (`ALTER ROLE … SET
client_min_messages='error'`), leave `track_counts` alone.

### The input archive

`DRUGREF_ARCHIVE` (an absolute path) makes every ingest keep its input files,
content-addressed, so a release can be verified and replayed (`drugref audit archive`,
`drugref audit replay`). Unset, no archive is read or written and `drugref publish`
warns that the release cannot be reconstructed. Publishing refuses if any run was
ingested before the archive was set, so a production database is built from nothing
with it set.

### Checklists that tests enforce

Several repository rules are guarded by tests that fail when a new piece of code is not
registered with them:

- **A new table that no ingest rebuilds** (anything curated) is either in the release
  export or listed in `release_archive.NOT_EXPORTED` with its reason
  (`tests/test_release_export_coverage.py`), so a replay cannot silently drop it.
- **A new table with one live row per key** uses the shared single-live guard
  (`forbid_multiple_live_assertions`), which holds only under READ COMMITTED.
- **A new command-line write to such a table** joins `tests/test_cli_lost_races.py`, so
  a writer that loses a race prints one line saying nothing was written, not a
  traceback.
- **A new reader of `curated_lab_effect`** joins
  `tests/test_lab_effect_reader_contract.py` (a withdrawn ruling states nothing).
- **A new authenticated service route** is listed in one of the route lists in
  `reviewer-service/src/router_validation_tests.rs`.
- **A new field the app reads from the service** is optional in `reviewer-domain`, and
  the screen says "unavailable" when an older service does not send it: the app and
  service exchange no version.

## Reviewer service

The desktop app never connects directly to PostgreSQL. Run the separately authenticated
service against a dedicated, migrated database:

```sh
cd reviewer-service
DATABASE_URL='postgresql://localhost/drugref_reviewer_dev' cargo run
```

The service binds to `127.0.0.1:8787` by default. `DRUGREF_REVIEW_BIND` changes the
listen address. Production deployment belongs behind HTTPS; it owns authentication,
authorisation and database transactions, while clients hold only revocable bearer
sessions.

Run the Rust checks the way CI does, from each crate's directory (the repository is not
a Cargo workspace):

```sh
cd reviewer-domain   # and again in reviewer-service
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

The live tests against a populated database are `#[ignore]`d by default. They need
`DRUGREF_REVIEW_TEST_DATABASE_URL` pointing at a database migrated to `db/100` or later:
copy the test database, migrate the copy, run
`cargo test -- --ignored --test-threads=1`, then drop the copy. The service
[README](https://github.com/cairn-ehr/drugref/blob/main/reviewer-service/README.md)
has the exact recipe and lists each live check. CI runs them all.

## Reviewer application

Start the service first, then run the Tauri application:

```sh
cd reviewer-app
npm install
npm run check
npm run tauri dev
```

Debug builds use `http://127.0.0.1:8787` unless
`DRUGREF_REVIEW_SERVICE_URL` is set. Release builds require an explicit HTTPS service
URL. `npm run dev` opens a clearly labelled, representative browser preview for layout
work only; it has no authenticated native fallback and cannot be used for clinical
review.

The app's checks:

```sh
cd reviewer-app
npm run check        # Svelte and TypeScript type check
npm test             # vitest table tests on the pure helpers in src/lib/
npm run build
npm audit
cd src-tauri && cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked
```

A pure helper in the app gets a test in `src/lib/*.test.ts`. When a screen has to branch
on why a request failed, it reads the error's code, never its text.

## Continuous integration

| workflow / job | runs |
| --- | --- |
| `tests` / `lint` | `uv run ruff check .` |
| `tests` / `pytest` | the full Python suite against a PostgreSQL 18 service, and fails if anything was skipped |
| `tests` / `rust` | `reviewer-domain` and `reviewer-service`: fmt, clippy, unit tests, then the live tests on a migrated database |
| `tests` / `reviewer-app` | the desktop core under `reviewer-app/src-tauri`: fmt, clippy, tests |
| `tests` / `reviewer-app-frontend` | `npm run check` and the vitest suite |
| `tests` / `loop-driver` | the tech-debt loop driver's own tests |
| `pr-body` | fails a pull request whose description would close an issue by accident; write a deliberate close **alone on its own line** |
| `docs` | the strict documentation build; publishes the site from `main` |

The tech-debt loop (`scripts/techdebt-loop.sh`) is an optional driver that works
GitHub issues labelled `loop:ready` one fresh coding-agent session at a time; it is not
part of an ordinary contribution.

## Public documentation

The website source is under `docs-site/`. Strict mode turns broken links and nav entries
with no file into failures (a page missing from the nav is only reported, so add new
pages to `mkdocs.yml` yourself):

```sh
uv run --group docs mkdocs build --strict -f docs-site/mkdocs.yml
```

Pull requests that touch `docs-site/` run this build. A successful push to `main`
publishes the generated site to [docs.drugref.org](https://docs.drugref.org/).

## Where to go deeper

- [Architecture](../architecture/index.md) explains the trust boundaries.
- [Design decisions](../decisions/index.md) are the current public decisions and are
  updated in place.
- Accepted derivations and implementation plans remain in the repository's
  [`docs/superpowers/`](https://github.com/cairn-ehr/drugref/tree/main/docs/superpowers)
  tree.
