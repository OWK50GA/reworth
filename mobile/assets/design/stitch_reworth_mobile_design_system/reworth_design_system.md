---
name: "Reworth — Editorial Lifestyle Marketplace"
description: "A refined, trustworthy mobile design system pairing warm ivory surfaces, deep forest ink, and a restrained citron accent with editorial serif headlines and crisp humanist interface typography."
---

## Overview

Reworth is a mobile marketplace for unused prepaid services in Nigeria, designed with the tactile refinement of an editorial lifestyle membership club and the clarity of a modern financial product. The visual language balances warmth and authority: warm ivory grounds in light mode, rich layered forest-charcoal surfaces in dark mode, deep forest ink for primary actions, and a restrained citron accent reserved strictly for active savings, verified status highlights, and key moments of value transfer.

- **Brand Personality:** Trustworthy, understated, desirable, effortless.
- **Target Audience:** Everyday consumers in Lagos and across Nigeria buying or reselling unused gym sessions, coworking passes, event tickets, and memberships.
- **Design Style:** Editorial Minimalism with tactile tonal layering, crisp hairline borders, generous breathing room, and zero decorative clutter or crypto-wallet tropes.

## Colors

The palette anchors on **Warm Ivory** (`#F7F3E9`) in light mode and **Deep Forest Noir** (`#0B130F`) in dark mode, paired with **Deep Forest Ink** (`#14281D`) and a **Restrained Citron** (`#C5D438`) accent. Light mode layers tactile `#FFFDF9` card surfaces over warm parchment ivory with warm linen borders (`#D8D1C1`), while dark mode uses stepped forest-slate tonal surfaces (`#0B130F` → `#121E18` → `#182820` → `#20342A`), warm ivory typography (`#F4F0E6`), and warm ivory primary actions. Status colours are always paired with an icon and text label—never colour alone.

```yaml
colors:
  citron: "#C5D438"
  on-citron: "#1A1D00"
  citron-soft: "#EBFB5C"
  on-citron-soft: "#1A1D00"
  success: "#1F6E43"
  on-success: "#FFFFFF"
  success-container: "#DFF7E5"
  on-success-container: "#0B1F15"
  warning: "#9A5B00"
  on-warning: "#FFFFFF"
  warning-container: "#FFF0D6"
  on-warning-container: "#3B2000"
  disabled: "#E5E2DB"
  on-disabled: "#5F5E59"
  light:
    primary: "#14281D"
    on-primary: "#FCF9F2"
    primary-container: "#D0E8D7"
    on-primary-container: "#0B1F15"
    secondary: "#596156"
    on-secondary: "#FFFFFF"
    secondary-container: "#E3E8DC"
    on-secondary-container: "#161D15"
    tertiary: "#444B00"
    on-tertiary: "#FFFFFF"
    tertiary-container: "#DDED4F"
    on-tertiary-container: "#1A1D00"
    error: "#BA1A1A"
    on-error: "#FFFFFF"
    error-container: "#FFDAD6"
    on-error-container: "#410002"
    background: "#F7F3E9"
    on-background: "#161B17"
    surface: "#F7F3E9"
    surface-container-lowest: "#FFFDF9"
    surface-container-low: "#F1ECE0"
    surface-container: "#EAE4D5"
    surface-container-high: "#E2DBC9"
    surface-container-highest: "#DAD2BE"
    on-surface: "#161B17"
    on-surface-variant: "#464D47"
    outline: "#73756C"
    outline-variant: "#D8D1C1"
    inverse-surface: "#232B25"
    inverse-on-surface: "#F7F3E9"
  dark:
    primary: "#F4F0E6"
    on-primary: "#0B130F"
    primary-container: "#1D3528"
    on-primary-container: "#D8E8DD"
    secondary: "#B3C0B6"
    on-secondary: "#0B130F"
    secondary-container: "#1E3026"
    on-secondary-container: "#DCE6DF"
    tertiary: "#D2E04A"
    on-tertiary: "#1A1D00"
    tertiary-container: "#2A3106"
    on-tertiary-container: "#E8F56B"
    error: "#FFB4AB"
    on-error: "#690005"
    error-container: "#5C1414"
    on-error-container: "#FFDAD6"
    background: "#0B130F"
    on-background: "#F4F0E6"
    surface: "#0B130F"
    surface-container-lowest: "#070D0A"
    surface-container-low: "#121E18"
    surface-container: "#182820"
    surface-container-high: "#20342A"
    surface-container-highest: "#2A4236"
    on-surface: "#F4F0E6"
    on-surface-variant: "#B3C0B6"
    outline: "#7E9084"
    outline-variant: "#293D32"
    inverse-surface: "#F4F0E6"
    inverse-on-surface: "#14281D"
```

## Typography

Reworth pairs **Crimson Pro** (an expressive, editorial old-style serif) for screen titles, hero statements, and curated section headers with **Commissioner** (a highly legible humanist sans-serif) for prices, metadata, actions, and body copy. **Source Code Pro** is reserved for pass codes, reference IDs, and verification tokens. All prices, savings percentages, and counts use `tabular-nums`. Icons use **Material Symbols Outlined** (`24px` standard, `20px` compact, `16px` inline status) with uniform stroke weight.

```yaml
typography:
  display-lg:
    fontFamily: "Crimson Pro"
    fontSize: 40px
    fontWeight: 600
    lineHeight: 44px
    letterSpacing: -0.5px
  display-lg-mobile:
    fontFamily: "Crimson Pro"
    fontSize: 32px
    fontWeight: 600
    lineHeight: 36px
    letterSpacing: -0.25px
  headline-lg:
    fontFamily: "Crimson Pro"
    fontSize: 34px
    fontWeight: 600
    lineHeight: 40px
    letterSpacing: -0.25px
  headline-lg-mobile:
    fontFamily: "Crimson Pro"
    fontSize: 26px
    fontWeight: 600
    lineHeight: 32px
    letterSpacing: -0.25px
  headline-md:
    fontFamily: "Crimson Pro"
    fontSize: 22px
    fontWeight: 600
    lineHeight: 28px
    letterSpacing: 0px
  title-lg:
    fontFamily: "Commissioner"
    fontSize: 18px
    fontWeight: 600
    lineHeight: 24px
    letterSpacing: -0.1px
  title-md:
    fontFamily: "Commissioner"
    fontSize: 16px
    fontWeight: 600
    lineHeight: 22px
    letterSpacing: 0px
  body-lg:
    fontFamily: "Commissioner"
    fontSize: 16px
    fontWeight: 400
    lineHeight: 24px
    letterSpacing: 0px
  body-md:
    fontFamily: "Commissioner"
    fontSize: 14px
    fontWeight: 400
    lineHeight: 20px
    letterSpacing: 0px
  body-sm:
    fontFamily: "Commissioner"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 16px
    letterSpacing: 0.1px
  label-lg:
    fontFamily: "Commissioner"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 20px
    letterSpacing: 0.1px
  label-md:
    fontFamily: "Commissioner"
    fontSize: 12px
    fontWeight: 600
    lineHeight: 16px
    letterSpacing: 0.25px
  label-sm:
    fontFamily: "Commissioner"
    fontSize: 11px
    fontWeight: 500
    lineHeight: 14px
    letterSpacing: 0.25px
  mono-md:
    fontFamily: "Source Code Pro"
    fontSize: 13px
    fontWeight: 500
    lineHeight: 18px
    letterSpacing: 0.5px
```

## Layout & Spacing

Designed Android-first for a `390px` mobile viewport with `16px`–`20px` horizontal page gutters, respecting top status-bar safe areas (`24px`–`44px`), comfortable thumb-reach bottom navigation (`64px`–`72px` + bottom safe area), and persistent sticky purchase/action docks (`48dp` minimum touch targets). Spacing follows a strict `4px` / `8px` grid.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 12px
  gutter-lg: 16px
  gutter-xl: 20px
  section: 28px
  page-margin: 20px
```

## Elevation & Depth

Reworth uses **Tonal Layering + Subtle Hairline Borders** rather than heavy drop shadows or frosted glass. In light mode, cards sit on `surface-container-lowest` (`#FFFFFF`) against `surface` (`#FCF9F2`) with a `1px` `outline-variant` border at low opacity. In dark mode, elevation steps outward through tonal surface tiers (`surface` `#131410` → `surface-container-low` `#1C1C18` → `surface-container` `#20201C` → `surface-container-high` `#2A2A26`) with crisp `1px` `outline-variant` (`#424844`) borders.

## Shapes

Cards and pass containers use generous, composed corner radii (`16px` for listing cards and pass tickets, `12px` for inputs and compact rows, `9999px` only for primary CTA buttons and active filter chips—never wrapping every element in pills). Nested inner media uses `12px` inside `16px` padded cards.

```yaml
rounded:
  sm: 6px
  DEFAULT: 10px
  md: 12px
  lg: 16px
  xl: 24px
  full: 9999px
```

## Motion & Micro-interaction

Motion is purposeful, restrained, and tactile—never decorative or bouncy. Only `transform`, `opacity`, and `color` animate. Interactive presses settle in `120ms` (`scale(0.98)`), tab and sheet transitions decelerate smoothly over `240ms`, and the Reworth launch mark resolves in `1.25s` before handing off cleanly without forced delay. All motion honours `prefers-reduced-motion: reduce` by replacing spatial travel with instant or `150ms` opacity crossfades.

```yaml
motion:
  press-feedback:
    duration: 120ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  tab-switch:
    duration: 200ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  sheet-enter:
    duration: 280ms
    delay: 0ms
    timingFunction: cubic-bezier(0.16, 1, 0.3, 1)
  sheet-exit:
    duration: 180ms
    delay: 0ms
    timingFunction: cubic-bezier(0.3, 0, 1, 1)
  splash-resolve:
    duration: 1250ms
    delay: 0ms
    timingFunction: cubic-bezier(0.22, 1, 0.36, 1)
```

## Voice & Content Strategy

- **Tone of Voice:** Clear, grounded, respectful of the user's money and time. No hype, no artificial urgency ("Hurry! 2 left!"), no crypto/blockchain jargon.
- **Capitalisation:** Sentence case for headings, buttons, and labels.
- **Terminology:** "Pass" or "Asset" for owned entitlements; "Remaining" for unused units or days; "Asking price" vs "Original value" for transparent pricing; "Demo balance" clearly labelled in Profile.
- **Button Labels:** Specific verb + outcome (`Buy pass · ₦21,000`, `Redeem session`, `List remaining sessions`).
- **Numbers & Currency:** Nigerian Naira formatted with `₦` and comma separators (`₦21,000`), tabular numerals (`tabular-nums`), and Lagos neighbourhood tags (`Lekki Phase 1`, `Victoria Island`, `Yaba`, `Ikoyi`, `Ikeja GRA`).

## Components

Component implementations live as individual HTML sticker sheet files in
`components/`. Each file contains the canonical, styled HTML components with
`<!-- COMPONENT: name -->` comment markers. Read each file before use.

- **Badge** → `@components/badge.html` — `badge-numeric`, `badge-dot`
- **Button** → `@components/button.html` — `button-primary`, `button-icon`, `button-with-icon`
- **Card** → `@components/card.html` — `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2`
- **Tabs** → `@components/tabs.html` — `tabs-horizontal`, `tabs-with-icon`
- **Typography** → `@components/typography.html` — `typography-display`, `typography-body`, `typography-label`
