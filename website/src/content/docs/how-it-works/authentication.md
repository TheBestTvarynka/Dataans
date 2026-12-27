---
title: Authentication
description: How the app signs in with Cloudflare Access and how a group proves its password to the sync server.
---

The sync server has two checks. The first check answers the question "may this person use the server?". The second check answers "does this device belong to the group?".

| Check | Question | How it works |
|---|---|---|
| Cloudflare Access | May this person use the server? | Sign-in page and a Cloudflare token |
| Sync device group | Does this device know the group password? | Authentication key and a group token |

## Why two checks

The group password is enough to protect the group data. But the server is on the public internet. Without the first check, anyone can create groups on your server and fill your storage.

We did not want to write our own registration, password reset, and two-factor authentication. [Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/policies/access/) does all of this. The server owner makes a list of people who can sign in. Cloudflare stops everyone else before the request reaches the server.

Cloudflare knows the person. It does not know anything about groups. So the group check is separate, and it is done by our server.

> [!IMPORTANT]
> Signing in does not give access to any notes. A person who signed in still needs the group name and the group password.

## Sign-in with Cloudflare Access

```mermaid
sequenceDiagram
    participant A as App
    participant W as Sign-in window
    participant C as Cloudflare
    participant S as Server
    A->>W: Open sign-in page
    W->>C: Request the page
    C->>W: Ask to log in
    W->>C: Log in
    C->>S: Forward with token
    S->>W: Page with a button
    W->>A: Token from the cookie
    A->>S: Check the token
    A->>A: Save the profile
```

Step by step:

1. The app opens a separate window with the page `/health/authorize.html` of your sync server.
2. Cloudflare sees that there is no valid session and shows its own login page.
3. You log in. Cloudflare sets the `CF_Authorization` cookie and opens the page of our server.
4. You click **Let me in!**. The page reads the cookie and passes the token to the app.
5. The app sends a test request to `/health/auth` with this token.
6. If the token works, the app saves it with the server address in `profile/profile.json` and closes the window.

The page in the sign-in window comes from the internet, so it must not have access to the whole app. It can call only the sign-in command. The list of allowed addresses is a part of the app: see [`cf-auth.json`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/capabilities/cf-auth.json). The app also allows `localhost`, for a local server.

### How the server checks the Cloudflare token

Cloudflare adds the `cf-access-jwt-assertion` header to every request. It contains a signed token (JWT). The server does not trust the header by itself. It does these steps:

1. Read the key ID from the token header.
2. Download the public keys of your Cloudflare team from `https://<team>.cloudflareaccess.com/cdn-cgi/access/certs`.
3. Find the key with this ID.
4. Check the signature, the expiration time, and the audience. The audience is the ID of your Cloudflare application.

If a step fails, the server responds with `401 Unauthorized`. So a request that somehow goes around Cloudflare is rejected too. The code is in [`routes/mod.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/web-server/src/routes/mod.rs).

### When the session expires

A Cloudflare session has a limited lifetime. The server owner sets it in Cloudflare. The app checks the expiration time before every request, so it does not send an expired token.

If the session expires, the app opens the sign-in window during the synchronization. After you sign in, the app repeats the synchronization once. If you close the window, the app shows the error.

## Group authentication

A device proves that it knows the group password. It uses the [authentication key](./encryption.md) for that. The key is derived from the password, but it is not possible to compute the password or the encryption key from it.

```mermaid
sequenceDiagram
    participant D as Device
    participant S as Server
    D->>S: Name hash and auth key
    S->>S: Find group, check key
    S->>D: Group token
    D->>S: Request with group token
    S->>S: Check token and group
    S->>D: Response
```

### Group registration

You can create a group without the internet. The server learns about it during the first synchronization:

1. The device tries to authenticate. It sends the SHA-256 hash of the group name and the authentication key.
2. The server does not know this group and responds with `401`.
3. The device sends a registration request: the group ID, the name hash, and the authentication key.
4. The server hashes the authentication key with [Argon2](https://en.wikipedia.org/wiki/Argon2) and a random salt. It saves only this hash.
5. The server responds with a group token.

| Server response | Meaning |
|---|---|
| `409 Conflict` | The server already has a group with this name or ID |
| `410 Gone` | A group with this ID was deleted |

**Why hash the authentication key again?** The key works like a password for the server. If someone steals the database, they must not be able to use what they find there. With the Argon2 hash, they cannot log in to the group.

### Wrong name or wrong password

If the name is unknown or the key is wrong, the server responds with the same message: `invalid group credentials`. So the response does not reveal whether a group with this name exists. The app shows "invalid group name or password".

### Group token

It is slow to check an Argon2 hash. It is slow by design. So we do it once and give the device a token for the next requests.

The group token is a JWT signed with HMAC-SHA256. It contains three values: the group ID, the creation time, and the expiration time. The device sends it in the `dataans_group_token` header.

- **Lifetime.** The token is valid for 7 days.
- **Signing key.** Only the server knows it. It is set in the `DATAANS_WEB_SERVER_GROUP_TOKEN_KEY` variable and must be at least 32 bytes.
- **Storage.** The app keeps the token only in memory. It gets a new token at the start of every synchronization.
- **Renewal.** The app also requests a new token when less than one day is left, or when the server responds with `401`. In the second case, the app repeats the request once.

The server reads the group ID **only from the token**. The URL does not contain it. So a device cannot ask for the data of another group by changing the URL.

The server also checks that the group still exists. If the group was deleted, a valid token does not help: the response is `410 Gone`.

The code is in [`token.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/web-server/src/services/token.rs) and [`group.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/web-server/src/services/group.rs).

## Version check

The app and the server must understand each other. The app sends its version in the `dataans_version` header, for example `0.4`. It contains only the first two numbers.

The server compares it with its own version. If they are different, the response is `400 Bad Request`. The last number of the version does not matter: `0.4.0` and `0.4.3` work together.

This check is strict on purpose. An old app could upload data in an old format, and it is hard to fix such data later. It is better to stop early and ask the user to update.

## All checks together

| Request | Cloudflare | Version | Group token |
|---|---|---|---|
| Server health check | no | no | no |
| Sign-in page and token check | yes | no | no |
| Create a group, get a token | yes | yes | no |
| Files from the time before groups | yes | yes | no |
| Operations, files, delete the group | yes | yes | yes |
