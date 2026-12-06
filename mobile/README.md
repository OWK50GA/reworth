# Reworth mobile

Expo SDK 58 / React Native 0.88, Android-first. See the [project README](../README.md) for full setup, device instructions and product scope.

## Run

```sh
npm ci
npm start
npm run android
npm run web
```

Use Node 22.23+ and an SDK-compatible Expo Go installation. No API keys or backend service are needed.

## Core journey

Complete onboarding, discover an offer, review a quantity and confirm a simulated purchase. Open the new pass in My Assets to redeem or list remaining value. Listings reserve units; cancelling or expiry releases them. Time-based pass presentation leaves expiry unchanged. Activity records show the result of each exchange.

Explore keeps filters and sorting behind the sliders button beside search. Changes apply immediately and stay active when the panel closes. Reset filters preserves the query and category.

Profile includes a local display name and optional email, appearance, merchant follows, inbox preferences, currency and help. The inbox links to activity and owned passes expiring within 48 hours. Passes, listings, reservations, transaction history and settings survive restarts. Development builds include checkout outcome controls and a confirmed marketplace reset under Profile → About Reworth → Developer tools.

QR generation, authentication, transfers, interests, balances, push notifications, real payments and backend integration are deferred. Checkout and redemption record actions on the device. No money moves and pass references do not grant merchant entry.

## Architecture

- `src/theme.tsx`: semantic palettes, typography and persisted appearance/onboarding settings.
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
