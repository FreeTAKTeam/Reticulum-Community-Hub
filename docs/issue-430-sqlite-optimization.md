# SQLite persistence and concurrency: issue 430

How the Rust server uses SQLite after
[issue 430](https://github.com/FreeTAKTeam/Reticulum-Community-Hub/issues/430)
and its parts 431 to 436.

## Rules for server code

- **Connections.** Requests take a connection from `AppState.store_pool`
  (`read` or `write`) and return it by dropping it. Migrations run when the
  server starts, and on the first write after a purge. Broker lanes keep their
  own connection. A purge closes every pooled connection before and after it
  deletes the database.
- **Transactions.** A transaction on a write connection reserves the database when
  it starts, so writers wait for each other instead of failing with "database is
  locked". Several reads that need one snapshot use `read_transaction`, which
  reserves nothing.
- **Async threads.** HTTP handlers run on blocking threads (`offload::handler`),
  so they may call SQLite directly. WebSocket loops and workers use
  `offload::blocking`. Routes that can wait for the Reticulum daemon or the
  media server have their own permits, so they cannot hold up database routes.
- **In-memory copies.** A change to a cached list takes
  `commit_order::begin`, commits to SQLite, then takes the list's write lock
  only to publish. A failed commit leaves the list unchanged, and readers never
  wait for a commit. Taking the order twice on one thread returns an error
  instead of hanging.
- **Reads.** Read-only mission and checklist commands load the rows they answer
  from, not whole tables.
- **Messages.** A queued message and its `message_sent` event commit together.
- **Broker lanes.** Stored work wakes the next lane at once. Each lane still
  checks the database every second, in case a wakeup was missed.

## Durability

`synchronous=FULL` stays. The broker acknowledges a message to the daemon after
the commit, and the daemon then forgets it. With `NORMAL`, a power failure could
lose commits that were already acknowledged. The write-ahead log checkpoints
every 1000 pages (about 4 MiB), well below the 64 MiB guard.

## Schema 12

`rch_broker_dispatch.destination` lets receipts be combined without decoding the
stored requests of the other recipients. `rch_identity_directory.destinations`
lets the directory search look at one table. The migration first writes
`.pre-migration-v12.bak` and keeps every dispatch row. It applies as one
transaction. A stored request that is not valid JSON gets no destination. As with
earlier schemas, an older server must not write to an upgraded database.

## Measurements

Release build, one run each on the same development computer while other builds
were running, with 100,000 announced identities. "Before" is `main` at `3ae8ab8`.

| Operation | Before p50 / p95 | After p50 / p95 |
| --- | ---: | ---: |
| Get a connection and read | 1.47 / 1.57 ms | 0.003 / 0.005 ms |
| Durable commit of a 4 KiB message | 1.18 / 1.90 ms | 0.76 / 1.60 ms |
| Receipt for a 256-recipient message | 6.58 / 9.48 ms | 1.30 / 2.78 ms |
| Directory search by name | 122 / 127 ms | 18.6 / 19.5 ms |
| Directory search by destination | 119 / 129 ms | 16.7 / 17.2 ms |

The largest write-ahead log was 1.2 MB before and 4.2 MB after. To repeat it,
give the probe a database path that does not exist yet:

```bash
cargo run --release -p r3akt-rch-core --example storage_latency_probe -- probe.db 100000
```

These are local measurements of the storage layer. They do not cover a live hub
under load or a long soak.

### Copy of a production database

The probe has no connected clients, so it missed a slow directory query. A copy
of a production database (407 MB, 217,129 identities, 51 clients) showed it. The
query scanned the client list once per identity, and every identity state once
per page. Median query time on that copy, with the count, on the development
computer:

| Request | `3ae8ab8` | First version | Now |
| --- | ---: | ---: | ---: |
| Search with 94 matches | 1,361 ms | 659 ms | 80 ms |
| Search without a match | 1,711 ms | 629 ms | 69 ms |
| Recent list | 729 ms | 742 ms | 152 ms |
| Full list | 612 ms | 775 ms | 162 ms |

The upgrade of that copy to schema 12 took 9 seconds, mostly for the backup. It
needed up to 515 MB of extra disk space, and every existing row was unchanged.
Later starts took less than a second. A smaller server will be slower.
