export type Offer = {
  id: string;
  entitlement_id: string;
  seller_id: string;
  amount_shannons: string;
  asset: "CKB";
  share_url: string;
  expires_at: string;
};

export type OffersPage = {
  items: Offer[];
  next_cursor: string | null;
};
export type OwnedPassStatus = "draft" | "available" | "reserved" | "sold" | "redeemed" | "expired";
export type OwnedPass = { id: string; status: OwnedPassStatus; listing_id: string | null };
export type OwnedPassesPage = { items: OwnedPass[]; next_cursor: string | null };
export type PublishOfferInput = { entitlement_id: string; amount_shannons: string; expires_at: string };
export type TradeStatus = "creating_invoice" | "awaiting_payment" | "settling" | "completing" | "completed" | "cancelling" | "cancelled";
export type Trade = {
  id: string; listing_id: string; entitlement_id: string; seller_id: string; buyer_id: string;
  amount_shannons: string; asset: "CKB"; status: TradeStatus; unresolved: boolean;
  cancellation_requested: boolean; reservation_expires_at: string;
  payment_request: string | null; credential_id: string | null;
};
export type CreateTradeInput = { listing_id: string; expected_amount_shannons: string };

export type User = { id: string; email: string };
export type SessionResponse = {
  user: User;
  access_token: string;
  token_type: "Bearer";
  expires_in: number;
};
export type OnboardingStatus = "not_started" | "in_progress" | "completed" | "skipped";
export type Onboarding = {
  version: number;
  status: OnboardingStatus;
  completed_at: string | null;
  skipped_at: string | null;
};
export type Preferences = {
  city: string | null;
  timezone: string | null;
  currency: string | null;
  categories: string[];
  merchant_ids: string[];
  minimum_price: string | null;
  maximum_price: string | null;
  availability_alerts_enabled: boolean;
  push_alerts_enabled: boolean;
  email_alerts_enabled: boolean;
  quiet_hours_start: string | null;
  quiet_hours_end: string | null;
};
export type SavedSearch = {
  id: string;
  name: string | null;
  city: string | null;
  currency: string | null;
  categories: string[];
  merchant_ids: string[];
  minimum_price: string | null;
  maximum_price: string | null;
  intended_redemption_at: string | null;
  availability_only: boolean;
  enabled: boolean;
  created_at: string;
  updated_at: string;
};
export type SavedSearchInput = Omit<SavedSearch, "id" | "created_at" | "updated_at">;

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status?: number,
  ) {
    super(message);
  }
}

const configuredApiUrl = process.env.EXPO_PUBLIC_API_URL;
const rawApiUrl =
  typeof configuredApiUrl === "string" ? configuredApiUrl.trim() : "";
let apiBaseUrl = "";
let configurationError = "";

if (rawApiUrl) {
  try {
    const url = new URL(rawApiUrl);
    if (
      !["http:", "https:"].includes(url.protocol) ||
      url.username ||
      url.password ||
      url.search ||
      url.hash
    ) {
      throw new Error();
    }
    const path = url.pathname.replace(/\/+$/, "").replace(/\/v1$/i, "");
    apiBaseUrl = `${url.origin}${path}`;
  } catch {
    configurationError = "Set EXPO_PUBLIC_API_URL to a valid HTTP or HTTPS API URL.";
  }
}

export const apiConfigured = rawApiUrl.length > 0;
export const apiOrigin = apiBaseUrl;

export function getApiConfigurationError() {
  return configurationError;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isUuid(value: unknown): value is string {
  return (
    typeof value === "string" &&
    /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value)
  );
}

function isShannonAmount(value: unknown): value is string {
  if (typeof value !== "string" || !/^\d{1,20}$/.test(value)) return false;
  const normalized = value.replace(/^0+(?=\d)/, "");
  return normalized.length < 20 || normalized <= "18446744073709551615";
}

export function isOfferId(value: string) {
  return isUuid(value);
}

function parseOffer(value: unknown): Offer {
  if (
    !isRecord(value) ||
    !isUuid(value.id) ||
    !isUuid(value.entitlement_id) ||
    !isUuid(value.seller_id) ||
    !isShannonAmount(value.amount_shannons) ||
    value.asset !== "CKB" ||
    typeof value.share_url !== "string" ||
    !value.share_url.startsWith("/offers/") ||
    typeof value.expires_at !== "string" ||
    !Number.isFinite(Date.parse(value.expires_at))
  ) {
    throw new ApiError("The server returned an invalid Offer.");
  }

  return {
    id: value.id,
    entitlement_id: value.entitlement_id,
    seller_id: value.seller_id,
    amount_shannons: value.amount_shannons,
    asset: "CKB",
    share_url: value.share_url,
    expires_at: value.expires_at,
  };
}

function parseOffersPage(value: unknown): OffersPage {
  if (
    !isRecord(value) ||
    !Array.isArray(value.items) ||
    !(value.next_cursor === null || isUuid(value.next_cursor))
  ) {
    throw new ApiError("The server returned an invalid Offers page.");
  }
  return { items: value.items.map(parseOffer), next_cursor: value.next_cursor };
}

const tradeStatuses: TradeStatus[] = ["creating_invoice", "awaiting_payment", "settling", "completing", "completed", "cancelling", "cancelled"];
function parseTrade(value: unknown): Trade {
  if (!isRecord(value) || !isUuid(value.id) || !isUuid(value.listing_id) || !isUuid(value.entitlement_id) ||
    !isUuid(value.seller_id) || !isUuid(value.buyer_id) || !isShannonAmount(value.amount_shannons) || value.amount_shannons === "0" ||
    value.asset !== "CKB" || !tradeStatuses.includes(value.status as TradeStatus) ||
    typeof value.unresolved !== "boolean" || typeof value.cancellation_requested !== "boolean" ||
    typeof value.reservation_expires_at !== "string" || !Number.isFinite(Date.parse(value.reservation_expires_at)) ||
    !(value.payment_request === null || typeof value.payment_request === "string") ||
    !(value.credential_id === null || isUuid(value.credential_id))) {
    throw new ApiError("The server returned invalid checkout details.");
  }
  return {
    id: value.id, listing_id: value.listing_id, entitlement_id: value.entitlement_id,
    seller_id: value.seller_id, buyer_id: value.buyer_id, amount_shannons: value.amount_shannons,
    asset: "CKB", status: value.status as TradeStatus, unresolved: value.unresolved,
    cancellation_requested: value.cancellation_requested, reservation_expires_at: value.reservation_expires_at,
    payment_request: value.payment_request, credential_id: value.credential_id,
  };
}

type RequestOptions = {
  signal?: AbortSignal;
  method?: "GET" | "POST" | "PUT" | "DELETE";
  body?: unknown;
  token?: string;
  idempotencyKey?: string;
};

async function request<T>(
  path: string,
  parse: (value: unknown) => T,
  options: RequestOptions = {},
): Promise<T> {
  const { signal, method = "GET", body: requestBody, token, idempotencyKey } = options;
  if (configurationError) throw new ApiError(configurationError);
  if (signal?.aborted) throw new ApiError("Request cancelled.");

  const controller = new AbortController();
  let timedOut = false;
  const timeout = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, 10_000);
  const abort = () => controller.abort();
  signal?.addEventListener("abort", abort, { once: true });

  try {
    const response = await fetch(`${apiBaseUrl}${path}`, {
      method,
      headers: {
        Accept: "application/json",
        ...(requestBody === undefined ? {} : { "Content-Type": "application/json" }),
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        ...(idempotencyKey ? { "Idempotency-Key": idempotencyKey } : {}),
      },
      ...(requestBody === undefined ? {} : { body: JSON.stringify(requestBody) }),
      signal: controller.signal,
    });
    if (response.status === 204) {
      if (!response.ok) throw new ApiError(`Request failed with status ${response.status}.`, response.status);
      return parse(undefined);
    }
    let body: unknown;
    try {
      body = await response.json();
    } catch {
      throw new ApiError("The server returned invalid JSON.", response.status);
    }

    if (!response.ok) {
      const message =
        isRecord(body) && typeof body.message === "string"
          ? body.message
          : `Request failed with status ${response.status}.`;
      throw new ApiError(message, response.status);
    }
    return parse(body);
  } catch (error) {
    if (error instanceof ApiError) throw error;
    if (signal?.aborted) throw error;
    if (timedOut) throw new ApiError("The request timed out. Try again.");
    throw new ApiError(
      "Could not reach the server. Check your connection and try again.",
    );
  } finally {
    clearTimeout(timeout);
    signal?.removeEventListener("abort", abort);
  }
}

export function listOffers(after?: string, signal?: AbortSignal) {
  const query = new URLSearchParams({ limit: "20" });
  if (after) query.set("after", after);
  return request(`/v1/listings?${query}`, parseOffersPage, { signal });
}

export function getOffer(id: string, signal?: AbortSignal) {
  return request(`/v1/listings/${encodeURIComponent(id)}`, parseOffer, { signal });
}

function parseOwnedPass(value: unknown): OwnedPass {
  if (!isRecord(value) || !isUuid(value.id) ||
    !["draft", "available", "reserved", "sold", "redeemed", "expired"].includes(String(value.status)) ||
    !(value.listing_id === null || isUuid(value.listing_id))) {
    throw new ApiError("The server returned an invalid Pass.");
  }
  return { id: value.id, status: value.status as OwnedPassStatus, listing_id: value.listing_id as string | null };
}
function parseOwnedPassesPage(value: unknown): OwnedPassesPage {
  if (!isRecord(value) || !Array.isArray(value.items) || !(value.next_cursor === null || isUuid(value.next_cursor))) {
    throw new ApiError("The server returned an invalid Pass list.");
  }
  return { items: value.items.map(parseOwnedPass), next_cursor: value.next_cursor };
}

function parseUser(value: unknown): User {
  if (!isRecord(value) || !isUuid(value.id) || typeof value.email !== "string") {
    throw new ApiError("The server returned an invalid account.");
  }
  return { id: value.id, email: value.email };
}
function parseSession(value: unknown): SessionResponse {
  if (
    !isRecord(value) || typeof value.access_token !== "string" || !value.access_token ||
    value.token_type !== "Bearer" || typeof value.expires_in !== "number" ||
    !Number.isSafeInteger(value.expires_in) || value.expires_in <= 0
  ) throw new ApiError("The server returned an invalid sign-in response.");
  return { user: parseUser(value.user), access_token: value.access_token, token_type: "Bearer", expires_in: value.expires_in };
}
const parseStatus = (value: unknown): value is OnboardingStatus =>
  value === "not_started" || value === "in_progress" || value === "completed" || value === "skipped";
function parseOnboarding(value: unknown): Onboarding {
  if (!isRecord(value) || !Number.isInteger(value.version) || (value.version as number) < 0 || !parseStatus(value.status) || !nullableString(value.completed_at) || !nullableString(value.skipped_at)) {
    throw new ApiError("The server returned invalid onboarding progress.");
  }
  return { version: value.version as number, status: value.status, completed_at: value.completed_at, skipped_at: value.skipped_at };
}
function nullableString(value: unknown): value is string | null { return value === null || typeof value === "string"; }
function nullablePrice(value: unknown): value is string | null {
  if (value === null) return true;
  if (typeof value !== "string" || !/^\d{1,20}$/.test(value)) return false;
  const normalized = value.replace(/^0+(?=\d)/, "");
  return normalized.length < 20 || normalized <= "18446744073709551615";
}
function stringArray(value: unknown): value is string[] { return Array.isArray(value) && value.every((item) => typeof item === "string"); }
function uuidArray(value: unknown): value is string[] { return Array.isArray(value) && value.every(isUuid); }
function parsePreferences(value: unknown): Preferences {
  if (!isRecord(value) || !nullableString(value.city) || !nullableString(value.timezone) || !nullableString(value.currency) || !stringArray(value.categories) || !uuidArray(value.merchant_ids) || !nullablePrice(value.minimum_price) || !nullablePrice(value.maximum_price) || typeof value.availability_alerts_enabled !== "boolean" || typeof value.push_alerts_enabled !== "boolean" || typeof value.email_alerts_enabled !== "boolean" || !nullableString(value.quiet_hours_start) || !nullableString(value.quiet_hours_end)) {
    throw new ApiError("The server returned invalid preferences.");
  }
  return {
    city: value.city, timezone: value.timezone, currency: value.currency,
    categories: value.categories, merchant_ids: value.merchant_ids,
    minimum_price: value.minimum_price, maximum_price: value.maximum_price,
    availability_alerts_enabled: value.availability_alerts_enabled,
    push_alerts_enabled: value.push_alerts_enabled, email_alerts_enabled: value.email_alerts_enabled,
    quiet_hours_start: value.quiet_hours_start, quiet_hours_end: value.quiet_hours_end,
  };
}
function parseSavedSearch(value: unknown): SavedSearch {
  if (!isRecord(value) || !isUuid(value.id) || !nullableString(value.name) || !nullableString(value.city) || !nullableString(value.currency) || !stringArray(value.categories) || !uuidArray(value.merchant_ids) || !nullablePrice(value.minimum_price) || !nullablePrice(value.maximum_price) || !nullableString(value.intended_redemption_at) || typeof value.availability_only !== "boolean" || typeof value.enabled !== "boolean" || typeof value.created_at !== "string" || !Number.isFinite(Date.parse(value.created_at)) || typeof value.updated_at !== "string" || !Number.isFinite(Date.parse(value.updated_at))) {
    throw new ApiError("The server returned an invalid saved search.");
  }
  return {
    id: value.id, name: value.name, city: value.city, currency: value.currency,
    categories: value.categories, merchant_ids: value.merchant_ids,
    minimum_price: value.minimum_price, maximum_price: value.maximum_price,
    intended_redemption_at: value.intended_redemption_at,
    availability_only: value.availability_only, enabled: value.enabled,
    created_at: value.created_at, updated_at: value.updated_at,
  };
}
function parseSavedSearches(value: unknown): SavedSearch[] {
  if (!Array.isArray(value)) throw new ApiError("The server returned an invalid saved search list.");
  return value.map(parseSavedSearch);
}
const parseVoid = (value: unknown) => {
  if (value !== undefined) throw new ApiError("The server returned an unexpected response.");
  return undefined;
};

export const registerAccount = (email: string, password: string) =>
  request("/v1/auth/register", parseSession, { method: "POST", body: { email, password } });
export const loginAccount = (email: string, password: string) =>
  request("/v1/auth/login", parseSession, { method: "POST", body: { email, password } });
export const getMe = (token: string, signal?: AbortSignal) =>
  request("/v1/me", parseUser, { token, signal });
export const getOnboarding = (token: string, signal?: AbortSignal) =>
  request("/v1/me/onboarding", parseOnboarding, { token, signal });
export const saveOnboarding = (token: string, version: number, status: OnboardingStatus) =>
  request("/v1/me/onboarding", parseOnboarding, { method: "PUT", token, body: { version, status } });
export const getPreferences = (token: string, signal?: AbortSignal) =>
  request("/v1/me/preferences", parsePreferences, { token, signal });
export const savePreferences = (token: string, preferences: Preferences) =>
  request("/v1/me/preferences", parsePreferences, { method: "PUT", token, body: preferences });
export const getSavedSearches = (token: string, signal?: AbortSignal) =>
  request("/v1/me/saved-searches", parseSavedSearches, { token, signal });
export const createSavedSearch = (token: string, input: SavedSearchInput) =>
  request("/v1/me/saved-searches", parseSavedSearch, { method: "POST", token, body: input });
export const updateSavedSearch = (token: string, id: string, input: SavedSearchInput) =>
  request(`/v1/me/saved-searches/${encodeURIComponent(id)}`, parseSavedSearch, { method: "PUT", token, body: input });
export const deleteSavedSearch = (token: string, id: string) =>
  request(`/v1/me/saved-searches/${encodeURIComponent(id)}`, parseVoid, { method: "DELETE", token });

export function shannonsFromCkb(value: string): string | null {
  const normalized = value.trim();
  if (!normalized) return "";
  if (!/^\d+(?:\.\d{1,8})?$/.test(normalized)) return null;
  const [whole, fraction = ""] = normalized.split(".");
  const amount = `${whole}${fraction.padEnd(8, "0")}`.replace(/^0+(?=\d)/, "");
  const number = BigInt(amount || "0");
  return number <= 18446744073709551615n ? number.toString() : null;
}
export function ckbFromShannons(value: string | null): string {
  if (value === null) return "";
  const amount = value.padStart(9, "0");
  const fraction = amount.slice(-8).replace(/0+$/, "");
  return `${amount.slice(0, -8)}${fraction ? `.${fraction}` : ""}`;
}

export function formatShannons(amount: string) {
  const [whole, fraction] = [
    amount.slice(0, -8) || "0",
    amount.slice(-8).padStart(8, "0").replace(/0+$/, ""),
  ];
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return `${grouped}${fraction ? `.${fraction}` : ""} CKB`;
}

export function formatOfferExpiry(timestamp: string) {
  return new Date(timestamp).toLocaleString("en-NG", {
    dateStyle: "medium",
    timeStyle: "short",
    timeZone: "Africa/Lagos",
  });
}

export function listOwnedPasses(token: string, after?: string, signal?: AbortSignal) {
  const query = new URLSearchParams({ limit: "20" });
  if (after) query.set("after", after);
  return request(`/v1/me/entitlements?${query}`, parseOwnedPassesPage, { signal, token });
}
export function getOwnedPass(token: string, id: string, signal?: AbortSignal) {
  return request(`/v1/entitlements/${encodeURIComponent(id)}`, parseOwnedPass, { signal, token });
}
export function publishOffer(token: string, idempotencyKey: string, input: PublishOfferInput) {
  return request("/v1/listings", parseOffer, { method: "POST", token, idempotencyKey, body: input });
}
export function createTrade(token: string, idempotencyKey: string, input: CreateTradeInput) {
  return request("/v1/trades", parseTrade, { method: "POST", token, idempotencyKey, body: input });
}
export function getTrade(token: string, id: string, signal?: AbortSignal) {
  return request(`/v1/trades/${encodeURIComponent(id)}`, parseTrade, { token, signal });
}
export function cancelTrade(token: string, id: string) {
  return request(`/v1/trades/${encodeURIComponent(id)}/cancel`, parseTrade, { method: "POST", token });
}
