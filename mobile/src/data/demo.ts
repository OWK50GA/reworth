import {
  createDemoListings,
  canPurchase,
  type Listing,
} from "./marketplace.ts";
export type Asset = {
  id: string;
  listing: Listing;
  quantity: number;
  reserved: number;
  redeemed: number;
};
export type Sale = {
  id: string;
  assetId: string;
  quantity: number;
  priceKobo: number;
  expiresAt: number;
  status: "active" | "cancelled" | "completed";
};
export type Activity = {
  id: string;
  title: string;
  assetId?: string;
  description: string;
  at: number;
  amountKobo: number;
  status: "successful" | "failed" | "expired";
};
export type Demo = {
  listings: Listing[];
  assets: Asset[];
  sales: Sale[];
  activity: Activity[];
  completed: string[];
};
export type Command =
  | {
      type: "purchase";
      listingId: string;
      quantity: number;
      outcome: "success" | "failed" | "expired";
    }
  | { type: "redeem"; assetId: string; quantity: number }
  | {
      type: "list";
      assetId: string;
      quantity: number;
      priceKobo: number;
      expiresAt: number;
    }
  | { type: "cancel"; saleId: string }
  | { type: "price"; saleId: string; priceKobo: number };
export const units = (l: Listing) =>
  l.entitlement.type === "unit-based" ? l.entitlement.remaining : 1;
export const available = (a: Asset) => a.quantity - a.reserved;
export function seedDemo(now = Date.now()): Demo {
  const listings = createDemoListings(now);
  return {
    listings,
    assets: listings.map((l, i) => ({
      id: `seed-${i}`,
      listing: { ...l, id: `owned-${l.id}` },
      quantity: units(l),
      reserved: 0,
      redeemed: 0,
    })),
    sales: [],
    activity: [],
    completed: [],
  };
}
function cloneState(state: Demo): Demo {
  return {
    ...state,
    listings: state.listings.map((l) => ({
      ...l,
      entitlement: { ...l.entitlement },
    })),
    assets: state.assets.map((a) => ({ ...a })),
    sales: state.sales.map((s) => ({ ...s })),
    activity: [...state.activity],
    completed: [...state.completed],
  };
}
function requireValue(ok: boolean, message: string): asserts ok {
  if (!ok) throw new Error(message);
}
export function transact(
  state: Demo,
  command: Command,
  requestId: string,
  now = Date.now(),
): Demo {
  if (state.completed.includes(requestId)) return state;
  const next = cloneState(state);
  let assetId: string | undefined;
  let title = "",
    description = "",
    amountKobo = 0;
  let status: Activity["status"] = "successful";
  const quantity = "quantity" in command ? command.quantity : 1;
  requireValue(
    Number.isSafeInteger(quantity) && quantity > 0,
    "Choose a valid whole quantity.",
  );
  if ("priceKobo" in command)
    requireValue(
      Number.isSafeInteger(command.priceKobo) && command.priceKobo > 0,
      "Enter a positive price with at most two decimal places.",
    );
  if (command.type === "purchase") {
    const l = next.listings.find((l) => l.id === command.listingId);
    requireValue(
      !!l && canPurchase(l, now),
      "This offer is no longer available.",
    );
    requireValue(!l.sellerAssetId, "This is your own resale listing.");
    requireValue(quantity <= units(l), "That quantity is no longer available.");
    // shortcut: demo unit packages are divisible; real eligibility must come from the API contract.
    const total = Math.round((l.priceKobo * quantity) / units(l));
    if (command.outcome !== "success") {
      status = command.outcome;
      title = "Purchase not completed";
      description = l.title;
    } else {
      const count = units(l);
      const bought = {
        ...l,
        entitlement: { ...l.entitlement },
        priceKobo: total,
        originalKobo: Math.round((l.originalKobo * quantity) / count),
      };
      if (bought.entitlement.type === "unit-based")
        bought.entitlement.remaining = quantity;
      next.assets.unshift({
        id: requestId,
        listing: bought,
        quantity,
        reserved: 0,
        redeemed: 0,
      });
      if (quantity === count) l.status = "sold";
      else {
        if (l.entitlement.type === "unit-based")
          l.entitlement.remaining -= quantity;
        l.priceKobo -= total;
        l.originalKobo -= bought.originalKobo;
      }
      assetId = requestId;
      title = "Purchase successful";
      description = `${quantity} × ${l.merchant.name}`;
      amountKobo = total;
    }
  } else if (command.type === "redeem" || command.type === "list") {
    const a = next.assets.find((a) => a.id === command.assetId);
    requireValue(
      !!a && a.listing.expiresAt > now && available(a) >= quantity,
      "This pass is expired, reserved or unavailable.",
    );
    assetId = a.id;
    if (command.type === "redeem") {
      if (a.listing.entitlement.type !== "time-based") {
        a.quantity -= quantity;
        a.redeemed += quantity;
      }
      title =
        a.listing.entitlement.type === "time-based"
          ? "Membership presented"
          : "Redemption confirmed";
      description = a.listing.title;
    } else {
      requireValue(
        command.expiresAt > now && command.expiresAt <= a.listing.expiresAt,
        "Listing expiry must be within the pass validity.",
      );
      a.reserved += quantity;
      next.sales.unshift({
        id: requestId,
        assetId: a.id,
        quantity,
        priceKobo: command.priceKobo,
        expiresAt: command.expiresAt,
        status: "active",
      });
      next.listings.unshift({
        ...a.listing,
        id: requestId,
        sellerAssetId: a.id,
        entitlement:
          a.listing.entitlement.type === "unit-based"
            ? { ...a.listing.entitlement, remaining: quantity }
            : { ...a.listing.entitlement },
        priceKobo: command.priceKobo,
        originalKobo: Math.round(
          (a.listing.originalKobo * quantity) / units(a.listing),
        ),
        expiresAt: command.expiresAt,
        listedAt: now,
        status: "available",
      });
      title = "Listing published";
      description = a.listing.title;
      amountKobo = command.priceKobo;
    }
  } else {
    const sale = next.sales.find((s) => s.id === command.saleId);
    requireValue(
      !!sale && sale.status === "active",
      "This listing is no longer active.",
    );
    if (command.type === "cancel") {
      sale.status = "cancelled";
      const offer = next.listings.find((l) => l.id === sale.id);
      if (offer) offer.status = "sold";
      const asset = next.assets.find((a) => a.id === sale.assetId)!;
      asset.reserved -= sale.quantity;
      title = "Listing cancelled";
    } else {
      requireValue(sale.expiresAt > now, "This listing has expired.");
      sale.priceKobo = command.priceKobo;
      const offer = next.listings.find((l) => l.id === sale.id);
      if (offer) offer.priceKobo = command.priceKobo;
      title = "Asking price updated";
      amountKobo = command.priceKobo;
    }
    assetId = sale.assetId;
    description = next.assets.find((a) => a.id === sale.assetId)!.listing.title;
  }
  next.completed.push(requestId);
  next.activity.unshift({
    id: requestId,
    title,
    assetId,
    description,
    at: now,
    amountKobo,
    status,
  });
  return next;
}
export function releaseExpired(state: Demo, now: number): Demo {
  const expired = state.sales.filter(
    (s) => s.status === "active" && s.expiresAt <= now,
  );
  if (!expired.length) return state;
  const next = cloneState(state);
  for (const s of expired) {
    const sale = next.sales.find((x) => x.id === s.id)!;
    sale.status = "cancelled";
    next.assets.find((a) => a.id === sale.assetId)!.reserved -= sale.quantity;
  }
  return next;
}
