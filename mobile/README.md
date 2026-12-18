# Reworth mobile

Expo SDK 58 / React Native 0.88, Android-first. See the [project README](../README.md) for full setup, device instructions and product scope.

## Run

```sh
npm ci
npm start
npm run android
npm run web
```

## Backend Offer browsing

Live public Offer browsing uses the configured API URL. `.env.local` points to
the hosted API by default. Restart Expo after changing it. You can also use
`http://10.0.2.2:3001/v1/` for an Android emulator, the development machine's
LAN address with `/v1/` for a physical phone, or `http://127.0.0.1:3001/v1/`
for the host browser. Leave `EXPO_PUBLIC_API_URL` unset to use the local demo.

```dotenv
EXPO_PUBLIC_API_URL=https://reworth-73ge.onrender.com/v1/
```

Home and Explore share cached Offer pages, and `/offers/<uuid>` opens a public
Offer. Live mode also supports account sign-in, onboarding, preferences,
saved-search management, owned Passes, and publishing an owned Pass as an Offer.
My Passes also offers **Create Offer** when the account has no Passes. This
creates a unit-based Pass and its first Offer with title, description,
merchant display details, city, categories, CKB price, quantity, Offer expiry,
redemption instructions, restrictions, and optional redemption start/end
timestamps. Enter redemption timestamps in RFC3339 format with a timezone.
Merchant details are unverified, and image upload is not part of this flow.
Uncertain submissions keep their original request ID and payload for retry.
The backend persists alert choices and search definitions; matching and
notification delivery are not active yet. Checkout remains in the demo flow
only when live browsing is disabled.
Web sign-in lasts only until the page reloads. Native builds store the short-lived
access token in SecureStore. The API does not currently issue refresh tokens or
revoke sessions, so an expired token requires signing in again.

Use Node 22.23+ and an SDK-compatible Expo Go installation. The local demo
needs no backend. Live browsing uses the configured API.

## Core journey

Complete onboarding, discover an offer, review a quantity and confirm a simulated purchase. Open the new pass in My Assets to redeem or list remaining value. Listings reserve units; cancelling or expiry releases them. Time-based pass presentation leaves expiry unchanged. Activity records show the result of each exchange.

Explore keeps filters and sorting behind the sliders button beside search. Changes apply immediately and stay active when the panel closes. Reset filters preserves the query and category.

Profile includes a local display name and optional email, appearance, merchant follows, inbox preferences, currency and help. The inbox links to activity and owned passes expiring within 48 hours. Passes, listings, reservations, transaction history and settings survive restarts. Development builds include checkout outcome controls and a confirmed marketplace reset under Profile → About Reworth → Developer tools.

Transfers, interests, balances, push notification delivery and real payments are deferred. Checkout and redemption record actions on the device. No money moves and pass references do not grant merchant entry.

## Architecture

- `src/theme.tsx`: semantic palettes, typography and persisted appearance/onboarding settings.
- `src/query-client.ts` and `src/hooks/use-offers.ts`: shared cached Offer pages and Offer details.
- `src/data/api.ts` and `src/hooks/use-account.ts`: validated API calls, session-scoped private queries and account mutations.
- `src/state/session.ts`: in-memory web sessions and native SecureStore sessions.
- `src/state.tsx`: account context with serialized updates and expiry handling.
- `src/data/storage.ts` validates the versioned snapshot, restores reservations and publishes changes after a successful write.
- `src/data/demo.ts`: pure validated transaction transitions and reservation expiry.
- `src/data/marketplace.ts`: generic listing/entitlement models and seeds.
- `src/components/screens.tsx`: connected purchase, ownership, resale, redemption and activity screens.
- `src/components/marketplace.tsx`: Home and Explore, including the expandable filter panel.
- `src/components/logo.tsx` and `launch.tsx`: extracted reference mark, animation and onboarding.

## Validation

```sh
npm run typecheck
npm run lint
npm test
npx expo install --check
npx expo export --platform web --platform android
```

Use `/?demo=empty`, `/?demo=error` and `/listing/not-real` for marketplace state checks after onboarding. Retry remains in the selected error scenario until the query parameter is removed. Check both themes, 320px layouts, large fonts, Android back navigation and reduced motion on a device.

## APK

```sh
npx eas-cli@latest login
npx eas-cli@latest build:configure --platform android
npx eas-cli@latest build --platform android --profile preview
```

Requires your Expo account, project association and signing setup. The preview profile creates an APK. Bundle export is not an installable build; the host controls the initial Expo Go screen. The animated Reworth logo starts after native splash dismissal. Check a cold launch in a release build for the full handoff.

## Assets

The original Stitch exports are preserved in `assets/design/`. The app bundles Crimson Pro, Commissioner and Source Code Pro from Google Fonts under their accompanying OFL licenses. Original photographs are bundled from Unsplash image IDs `photo-1534438327276-14e5300c3a48`, `photo-1497366754035-f200968a6e72` and `photo-1470229722913-7c0e2dbbafd3`. They do not depict the fictional merchants.
