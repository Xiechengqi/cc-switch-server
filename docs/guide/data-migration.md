# Server Data Directory Migration

tokenswitch-client does not provide generic configuration import/export. Move a
server to a new host by copying its complete data directory while both the old
and new processes are stopped.

The default directory is `$HOME/.tokenswitch-client`. A deployment using
`--config-dir` or `TOKENSWITCH_CLIENT_CONFIG_DIR` must migrate that resolved path
instead.

## Preconditions

1. Record `tokenswitch-client version` on the source host. Run the same or a newer
   compatible build on the target host.
2. Record the service user, data-directory path, startup flags, and environment.
3. If `TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY` is set, transfer that secret
   through the deployment secret manager. It takes precedence over
   `accounts.key` and must remain byte-for-byte identical. The same root key
   decrypts Account tokens and, through a purpose-separated HKDF key, S2
   Provider credential slots.
4. Confirm the target can reach the configured Router and all upstream Provider
   endpoints directly. Server does not use system or application-level outbound
   proxies.

## Cold Migration

1. Stop tokenswitch-client on the source host and verify no process is writing the
   data directory.
2. Archive or synchronize the complete directory, including hidden files,
   permissions, `accounts.json`, `accounts.key`, `server.json`, `providers.json`,
   Share/tunnel state, the complete `usage/` directory, logs, and backup snapshots.
3. Verify the transfer with a checksum or an equivalent integrity check.
4. Keep tokenswitch-client stopped on the target, place the directory at the
   resolved target path, and restore ownership to the target service user.
   Directories should remain private and secret-bearing files must not become
   group/world readable.
5. Apply the source `TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY` on the target when
   the source used that environment variable.
6. Start only the target instance. Never run source and target concurrently:
   they share the Router installation identity, Client subdomain, and Share
   tunnel identities.

Example archive flow for the default root-owned installation:

```bash
rc-service tokenswitch-client stop
tar -C /root -cpf /tmp/tokenswitch-client-data.tar .tokenswitch-client
sha256sum /tmp/tokenswitch-client-data.tar

# On the target, with tokenswitch-client still stopped:
tar -C /root -xpf /tmp/tokenswitch-client-data.tar
chown -R root:root /root/.tokenswitch-client
chmod 700 /root/.tokenswitch-client
rc-service tokenswitch-client start
```

Adapt the service manager, user, group, and path to the deployment. Do not place
the archive in source control or an unencrypted public location.

## Acceptance

After startup, verify all of the following before deleting the source copy:

- Startup logs show no account decryption, store decode, or Router signature
  error.
- Existing password/email login works and the owner identity is unchanged.
- OAuth accounts load without `needs relogin`; an explicit subscription refresh
  and a Provider model test succeed.
- The existing Client URL reconnects in Router without creating a second Client.
- Every Share URL reconnects with the same binding, owner, ShareTo ACL, limits,
  and market state.
- Recent usage/request history is present with its Token totals and dimensions.
- Historical Usage rollups remain present even when request detail is older than
  the 32-day detail-retention window.

For rollback, stop the target before restarting the untouched source instance.
Do not allow both instances to reconnect to Router at the same time.

The Web UI backup/restore feature remains an operational snapshot mechanism for
one installation. It is not a replacement for complete data-directory migration.

## Provider Store Format

Do not combine host migration with an implicit Provider format conversion.
Existing S1 installations remain S1 after an ordinary startup; fresh data
directories write S2 on the first Provider commit. To convert an existing
installation, run the read-only preflight first:

```bash
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-provider-store
```

Stop the Server before every write action. `--apply` creates and validates an
S1 snapshot before replacing `providers.json`; `--rollback` restores that
snapshot; `--cleanup-snapshot` is the only supported deletion path:

```bash
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-provider-store --apply
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-provider-store --rollback
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-provider-store --cleanup-snapshot
```

The data-directory lock rejects these actions while another Server process is
running. Keep `provider-migrations/s1-to-s2/` through the compatibility window.
S1 and older-Web readers cannot be removed until two stable bridge releases and
at least 14 observation days have been recorded.

S2 protects against disclosure of an isolated `providers.json` or Provider-only
backup that does not contain the root key. It does not protect against disclosure
of the complete data directory, the environment root key, or compromise of the
Server OS user. A staged restore of S2 data must have the matching `accounts.key`
or environment key before any live file is replaced.

## Server SQLite Authority

A Server started from an empty data directory commits SQLite directly. An
existing installation keeps its legacy JSON files authoritative until the
administrator migrates it; USD-equivalent Share quotas stay unavailable until
then.

The usual path is the Web admin: **Settings → General → Data storage →
Migrate and restart** (deep link `?view=settings&section=server-storage`).
It records a one-shot request in `server-store-activation-request.json` and
restarts the Server. The next start, holding the data-directory lock, rebuilds
or verifies the shadow, writes the read-only legacy backup under
`migration-backups/` and commits. If that fails before the `prepared` step, the
Server starts on the legacy files as before and the card shows the error, with
retry and cancel. The transition is one-way; use the rollback export below to
go back.

Offline alternative: Provider S1 -> S2 conversion must be complete before a
non-empty Provider store can enter SQLite. Keep the Server stopped and run the
read-only preflight first:

```bash
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-server-store
```

The preflight validates legacy stores or an existing shadow but does not create
a database or marker. Apply the authority transition explicitly:

```bash
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-server-store --apply
```

The command creates or verifies the shadow, then advances the durable
`shadow_verified -> prepared -> committed` state machine. It is idempotent and
can be rerun after interruption. Once committed, SQLite is the sole authority;
root-level Provider, Account, Share, and Usage legacy files are retired into a
read-only migration backup and are never imported again.

For a one-release-window downgrade, export the current committed state to a new
directory while the Server is stopped:

```bash
tokenswitch-client --config-dir "$CONFIG_DIR" config migrate-server-store \
  --rollback-export /secure/tokenswitch-client-legacy-export
```

The destination must not already exist. The export contains current encrypted
Provider/Account/Share payloads, rebuilt current Usage, and `accounts.key` when
the key is file-backed. If the installation uses
`TOKENSWITCH_CLIENT_ACCOUNTS_ENCRYPTION_KEY`, supply the same environment key to
the older binary. Validate the export in isolation before replacing any live
directory; the command never performs that replacement itself.
