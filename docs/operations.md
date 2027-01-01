# Backups and working by hand

If anything fails, the event goes on with the official systems. [Leer en español](operations.es.md).

## Backup and restore

The server attempts to create a verified SQLite backup in `$DATA/backups/` every 15 minutes. To create a copy on demand at a new private destination, run this command.

```sh
./fieldops backup "$DATA" real "$DATA/backup.sqlite3"
```

Keep `real.operator-key` with 0600 permissions. Photos are outside the SQLite database, but every backup in `$DATA/backups/` also copies them to `$DATA/backups/photos/`. To take everything on a USB drive, copy the whole `backups/` folder and `real.operator-key`, and check that the photos are there. Keep that drive private. The `fieldops backup` command copies only the database; in that case copy `photos/` separately.

To restore, create another 0700 directory. Copy the backup as `real.sqlite3`, the matching key as `real.operator-key`, and the photos into `photos/`. Start in `real` mode using the restored directory. Before switching operations, verify that you can sign in and that the expected event, revision, and photos are present. Keep the original directory. To roll back to an earlier version, use the pre-upgrade backup and its matching binary.

## After the event

Everything the server saved is in the `$DATA` folder and the copies you made: records, ISSUE photos and keys. Your Nexus key is in the file you chose, and each phone keeps only its own access key. Photos of robots can show people, so take only the ones you need, and delete the folder and its copies when you no longer need them.

## Manual operation

If a source fails, the FTA or assigned FTAA can enter the MATCH manually in FieldOps. Confirm the schedule and official status in FTC Live and the queue in Nexus. If FieldOps stops responding, coordinate FIELD reset, technical readiness, and handoff verbally. The event continues with official systems.
