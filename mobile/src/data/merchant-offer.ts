import { shannonsFromCkb, type CreateMerchantOfferInput, type Offer } from "./api.ts";

export type MerchantOfferForm = {
  title: string;
  description: string;
  merchantName: string;
  merchantLocation: string;
  city: string;
  categories: string;
  currency: string;
  unit: string;
  remaining: string;
  price: string;
  validityDays: 1 | 7 | 30;
  redemption: string;
  restrictions: string;
  redemptionStartAt: string;
  redemptionEndAt: string;
};

export type PendingMerchantOffer = {
  version: 1;
  accountId: string;
  apiOrigin: string;
  key: string;
  input: CreateMerchantOfferInput;
  attempted: boolean;
};

export const emptyMerchantOfferForm: MerchantOfferForm = {
  title: "",
  description: "",
  merchantName: "",
  merchantLocation: "",
  city: "",
  categories: "",
  currency: "NGN",
  unit: "visits",
  remaining: "1",
  price: "",
  validityDays: 7,
  redemption: "",
  restrictions: "",
  redemptionStartAt: "",
  redemptionEndAt: "",
};

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const rfc3339 = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d{1,9})?(Z|[+-]\d{2}:\d{2})$/i;

function text(value: string, label: string, max: number, required = false): string | null {
  const normalized = value.trim();
  if ((!normalized && required) || normalized.includes("\0") || [...normalized].length > max) {
    throw new Error(`${label} must be ${required ? "1 to " : "at most "}${max} characters.`);
  }
  return normalized || null;
}

export function parseRfc3339(value: string): string | null {
  const match = rfc3339.exec(value.trim());
  if (!match) return null;
  const [, yearText, monthText, dayText, hourText, minuteText, secondText, zone] = match;
  const year = Number(yearText);
  const month = Number(monthText);
  const day = Number(dayText);
  const hour = Number(hourText);
  const minute = Number(minuteText);
  const second = Number(secondText);
  const days = month === 2
    ? (year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28)
    : [4, 6, 9, 11].includes(month) ? 30 : 31;
  if (month < 1 || month > 12 || day < 1 || day > days || hour > 23 || minute > 59 || second > 59) return null;
  if (zone.toUpperCase() !== "Z") {
    const offsetHour = Number(zone.slice(1, 3));
    const offsetMinute = Number(zone.slice(4, 6));
    if (offsetHour > 23 || offsetMinute > 59) return null;
  }
  const timestamp = Date.parse(value.trim());
  return Number.isFinite(timestamp) ? new Date(timestamp).toISOString() : null;
}

export function validateMerchantOfferDetails(form: MerchantOfferForm): string | null {
  try {
    text(form.title, "Title", 160, true);
    text(form.description, "Description", 2000);
    text(form.merchantName, "Merchant name", 160, true);
    text(form.merchantLocation, "Merchant location", 160);
    text(form.city, "City", 120);
    const categories = [...new Set(form.categories.split(",").map((value) => value.trim().toLowerCase()).filter(Boolean))];
    if (categories.length > 20 || categories.some((value) => !text(value, "Each category", 50, true))) {
      return "Add at most 20 categories, each no longer than 50 characters.";
    }
    return null;
  } catch (error) {
    return error instanceof Error ? error.message : "Check the Offer details.";
  }
}

function jsonBytes(value: unknown) {
  let bytes = 0;
  for (const character of JSON.stringify(value)) {
    const code = character.codePointAt(0)!;
    bytes += code <= 0x7f ? 1 : code <= 0x7ff ? 2 : code <= 0xffff ? 3 : 4;
  }
  return bytes;
}

export function buildMerchantOfferInput(form: MerchantOfferForm, now = Date.now()): CreateMerchantOfferInput {
  const detailsError = validateMerchantOfferDetails(form);
  if (detailsError) throw new Error(detailsError);
  const remainingText = form.remaining.trim();
  if (!/^\d+$/.test(remainingText) || !Number.isSafeInteger(Number(remainingText)) || Number(remainingText) < 1) {
    throw new Error("Quantity must be a whole number greater than zero.");
  }
  const amount = shannonsFromCkb(form.price);
  if (!amount || amount === "0") throw new Error("Enter a price greater than zero in CKB, with up to 8 decimal places.");
  const currency = text(form.currency, "Currency", 3)?.toUpperCase() ?? null;
  if (currency !== null && !/^[A-Z]{3}$/.test(currency)) throw new Error("Currency must be a three-letter code such as NGN.");

  const startText = form.redemptionStartAt.trim();
  const endText = form.redemptionEndAt.trim();
  const start = startText ? parseRfc3339(startText) : null;
  const end = endText ? parseRfc3339(endText) : null;
  if (startText && !start) throw new Error("Redemption start must be a valid date and time with a timezone, for example 2027-01-28T09:00:00+01:00.");
  if (endText && !end) throw new Error("Redemption end must be a valid date and time with a timezone, for example 2027-01-28T17:00:00+01:00.");
  if (start && end && Date.parse(end) < Date.parse(start)) throw new Error("Redemption end must be the same time or later than redemption start.");

  const categories = [...new Set(form.categories.split(",").map((value) => value.trim().toLowerCase()).filter(Boolean))];
  const input: CreateMerchantOfferInput = {
    title: text(form.title, "Title", 160, true)!,
    description: text(form.description, "Description", 2000),
    categories,
    merchant: {
      name: text(form.merchantName, "Merchant name", 160, true)!,
      location: text(form.merchantLocation, "Merchant location", 160),
    },
    city: text(form.city, "City", 120),
    currency,
    unit: text(form.unit, "Pass unit", 64, true)!,
    remaining: Number(remainingText),
    amount_shannons: amount,
    expires_at: new Date(now + form.validityDays * 24 * 60 * 60 * 1000).toISOString(),
    redemption: text(form.redemption, "Redemption instructions", 2000),
    restrictions: text(form.restrictions, "Restrictions", 2000),
    redemption_start_at: start,
    redemption_end_at: end,
  };
  if (jsonBytes(input) > 8 * 1024) throw new Error("Offer details are too large. Shorten the text and try again.");
  return input;
}

function validInput(value: unknown): value is CreateMerchantOfferInput {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const input = value as Partial<CreateMerchantOfferInput>;
  const merchant = input.merchant;
  const optionalText = (item: unknown, max: number) => item === null || typeof item === "string" && Boolean(item.trim()) && !item.includes("\0") && [...item].length <= max;
  const timestamp = (item: unknown) => item === null || typeof item === "string" && parseRfc3339(item) !== null;
  return typeof input.title === "string" && Boolean(input.title.trim()) && !input.title.includes("\0") && [...input.title].length <= 160 &&
    optionalText(input.description, 2000) && Array.isArray(input.categories) && input.categories.length <= 20 && input.categories.every((item) => typeof item === "string" && Boolean(item.trim()) && !item.includes("\0") && [...item].length <= 50) &&
    typeof merchant === "object" && merchant !== null && typeof merchant.name === "string" && Boolean(merchant.name.trim()) && !merchant.name.includes("\0") && [...merchant.name].length <= 160 && optionalText(merchant.location, 160) &&
    optionalText(input.city, 120) && (input.currency === null || typeof input.currency === "string" && /^[A-Z]{3}$/.test(input.currency)) &&
    typeof input.unit === "string" && Boolean(input.unit.trim()) && !input.unit.includes("\0") && [...input.unit].length <= 64 &&
    Number.isSafeInteger(input.remaining) && (input.remaining as number) > 0 && typeof input.amount_shannons === "string" && /^\d{1,20}$/.test(input.amount_shannons) && BigInt(input.amount_shannons) > 0n && BigInt(input.amount_shannons) <= 18446744073709551615n &&
    typeof input.expires_at === "string" && parseRfc3339(input.expires_at) !== null && optionalText(input.redemption, 2000) && optionalText(input.restrictions, 2000) && timestamp(input.redemption_start_at) && timestamp(input.redemption_end_at) &&
    !(input.redemption_start_at && input.redemption_end_at && Date.parse(input.redemption_end_at) < Date.parse(input.redemption_start_at)) && jsonBytes(value) <= 8 * 1024;
}

export function merchantOfferPendingKey(origin: string, accountId: string) {
  return `reworth.pending-merchant-offer.v1:${encodeURIComponent(origin)}:${accountId}`;
}

export function isPendingMerchantOffer(value: unknown, origin: string, accountId: string): value is PendingMerchantOffer {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const record = value as Partial<PendingMerchantOffer>;
  return record.version === 1 && record.accountId === accountId && record.apiOrigin === origin &&
    typeof record.key === "string" && uuid.test(record.key) && record.key !== "00000000-0000-0000-0000-000000000000" &&
    typeof record.attempted === "boolean" && validInput(record.input);
}

export function matchesMerchantOffer(offer: Offer, record: PendingMerchantOffer, sellerId: string) {
  const { input } = record;
  const metadata = offer.metadata;
  const sameDate = (left: string | null, right: string | null) => left === null
    ? right === null
    : right !== null && Date.parse(left) === Date.parse(right);
  return offer.id === record.key && offer.seller_id === sellerId && offer.amount_shannons === input.amount_shannons &&
    Date.parse(offer.expires_at) === Date.parse(input.expires_at) && offer.pass?.type === "unit_based" &&
    offer.pass.unit === input.unit && offer.pass.remaining === input.remaining &&
    metadata?.listing_id === record.key && metadata.title === input.title && metadata.description === input.description &&
    metadata.merchant?.name === input.merchant.name && metadata.merchant.location === input.merchant.location && metadata.merchant.verified === false &&
    metadata.city === input.city && metadata.currency === input.currency && metadata.categories.length === input.categories.length &&
    metadata.categories.every((category, index) => category === input.categories[index]) && metadata.redemption === input.redemption &&
    metadata.restrictions === input.restrictions && sameDate(metadata.redemption_start_at, input.redemption_start_at) &&
    sameDate(metadata.redemption_end_at, input.redemption_end_at);
}
