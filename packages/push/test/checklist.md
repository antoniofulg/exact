# Push through APNs, on a simulator and a device (LLP 1133.004 §9 P9)

What the drive (`drive.mjs`) cannot do: send through Apple's push service,
which needs the team's APNs auth key, and sign against a profile with Push
Notifications. A person with the key runs these. Each step names what to see;
a step that shows something else is a finding. The docs claim the APNs path
and the device only after the step that shows it has passed.

## What the account must have first

- An APNs auth key for the team (Certificates, Identifiers & Profiles ›
  Keys, with Apple Push Notifications service): the `.p8` file, its key id,
  and the team id.
- For the device steps, the App ID of the app being run registered with Push
  Notifications, and a development profile for it that includes the phone;
  then an Ad Hoc profile for it. An app with
  `modules/apple/notification-service/` also needs the exact App ID
  `<app id>.notifications`, and development and Ad Hoc profiles for it with
  the app's App Group and shared Keychain group.

## Sending one push

`TOKEN` is the device token the app shows (the fixture's `token` row, or the
journal); `TOPIC` is the app's bundle id; `HOST` is
`api.sandbox.push.apple.com` for a simulator and a development build,
`api.push.apple.com` for an Ad Hoc, TestFlight or App Store build.

```sh
KEY=AuthKey_XXXXXXXXXX.p8 KEY_ID=XXXXXXXXXX TEAM_ID=XXXXXXXXXX
JWT=$(KEY=$KEY KEY_ID=$KEY_ID TEAM_ID=$TEAM_ID bun -e '
  const pem = await Bun.file(process.env.KEY).text();
  const der = Buffer.from(pem.replace(/-----[^-]+-----|\s/g, ""), "base64");
  const key = await crypto.subtle.importKey("pkcs8", der, { name: "ECDSA", namedCurve: "P-256" }, false, ["sign"]);
  const b64 = (x) => Buffer.from(typeof x === "string" ? x : new Uint8Array(x)).toString("base64url");
  const head = b64(JSON.stringify({ alg: "ES256", kid: process.env.KEY_ID }));
  const claims = b64(JSON.stringify({ iss: process.env.TEAM_ID, iat: Math.floor(Date.now() / 1000) }));
  const sig = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, Buffer.from(`${head}.${claims}`));
  console.log(`${head}.${claims}.${b64(sig)}`);')
curl -v --http2 "https://$HOST/3/device/$TOKEN" \
  -H "authorization: bearer $JWT" -H "apns-topic: $TOPIC" -H "apns-push-type: alert" \
  -d '{"aps":{"alert":{"title":"Delayed","body":"The 9:41 now leaves at 9:52"},"sound":"default"},"navigate":"/thread/42"}'
```

APNs answers `HTTP/2 200` with an `apns-id` header. `400 BadDeviceToken`
means the token belongs to the other environment (the other `HOST`).

## Simulator (an Apple silicon Mac)

1. `bun packages/push/test/drive.mjs --bound --sim <udid> --keep`: the drive
   prints the token's length, confirms `subscription.apple.environment` is
   `"development"`, and keeps the app. Read the token with
   `bun exact.mjs agent ios --bind push tree` in the kept app (the `token` and
   `environment` rows). Measured 2026-11-11 on an iPhone 17 Pro simulator, iOS
   27.0: the simulator answered a token (80 bytes).
2. Send the push above to `api.sandbox.push.apple.com` with that token and the
   kept app's bundle id, the app in the background: the banner shows.
3. Tap it: the app opens `/thread/42` (the `got` row reads `/thread/42`, and
   the `route` row `thread /thread/42`).
4. Send it again with the app in front: the banner shows over the app; tap it,
   the same. Then rebuild with `"quiet_push_when_shown": true` in `app.json`,
   tap a push to open `/thread/42`, and check that the `route` row reads
   `thread /thread/42`. Send again while the app is in front: no banner, no
   sound, and no Notification Centre entry appear. Send
   `"navigate": "/thread/99"` (or go Back to `/` first, or background the app
   and send `/thread/42`): the banner shows.

## iPhone

5. In an app that grants `device.notifications` and `device.push` and imports
   `@exact/push` (the fixture, made as `drive.mjs` makes it, with its bundle
   id registered as above): `bun exact.mjs ios --device --run`. The build signs
   `aps-environment` `development`; a profile without Push Notifications is
   refused before building, naming it.
6. Turn on push: the system's prompt; Allow; the token row shows a token
   (32 bytes on a phone, so 64 hex digits) and the environment row reads
   `development` (read from the installed profile).
7. Send to `api.sandbox.push.apple.com`: the banner, on the Lock Screen too;
   tap it, `/thread/42`. Quit the app and tap another: the app launches at
   `/thread/42`.
8. Quit and reopen without pressing anything: the token row shows the same
   token and `development` (the relaunch only reads `pushSubscription()`).
9. Archive with the Ad Hoc profile (`--archive`), install it, turn on push:
   the token differs from step 6's and the environment row reads `production`
   (read from the installed profile despite `ProvisionedDevices`); send to
   `api.push.apple.com`: the banner, and its tap opens the route.
10. In an app that also has a Live Activity taking pushes, the archive of step
    9 builds (registration beside the activity, under `device.push`), and the
    activity's update token and the device token both arrive.
11. With the fixture's notification service extension, send a visible alert
    with `"mutable-content":1`: its displayed title starts `[Exact] `. Lock the
    phone and repeat; the changed alert appears on the Lock Screen. Then make
    the download miss its deadline and confirm the best attempt appears: the
    title still starts `[Exact] ` and no late attachment is added.
12. Inspect the Ad Hoc archive from step 9: it contains
    `Payload/*.app/PlugIns/ExactNotificationService.appex`, the extension is
    distribution-signed before its app, its embedded profile names
    `<app id>.notifications`, and the archive passes the distribution service's
    validation.

## iPhone through Expo

Use an app that exchanges its subscription as
[the reference](../../../docs/reference.md#expo-push-on-ios-and-ipados) shows.
Its bundle id is the one the Expo project named by `extra.eas.projectId` holds
the team's APNs key for. Mocked fetch covers the exchange's request; these
steps cover Expo's answer and the delivery.

13. In a development build of that app, signed as step 5's is, exchange with
    `getExpoPushTokenAsync(subscription, manifest)` (no `development` option;
    `subscription.apple.environment` supplies `"development"`): the call answers
    `ExponentPushToken[…]`.
14. Send to that token with [Expo's push tool](https://expo.dev/notifications)
    and data `{ "navigate": "/thread/42" }`: Expo's ticket and receipt are
    `ok`, the banner shows, and its tap opens `/thread/42`.
15. In an Ad Hoc build of that app, signed as step 9's is, exchange with
    `getExpoPushTokenAsync(subscription, manifest)` (no `development` option;
    `subscription.apple.environment` reads `"production"` from the installed
    profile) and send again: the same.
16. Pass `{ development: false }` against step 13's `"development"`
    subscription: `getExpoPushTokenAsync` throws `TypeError` naming both values
    and sends nothing. To verify Expo's mismatched-environment receipt, pass a
    copy with `environment: null` and `{ development: false }`, send, and record
    that no banner shows and what Expo's receipt reports.

### APNs environment by install kind (owed)

Unit tests (`word.swift`) cover parsing fixture profiles and missing-file
behaviour, and `drive.mjs --bound` covers the iOS simulator (`"development"`).
Every hardware install kind below is owed until a person runs it on a device;
do not claim these rows as verified before then.

| Install kind | Profile in bundle | Expected `subscription.apple.environment` | Status |
|---|---|---|---|
| Development profile (device) | `embedded.mobileprovision` (`aps-environment = development`) | `"development"` | owed |
| Ad Hoc profile (device) | `embedded.mobileprovision` (`aps-environment = production`, `ProvisionedDevices`, `get-task-allow = false`) | `"production"` | owed |
| Enterprise (In-House) profile (device) | `embedded.mobileprovision` (`aps-environment = production`, `ProvisionsAllDevices`) | `"production"` | owed |
| TestFlight (device) | none | `"production"` | owed |
| App Store (device) | none | `"production"` | owed |
| Mac app signed with a push profile | `Contents/embedded.provisionprofile` | the signed `com.apple.developer.aps-environment` | owed |

## Android through Expo

Use the reporter's POCO X6 Pro (Android 14, HyperOS), the Firebase client for
its package id and the Expo project holding that Firebase project's FCM v1
credentials. Build and install the app from the [push recipe](../../../docs/recipes/push.md),
open it once, allow notifications, and register its Expo token with the backend.
Confirm the live subscription has both `android.installationId` and
`android.token`; the latter must be the FCM registration token. Its
`android.appId` must match the installed package, including any variant suffix.

1. Send the recipe's panic alert with the app in front, using the backend or
   [Expo's push tool](https://expo.dev/notifications). Set priority `high`,
   channel `urgencies`, and data `{ "id": "urgency-42", "navigate": "/urgencies" }`.
   Check Expo's ticket and receipt. The app's `push` handler runs once, posts
   on `urgencies` with the app sound and refreshes its list if configured.
2. Press Home and send again with a different id. The notification appears
   without bringing the activity forward. Tap it: `/urgencies` opens.
3. Press Home, then `adb shell am kill <package>`; confirm
   `adb shell pidof <package>` prints nothing. Send again. A headless session
   handles it and posts without opening the activity. Tap: `/urgencies` opens.
   A force-stop is a different platform state and is not this check.
4. Repeat with the screen locked, hear the custom sound, and inspect the
   channel in Settings. Check OEM battery/autostart restrictions separately.
5. Clear the app's Firebase registration through the project's test tooling,
   reopen, and check that a changed FCM token updates the live subscription,
   is exchanged with Expo again and receives the next send.
6. With `"quiet_push_when_shown": true` in `app.json`, open `/urgencies` in
   the foreground activity and send a notification message (top-level `title`
   and `body`, `data: { "navigate": "/urgencies" }`): no notification posts or
   sounds, also with a date picker of the app's open over it. Send one for
   `/other` (or navigate away first, press Home, pull the notification shade
   down over the app, or put another app beside it in split screen and use
   that one): the notification posts and its tap opens `navigate`.

Without this project's configuration, JVM tests cover routing, expiry and
registration callbacks, and mocked fetch covers the exchange. They establish
neither Firebase registration nor delivery through Expo or HyperOS.
