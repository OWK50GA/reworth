# Reworth mobile

React Native + Expo + TypeScript + Expo Router. Warm white, deep teal and photo-led discovery, with Nigerian sample merchants and NGN prices.

## Run

Use Node 22.23+ and npm. From this directory:

```sh
npm ci
npm run android
# Or scan the QR from npm start using an Expo Go version compatible with SDK 58.
npm run web
```

Android emulator requires the Android SDK and an available virtual device. iOS builds require macOS or EAS. The app does not request location or payment permissions.

## Included

- Home and Explore with merchant/product search and category filtering.
- Listing details for single-use tickets, unit packages and remaining subscriptions; local WAT dates, NGN prices, savings and expiry status.
- Five-tab navigation, notification preview and explicit checkout preview. No payment is taken.
- Bundled photos, shared UI tokens, loading skeletons, retry and empty states.

The other tabs are labelled previews. Authentication, asset management, purchases, push notifications and live backend updates are not implemented.

## Data and design

`src/data/marketplace.ts` owns the small frontend model and mock service. Replace its service methods when API contracts arrive; components do not access fixture arrays. Money is integer kobo, dates are epoch milliseconds. Mock validity starts at app session startup, and in-app clocks update every second. No mock funds or purchases persist.

Shared tokens live in `src/theme.ts`; common controls and cards are in `src/components/ui.tsx`. System fonts follow device scaling. Search is local; location is a fixed Lagos demo label. Verification badges explicitly represent sample status.

Inspiration: [Too Good To Go](https://www.toogoodtogo.com/en-us/how-does-the-app-work) for discovery, [TicketSwap](https://www.ticketswap.com/how-does-it-work) for resale clarity, and [ClassPass](https://classpass.com/try) for service quantities. Bundled illustrative photography: [gym](https://unsplash.com/photos/1534438327276-14e5300c3a48), [workspace](https://unsplash.com/photos/1497366754035-f200968a6e72), [event](https://unsplash.com/photos/1470229722913-7c0e2dbbafd3) via Unsplash image CDN. These images do not depict the fictional merchants.

## Checks and demo states

```sh
npm run typecheck
npm run lint
npm test
npx expo install --check
npx expo-doctor
npx expo export --platform android
```

Open `/?demo=empty` or `/?demo=error` for repeatable Home states. Use `/listing/not-real` for a missing offer. Search for `Form`, select Events, and clear the filters to check search states. Each listing can be opened directly by ID. Verify Android back, all tabs, purchase preview and notification dismissal. Check 320px width and enlarged system fonts. Purchase eligibility boundary and sold-state behavior are covered in unit checks.

## Android APK

The `preview` EAS profile produces an installable APK:

```sh
npx eas-cli login
npx eas-cli build --platform android --profile preview
```

This requires your Expo account and an EAS project association. No project/account IDs or signing credentials are committed. A native bundle export verifies packaging but is not an APK.
