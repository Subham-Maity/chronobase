# Back up a database on a VPS

[← Back to README](../README.md)

Opening PostgreSQL (`5432`) or MongoDB (`27017`) to the internet just to back it up is risky. Instead, run ChronoBase's small agent on your server. Your desktop connects to the agent, the agent makes the backup locally, and the file is sent back encrypted. The temporary copy on the server is deleted afterwards.

VPS pull supports **PostgreSQL** and **MongoDB**. The matching [database tools](INSTALLATION.md#database-tools) must be installed on the server.

## Set it up

### 1. On your server

Create a pairing key, and list the database the agent is allowed to back up:

```bash
chronobase agent-init --bind 0.0.0.0:9443 \
  --allow-url "postgresql://user:password@127.0.0.1:5432/app"
```

Copy the pairing key and fingerprint it prints. Then start the agent, allowing only your own IP address:

```bash
chronobase --agent --bind 0.0.0.0:9443 --allow-ip <YOUR_IP>
```

`--allow-url` is required for each database. Without it the agent refuses every request. For extra safety, bind to `127.0.0.1` and connect through SSH or Tailscale.

### 2. In the desktop app

1. Open **VPS & Migrate** and click **Add VPS peer**.
2. Enter a name, the address (`your-server:9443`), the engine and the pairing key.
3. For **Remote DB URL**, enter exactly the same URL you passed to `--allow-url`.
4. Check that the SHA-256 fingerprint matches the one your server printed.
5. Choose where pulled backups go: your backups folder only, or straight into a local database as well.
6. Click **Pull**.

Schedules include VPS databases too. From a terminal, use `chronobase pull <vps-name>`.

> [!NOTE]
> Pulled backups are encrypted in transit, but they are saved unencrypted on your computer and are not uploaded to S3.

## Copy one database into another

Click **Migrate DB → DB** on the **VPS & Migrate** page. Choose a source (a VPS or a direct connection) and a destination of the same type. ChronoBase checks that the types match, and for PostgreSQL that the major versions match. The destination's contents are replaced.

## How the connection is secured

- **Pairing key:** a random 256-bit key created by `agent-init`. On the server it is stored in `chronobase-agent.json`, readable only by your user.
- **Both sides prove who they are:** the desktop and the agent each prove they hold the key without sending it (HMAC-SHA256 challenge and response). Old or repeated messages are rejected.
- **Encrypted transfer:** every connection gets its own session key, and all data is encrypted with ChaCha20-Poly1305.
- **Limited access:** the agent backs up only the URLs you listed, accepts only the IP addresses you allowed, and temporarily blocks an address after 5 failed attempts.
- **Checked, then cleaned up:** the desktop verifies the SHA-256 checksum before the server's temporary copy is deleted. If the connection drops, the temporary copy is still removed.

The implementation is in [`crates/core/src/bridge`](../crates/core/src/bridge).
