# Reworth

**Give unused value a second life.**

Reworth is a mobile marketplace for discovering, buying and passing on unused prepaid services: gym sessions, coworking credits, event tickets, memberships and subscriptions. A person with seven unused sessions from a ten-session package should be able to recover some value, while someone else gets a useful service for less.

The product is built around a simple journey:

**Discover → Purchase → Own → Resell or redeem**

This repository contains the mobile frontend and a Rust/Axum backend foundation,
using fictional Nigerian merchants and sample prices in naira. The mobile demo
still uses local simulated purchases; the backend now has authenticated
listing, checkout, cancellation and owner-controlled redemption routes. Live
Fiber settlement and mobile-to-backend connection remain separate validation
work.

## Contents

- [Current features](#current-features)
- [Technology](#technology)
- [Getting started](#getting-started)
- [Viewing the app on your phone](#viewing-the-app-on-your-phone)
- [Other preview options](#other-preview-options)
- [Project structure](#project-structure)
- [Architecture](#architecture)
- [Mock data and demo scenarios](#mock-data-and-demo-scenarios)
- [Development commands](#development-commands)
- [Building an Android APK](#building-an-android-apk)
- [Troubleshooting](#troubleshooting)
- [Next milestones](#next-milestones)
- [Further reading](#further-reading)

## Current features

The Android-first app saves passes, listings, exchanges and preferences on the device.

- System, Light and Dark appearance preferences; bundled Crimson Pro, Commissioner and Source Code Pro fonts; the supplied interlocking Reworth logo.
- Animated launch and three-step onboarding. Theme and onboarding completion persist locally.
- Home and Explore support product and merchant search. The sliders button beside Explore search opens price, discount, location, validity and sorting. Closing the panel keeps the filters active. Reset filters preserves the search and category.
- Purchase review, divisible unit quantities and deterministic success/failure/expired settlement simulations. Successful purchases add owned assets exactly once.
- My Assets, owned pass details, resale publishing, price updates and cancellation. Listed units are reserved against redemption and released on cancellation or expiry.
- Quantity-based redemption, single-use ticket confirmation and membership presentation without reducing time validity.
- Activity history and details, editable profile, appearance, merchant follows, and an in-app inbox for account activity and passes expiring within 48 hours.

The mobile demo does not move money or issue merchant-valid redemption codes.
The backend has accounts, transfers, recovery, and owner-controlled redemption,
but merchant integrations, fiat funding, seller payouts, and live Fiber payment
validation remain outstanding. The full scope is in [docs/REWORTH.md](docs/REWORTH.md).

## Technology

Versions below describe the current dependency declarations in [mobile/package.json](mobile/package.json). The lockfile records the resolved installation.

| Technology              | Current version      | Purpose                                             |
| ----------------------- | -------------------- | --------------------------------------------------- |
| Expo                    | `~58.1.1`            | App tooling, configuration and platform integration |
| React Native            | `0.88.1`             | Native mobile interface                             |
| React                   | `19.3.0`             | Components and state                                |
| Expo Router             | `~58.0.34`           | File-based routing, tabs and screen navigation      |
| TypeScript              | `~6.0.3`             | Static types                                        |
| React Native Web        | `~0.21.4`            | Browser preview                                     |
| ESLint with Expo config | See package manifest | Code checks                                         |
| Node test runner        | Included with Node   | Marketplace logic checks                            |
| Rust                    | Edition 2024         | Axum/PostgreSQL/Fiber backend                       |

The frontend uses React hooks and React Native styling. There is no global state library, database, API client or authentication provider configured.

## Getting started

### Prerequisites

- Node.js **22.23 or newer** and npm, matching the documented development baseline.
- An Expo Go installation compatible with this project's SDK for a physical-device preview.
- Internet access for the initial dependency installation.
- For an Android emulator: Android Studio, the Android SDK and an available virtual device.

Rust is not required to run the mobile app. There is no backend service to start for this milestone.

### Install and start

From the repository root:

```sh
cd mobile
npm ci
npm start
```

Keep this terminal running while previewing the app. `npm ci` installs the dependency versions recorded in `package-lock.json`.

**No environment variables, API keys or database setup are required for the current mock frontend.** Run mobile commands inside `mobile/`; the repository root does not have an npm package or workspace configuration.

## Viewing the app on your phone

### Android

1. Install Expo Go. Its supported SDK must match the project; use [Expo Go downloads](https://expo.dev/go) if you need a compatible Android version.
2. Connect your phone and computer to the same Wi-Fi network.
3. Run `npm start` inside `mobile/`.
4. Open Expo Go and scan the QR code displayed in the terminal.
5. Leave the development server running. Saved source changes should appear through Fast Refresh.

### iPhone

Use a compatible Expo Go installation and scan the development QR code with the Camera app. Current [Expo guidance](https://docs.expo.dev/get-started/start-developing/) requires Expo CLI and Expo Go to be signed in to the same Expo account for physical iOS devices:

```sh
npx expo login
npm start
```

Sign in with that same account inside Expo Go. The frontend is Android-first; iOS device behavior still needs validation.

### When Wi-Fi discovery fails

Stop the existing server and start a tunnel:

```sh
npx expo start --tunnel
```

Scan the new QR code. Expo may prompt to install tunnel support. Tunneling requires internet access and can be slower than a local connection. See [Expo's development guide](https://docs.expo.dev/get-started/start-developing/) for connection troubleshooting.

## Other preview options

Run these commands inside `mobile/`:

```sh
# Open on an available Android emulator or connected Android device.
npm run android

# Open in an iOS Simulator; requires macOS and Xcode.
npm run ios

# Open a browser preview.
npm run web
```

`npm run android` launches the Expo development server and opens the app through the available Android runtime. It does not create a standalone APK. The browser preview is useful for layout checks; touch behavior, safe areas and native back navigation should also be checked on a device.

## Project structure

```text
reworth/
├── README.md                       # Project overview and onboarding
├── docs/
│   └── REWORTH.md                  # Full product scope and priorities
├── mobile/
│   ├── src/
│   │   ├── app/
│   │   │   ├── _layout.tsx         # Root stack and status bar
│   │   │   ├── (tabs)/             # Home, Explore, Assets, Activity, Profile
│   │   │   ├── listing/[id].tsx    # Individual offer details
│   │   │   └── notifications.tsx   # In-app notification inbox
│   │   ├── components/             # Marketplace screen and shared controls
│   │   ├── data/marketplace.ts     # Models, mock service and domain helpers
│   │   ├── hooks/                  # Data loading and expiry clock
│   │   └── theme.tsx               # Theme provider and typography
│   ├── assets/                     # App artwork and bundled photos
│   ├── tests/                      # Marketplace logic checks
│   ├── app.json                    # Expo and native app configuration
│   ├── eas.json                    # Cloud build profiles
│   ├── package.json                # Dependencies and development commands
│   └── README.md                   # Mobile-specific reference
└── server/
    ├── Cargo.toml                  # Rust package definition
    └── src/main.rs                 # Placeholder entrypoint
```

## Architecture

### Navigation and screens

Expo Router maps files in `mobile/src/app/` to screens. The root stack contains the tabs, listing details and notification inbox. The `(tabs)` directory groups the tab screens without adding a segment to their URLs.

Home and Explore reuse the same `Marketplace` component with a different presentation mode. Opening a listing passes its ID to `/listing/[id]`. The detail screen loads that offer and shows a fixed purchase action leading into quantity review and simulated settlement.

### Data flow

```text
Screen action → queued command → validated state transition
                               → AsyncStorage write → updated screens
```

`src/state.tsx` connects screens to the versioned device snapshot in `src/data/storage.ts`. `src/data/demo.ts` validates purchases, quantities, reservations, expiry, listing edits and redemptions. Each queued command runs against the last saved state. Request IDs prevent duplicate settlements. Reopening the app releases expired resale reservations. A timer also releases them while the app is running.

`src/theme.tsx` resolves System/Light/Dark appearance and saves only appearance and onboarding completion using AsyncStorage. The account snapshot stores transactions, request IDs, profile fields, merchant follows and inbox preferences. A failed read offers a retry and preserves the stored data. `src/data/marketplace.ts` retains the listing model and seeded Nigerian offers.

### Domain models and display rules

- **Merchant:** ID, name, location and a sample verification flag.
- **Listing:** Merchant, category, photo reference, description, prices, timestamps, availability and usage restrictions.
- **Entitlement:** A discriminated union representing a single-use event ticket, a remaining quantity of units, or time-based access.
- **Money:** Integer kobo internally; `2,100,000` kobo displays as `₦21,000`. The current display rounds to whole naira.
- **Time:** Epoch milliseconds internally; detail dates display in `Africa/Lagos` time, labelled WAT.
- **Savings:** Calculated against the original value of the remaining entitlement, rather than the original full package.
- **Availability:** The purchase action is enabled only while the listing is available and has not expired. These frontend checks will need server enforcement when transactions are implemented.

The mock layer can be replaced when backend contracts arrive. Future integration should map API responses into the frontend model, supply authoritative availability and prices, and preserve the existing loading, error and empty states. No backend API endpoints or wire contracts are defined yet.

### Visual system

The Stitch HTML exports in `mobile/assets/design/` are read-only visual references. The explicit token table defines ivory and layered forest surfaces with citron accents. Native shared controls use the theme provider; typography and photography are bundled. `src/components/logo.tsx` renders the extracted SVG mark. The native launch screen follows system appearance, then in-app preferences are restored before content is shown.

Onboarding completion and theme settings persist; in-app launch animation does not replay on warm resume. The splash stays visible for three seconds after the native handoff. Reduced-motion users see the completed logo for the same duration. Release-build splash behavior must be verified on Android; Expo Go cannot fully reproduce native launch behavior.

## Mock data and demo scenarios

All merchants, offers and verification statuses are fictional. Offer validity starts on the first installation and survives reloads. Development builds expose checkout outcome controls and a confirmed marketplace reset in Profile → About Reworth → Developer tools.

| Listing ID       | Example                                | Entitlement                          |
| ---------------- | -------------------------------------- | ------------------------------------ |
| `studio-seven`   | Form Studio, Lekki                     | 7 gym sessions                       |
| `desk-days`      | Nook House, Yaba                       | 3 coworking day passes               |
| `rooftop-sounds` | Afterhours Collective, Victoria Island | 1 event admission                    |
| `focus-month`    | Quiet Club, Ikeja                      | Remaining lounge membership duration |

For a browser preview, append these paths to the URL printed by Expo:

| Path                      | Scenario                                      |
| ------------------------- | --------------------------------------------- |
| `/`                       | Normal Home feed                              |
| `/?demo=empty`            | Empty marketplace                             |
| `/?demo=error`            | Simulated loading failure with a retry action |
| `/listing/studio-seven`   | Unit-based offer details                      |
| `/listing/rooftop-sounds` | Single-use offer details                      |
| `/listing/focus-month`    | Time-based offer details                      |
| `/listing/not-real`       | Missing listing                               |

The simulated error remains active when retried; remove `?demo=error` to return to normal loading. To check empty search results, search for an unmatched term. To check combined filters, search for `Form` and select `Events`.

## Development commands

Run these inside `mobile/`:

| Command                              | Purpose                                                            |
| ------------------------------------ | ------------------------------------------------------------------ |
| `npm start`                          | Start the Expo development server                                  |
| `npm run android`                    | Open the Android preview                                           |
| `npm run ios`                        | Open the iOS Simulator preview                                     |
| `npm run web`                        | Open the browser preview                                           |
| `npm run typecheck`                  | Run TypeScript without emitting files                              |
| `npm run lint`                       | Run ESLint using the Expo configuration                            |
| `npm test`                           | Run marketplace logic checks using Node's test runner              |
| `npx expo install --check`           | Check Expo package compatibility                                   |
| `npx expo-doctor`                    | Diagnose project configuration and dependencies                    |
| `npx expo export --platform android` | Export an Android JavaScript bundle and assets; this is not an APK |

Install future Expo and React Native packages with `npx expo install <package>` so versions match the SDK. Keep non-screen components and utilities outside the route directory. Native directories are generated from Expo configuration and are not committed.

The test source covers savings, money formatting, purchase eligibility at expiry, sold listings, search/category filtering, the three entitlement models and mock service states. Check output from every command; a test runner invocation alone does not prove that typecheck, lint or device validation passed.

## Building an Android APK

The `preview` profile in [mobile/eas.json](mobile/eas.json) is configured for internal distribution as an APK. To create one, you need an Expo account, an associated EAS project and Android signing credentials. Project association and signing are configured interactively; none are committed here.

From `mobile/`:

```sh
npx eas-cli@latest login
npx eas-cli@latest build:configure --platform android
npx eas-cli@latest build --platform android --profile preview
```

Preserve the existing `preview` APK settings if the configuration command updates the build profiles. After the build succeeds, open its download link on your Android device and install the APK. A standalone preview build does not need the development server running.

An APK has not been validated as part of the current foundation. See Expo's [first-build guide](https://docs.expo.dev/build/setup/) and [APK guide](https://docs.expo.dev/build-reference/apk/) for account setup, signing and installation details.

## Troubleshooting

| Problem                              | What to check                                                                                                                                                 |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| npm reports a missing `package.json` | Change into `mobile/` before running npm commands.                                                                                                            |
| Expo Go reports an incompatible SDK  | Use an SDK-compatible client or create a native build. Avoid changing dependency versions just to silence the message.                                        |
| Phone cannot connect                 | Confirm both devices share a Wi-Fi network, the server is still running, and the network permits device-to-device connections. Try `npx expo start --tunnel`. |
| Changes do not appear                | Restart with `npx expo start --clear` and reopen the app.                                                                                                     |
| Android preview cannot find a device | Start an Android virtual device, or connect a phone with USB debugging enabled.                                                                               |
| Purchase uses a simulated outcome    | Expected: checkout saves the pass on this device and does not charge money.                                                                                   |
| An offer cannot be purchased         | Sold or expired listings disable the action.                                                                                                                  |
| An error persists after retry        | If using `?demo=error`, remove the parameter to leave the simulated failure state.                                                                            |

Run the development checks after changes. Native phone behavior and an installable APK still require verification. The current automated coverage includes expiry boundaries, failed settlements, duplicate purchase prevention, partial quantities, listing reservation/release, price edits and redemption eligibility.

## Next milestones

1. Validate Android device behavior, launch handoff and an installable APK.
2. Connect backend authentication, availability and transaction contracts.
3. Add balances, funding/withdrawals, watchlists and buy interests.
4. Connect notification delivery and real-time updates.
5. Extend merchant profiles, transfers and secondary settings.

The demo fee is explicitly zero until backend fee policy is supplied. Demo unit packages are divisible; real transfer restrictions must come from the backend. Auctions, negotiation and automatic purchasing remain outside this milestone.

## Further reading

- [Full product scope](docs/REWORTH.md): screens, priorities and expected deliverables.
- [Mobile reference](mobile/README.md): concise frontend commands and asset references.
- [Expo SDK 58 documentation](https://docs.expo.dev/versions/v58.0.0/): matching platform APIs.
- [Expo development guide](https://docs.expo.dev/get-started/start-developing/): device previews and connections.

The design draws on discovery patterns from Too Good To Go, resale clarity from TicketSwap and service quantities from ClassPass. Asset references are recorded in the mobile README. Illustrative photos do not depict the fictional demo merchants.
