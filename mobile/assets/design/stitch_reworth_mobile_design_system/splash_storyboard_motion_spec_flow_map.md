# Reworth — Splash Storyboard, Motion Specification & Flow Map

## 1. Visual Direction Summary

Reworth pairs **Warm Ivory** (`#FCF9F2`) and **Deep Forest Charcoal** (`#131410`) grounds with **Deep Forest Ink** (`#14281D` / `#B5CCBC`) and a restrained **Citron** (`#C5D438`) accent reserved for active savings and value-transfer moments. Editorial **Crimson Pro** headlines establish warmth and authority, while **Commissioner** and **Source Code Pro** (`tabular-nums`) keep prices, pass codes, and terms crisp.

---

## 2. Animated Splash Storyboard (1.25s Total)

### Concept
Two interlocking geometric forms—representing an unused prepaid pass moving from one person to another—converge into the unified Reworth mark around a central citron nexus, followed by the **Reworth** wordmark and tagline.

### Keyframe Timeline (`1250ms` total)

| Time (ms) | Element | Transform & Opacity | Easing |
| :--- | :--- | :--- | :--- |
| `0ms` | **Static Native Launch Frame** | Left form at `translate(-22px, -10px) scale(0.92)`, `opacity: 0.7`; Right form at `translate(22px, 10px) scale(0.92)`, `opacity: 0.7`; Nexus & Wordmark hidden | — |
| `0ms – 820ms` | **Left & Right Mark Forms** | Converge to `translate(0, 0) scale(1)`, `opacity: 1` | `cubic-bezier(0.22, 1, 0.36, 1)` |
| `450ms – 950ms` | **Citron Nexus** | `scale(0) → scale(1.15) → scale(1)`, `opacity: 0 → 1` | `cubic-bezier(0.22, 1, 0.36, 1)` |
| `520ms – 1150ms` | **Reworth Wordmark** | `translateY(8px) → translateY(0)`, `opacity: 0 → 1` | `cubic-bezier(0.22, 1, 0.36, 1)` |
| `660ms – 1250ms` | **Tagline** | `translateY(6px) → translateY(0)`, `opacity: 0 → 1` | `cubic-bezier(0.22, 1, 0.36, 1)` |

### Native Launch & Handoff Rules
- **Static Native Launch Image:** Android SplashScreen API (`windowSplashScreenAnimatedIcon`) renders the exact `0ms` frame on `#FCF9F2` (Light) or `#131410` (Dark) so there is zero white/black flash.
- **No Forced Delay:** If the app bundle and session state are ready before `1250ms`, the animation completes its current settle or crossfades (`180ms` opacity) directly into **Home** (returning users) or **Onboarding** (first-time users), never replaying on warm resume.
- **Reduced Motion (`prefers-reduced-motion: reduce`):** Disables spatial translation and scale; renders the resolved mark immediately and uses a `150ms` opacity crossfade into the app.

---

## 3. Product Motion Language (React Native Reanimated)

- **Card & Button Press (`120ms`, `cubic-bezier(0.2, 0, 0, 1)`):** `scale(1) → scale(0.98)` on press-in, settling cleanly on release.
- **Tab Switch (`200ms`, `cubic-bezier(0.2, 0, 0, 1)`):** Active indicator slides via `translateX`; panel content crossfades (`opacity: 0 → 1`).
- **Bottom Sheets & Modals (`280ms` enter / `180ms` exit):** Enter decelerates (`cubic-bezier(0.16, 1, 0.3, 1)`), exit accelerates (`cubic-bezier(0.3, 0, 1, 1)`).
- **Confirmation States:** Single crisp checkmark path draw (`320ms`) paired with subtle haptic feedback (`ImpactFeedbackStyle.Medium`).

---

## 4. Navigation & Core Flow Connections

### 5-Tab Primary Shell
1. **Home** → Curated Lagos offers, search, categories, recently listed, expiring offers.
2. **Explore** → Search results, category chips, price/location/expiry filters, sorting.
3. **My Assets** → Active passes, Listed, Redeemed, Expired states.
4. **Activity** → Purchases, sales, redemptions, and transaction receipts.
5. **Profile** → Appearance (System / Light / Dark), Saved Interests, Demo Balance.

### Core User Journeys
- **Discover → Buy:** `Home / Explore` → `Listing Details` (sticky `Buy pass` dock) → `Purchase Review` → `Processing` → `Success / Retryable Error`.
- **Own → Redeem:** `My Assets (Active)` → `Owned Asset Details` → `Redemption QR & Instructions` → `Confirmation`.
- **Own → Resell:** `My Assets (Active)` → `Create Listing` (quantity, asking price, 5% fee, seller proceeds, review) → `My Assets (Listed)`.
