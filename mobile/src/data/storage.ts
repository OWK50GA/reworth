import { releaseExpired, seedDemo, type Demo } from "./demo.ts";
import { categories } from "./marketplace.ts";

export type Profile = {
  name: string;
  email: string;
  followed: string[];
  activityAlerts: boolean;
  expiryAlerts: boolean;
};
export type Snapshot = { version: 1; state: Demo; profile: Profile };
export const storageKey = "reworth.account.v1";
export function initialSnapshot(): Snapshot {
  return {
    version: 1,
    state: seedDemo(),
    profile: {
      name: "",
      email: "",
      followed: [],
      activityAlerts: true,
      expiryAlerts: true,
    },
  };
}

const record = (v: unknown): v is Record<string, unknown> =>
  !!v && typeof v === "object" && !Array.isArray(v);
const str = (v: unknown): v is string => typeof v === "string";
const count = (v: unknown): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const finite = (v: unknown) => typeof v === "number" && Number.isFinite(v);
const strings = (v: unknown): v is string[] => Array.isArray(v) && v.every(str);
function listing(v: unknown) {
  if (!record(v) || !record(v.merchant) || !record(v.entitlement)) return false;
  const m = v.merchant,
    e = v.entitlement;
  return (
    [
      v.id,
      v.title,
      v.description,
      v.redemption,
      v.restrictions,
      m.id,
      m.name,
      m.location,
    ].every(str) &&
    typeof m.verified === "boolean" &&
    (v.sellerAssetId === undefined || str(v.sellerAssetId)) &&
    categories.slice(1).some((c) => c === v.category) &&
    ["gym", "workspace", "event"].some((p) => p === v.photo) &&
    (v.status === "available" || v.status === "sold") &&
    count(v.priceKobo) &&
    count(v.originalKobo) &&
    finite(v.expiresAt) &&
    finite(v.listedAt) &&
    ((e.type === "unit-based" &&
      count(e.remaining) &&
      e.remaining > 0 &&
      str(e.unit)) ||
      (e.type === "single-use" && finite(e.eventAt)) ||
      (e.type === "time-based" && finite(e.startsAt)))
  );
}
function valid(v: unknown): v is Snapshot {
  if (!record(v) || v.version !== 1 || !record(v.profile) || !record(v.state))
    return false;
  const p = v.profile,
    s = v.state;
  if (
    !str(p.name) ||
    !str(p.email) ||
    !strings(p.followed) ||
    typeof p.activityAlerts !== "boolean" ||
    typeof p.expiryAlerts !== "boolean"
  )
    return false;
  if (
    !Array.isArray(s.listings) ||
    !s.listings.every(listing) ||
    !strings(s.completed)
  )
    return false;
  if (
    !Array.isArray(s.assets) ||
    !s.assets.every(
      (a) =>
        record(a) &&
        str(a.id) &&
        listing(a.listing) &&
        count(a.quantity) &&
        count(a.redeemed) &&
        count(a.reserved) &&
        a.reserved <= a.quantity,
    )
  )
    return false;
  const ids = new Set(s.assets.map((a) => a.id));
  return (
    Array.isArray(s.sales) &&
    s.sales.every(
      (x) =>
        record(x) &&
        str(x.id) &&
        ids.has(x.assetId) &&
        count(x.quantity) &&
        x.quantity > 0 &&
        count(x.priceKobo) &&
        finite(x.expiresAt) &&
        ["active", "cancelled", "completed"].some((t) => t === x.status),
    ) &&
    Array.isArray(s.activity) &&
    s.activity.every(
      (x) =>
        record(x) &&
        str(x.id) &&
        str(x.title) &&
        str(x.description) &&
        (x.assetId === undefined || ids.has(x.assetId)) &&
        count(x.amountKobo) &&
        finite(x.at) &&
        ["successful", "failed", "expired"].some((t) => t === x.status),
    )
  );
}
type Disk = {
  getItem(key: string): Promise<string | null>;
  setItem(key: string, value: string): Promise<void>;
};
export function accountStore(disk: Disk, publish: (s: Snapshot) => void) {
  let current: Snapshot | undefined;
  let pending = Promise.resolve();
  function enqueue(work: () => Promise<void>) {
    const result = pending.then(work);
    pending = result.catch(() => {});
    return result;
  }
  async function commit(next: Snapshot, write: boolean) {
    if (write) await disk.setItem(storageKey, JSON.stringify(next));
    current = next;
    publish(next);
  }
  return {
    load: () =>
      enqueue(async () => {
        const raw = await disk.getItem(storageKey);
        const saved: unknown =
          raw === null ? initialSnapshot() : JSON.parse(raw);
        if (!valid(saved)) throw new Error("Unrecognised saved account.");
        const state = releaseExpired(saved.state, Date.now());
        await commit(
          { ...saved, state },
          raw === null || state !== saved.state,
        );
      }),
    update: (change: (s: Snapshot) => Snapshot) =>
      enqueue(async () => {
        if (!current) throw new Error("Your passes are still loading.");
        const next = change(current);
        if (next !== current) await commit(next, true);
      }),
  };
}
