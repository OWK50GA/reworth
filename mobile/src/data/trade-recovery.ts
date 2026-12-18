import AsyncStorage from "@react-native-async-storage/async-storage";
import { apiOrigin, isOfferId } from "./api";

export type TradeRecovery = {
  version: 1;
  apiOrigin: string;
  accountId: string;
  tradeId: string;
  listingId: string;
  amountShannons: string;
  createdAt: string;
  acknowledged: boolean;
};
export type GuestTradeRecovery = Omit<TradeRecovery, "accountId"> & { guestSessionId: string };

function prefix(origin: string, accountId: string) {
  return `reworth.trade-recovery.v1:${encodeURIComponent(origin)}:${accountId}:`;
}
export function tradeRecoveryKey(record: Pick<TradeRecovery, "apiOrigin" | "accountId" | "tradeId">) {
  return `${prefix(record.apiOrigin, record.accountId)}${record.tradeId}`;
}
function valid(value: unknown, key: string): value is TradeRecovery {
  if (typeof value !== "object" || value === null) return false;
  const data = value as Partial<TradeRecovery>;
  return data.version === 1 && data.apiOrigin === apiOrigin && typeof data.accountId === "string" &&
    typeof data.tradeId === "string" && isOfferId(data.tradeId) && key === tradeRecoveryKey(data as TradeRecovery) &&
    typeof data.listingId === "string" && isOfferId(data.listingId) &&
    typeof data.amountShannons === "string" && /^\d{1,20}$/.test(data.amountShannons) &&
    typeof data.createdAt === "string" && Number.isFinite(Date.parse(data.createdAt)) &&
    typeof data.acknowledged === "boolean";
}
export async function saveTradeRecovery(record: TradeRecovery) {
  await AsyncStorage.setItem(tradeRecoveryKey(record), JSON.stringify(record));
}
export async function readTradeRecovery(origin: string, accountId: string, tradeId: string) {
  const key = `${prefix(origin, accountId)}${tradeId}`;
  const raw = await AsyncStorage.getItem(key);
  if (!raw) return null;
  try {
    const value: unknown = JSON.parse(raw);
    if (valid(value, key) && value.accountId === accountId && value.tradeId === tradeId) return value;
  } catch { /* Remove malformed local recovery data below. */ }
  await AsyncStorage.removeItem(key).catch(() => {});
  return null;
}
export async function findTradeRecovery(origin: string, accountId: string, listingId: string) {
  const keys = (await AsyncStorage.getAllKeys()).filter((key) => key.startsWith(prefix(origin, accountId)));
  const records = await Promise.all(keys.map(async (key) => {
    const raw = await AsyncStorage.getItem(key);
    if (!raw) return null;
    try {
      const value: unknown = JSON.parse(raw);
      if (valid(value, key) && value.accountId === accountId && value.listingId === listingId) return value;
    } catch { /* Remove malformed local recovery data below. */ }
    await AsyncStorage.removeItem(key).catch(() => {});
    return null;
  }));
  return records.find((record): record is TradeRecovery => record !== null) ?? null;
}
export async function listTradeRecoveries(origin: string, accountId: string) {
  const keys = (await AsyncStorage.getAllKeys()).filter((key) => key.startsWith(prefix(origin, accountId)));
  const records = await Promise.all(keys.map(async (key) => {
    const raw = await AsyncStorage.getItem(key);
    if (!raw) return null;
    try {
      const value: unknown = JSON.parse(raw);
      if (valid(value, key) && value.accountId === accountId) return value;
    } catch { /* Remove malformed local recovery data below. */ }
    await AsyncStorage.removeItem(key).catch(() => {});
    return null;
  }));
  return records.filter((record): record is TradeRecovery => record !== null).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}
export async function removeTradeRecovery(record: TradeRecovery) {
  await AsyncStorage.removeItem(tradeRecoveryKey(record));
}

function guestPrefix(origin: string, sessionId: string) {
  return `reworth.guest-trade-recovery.v1:${encodeURIComponent(origin)}:${sessionId}:`;
}
function guestKey(record: Pick<GuestTradeRecovery, "apiOrigin" | "guestSessionId" | "tradeId">) {
  return `${guestPrefix(record.apiOrigin, record.guestSessionId)}${record.tradeId}`;
}
function validGuest(value: unknown, key: string): value is GuestTradeRecovery {
  if (typeof value !== "object" || value === null) return false;
  const data = value as Partial<GuestTradeRecovery>;
  return data.version === 1 && data.apiOrigin === apiOrigin && typeof data.guestSessionId === "string" && isOfferId(data.guestSessionId) &&
    typeof data.tradeId === "string" && isOfferId(data.tradeId) && key === guestKey(data as GuestTradeRecovery) &&
    typeof data.listingId === "string" && isOfferId(data.listingId) && typeof data.amountShannons === "string" &&
    /^\d{1,20}$/.test(data.amountShannons) && typeof data.createdAt === "string" && Number.isFinite(Date.parse(data.createdAt)) &&
    typeof data.acknowledged === "boolean";
}
export async function saveGuestTradeRecovery(record: GuestTradeRecovery) {
  await AsyncStorage.setItem(guestKey(record), JSON.stringify(record));
}
export async function readGuestTradeRecovery(origin: string, sessionId: string, tradeId: string) {
  const key = `${guestPrefix(origin, sessionId)}${tradeId}`;
  const raw = await AsyncStorage.getItem(key);
  if (!raw) return null;
  try {
    const value: unknown = JSON.parse(raw);
    if (validGuest(value, key) && value.guestSessionId === sessionId && value.tradeId === tradeId) return value;
  } catch { /* Remove malformed recovery data below. */ }
  await AsyncStorage.removeItem(key).catch(() => {});
  return null;
}
export async function findGuestTradeRecovery(origin: string, sessionId: string, listingId: string) {
  const keys = (await AsyncStorage.getAllKeys()).filter((key) => key.startsWith(guestPrefix(origin, sessionId)));
  for (const key of keys) {
    const raw = await AsyncStorage.getItem(key);
    if (!raw) continue;
    try {
      const value: unknown = JSON.parse(raw);
      if (validGuest(value, key) && value.listingId === listingId) return value;
    } catch { /* Remove malformed recovery data below. */ }
    await AsyncStorage.removeItem(key).catch(() => {});
  }
  return null;
}
export async function listGuestTradeRecoveries(origin: string, sessionId: string) {
  const keys = (await AsyncStorage.getAllKeys()).filter((key) => key.startsWith(guestPrefix(origin, sessionId)));
  const records = await Promise.all(keys.map(async (key) => {
    const raw = await AsyncStorage.getItem(key);
    if (!raw) return null;
    try {
      const value: unknown = JSON.parse(raw);
      if (validGuest(value, key) && value.guestSessionId === sessionId) return value;
    } catch { /* Remove malformed recovery data below. */ }
    await AsyncStorage.removeItem(key).catch(() => {});
    return null;
  }));
  return records.filter((record): record is GuestTradeRecovery => record !== null).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}
export async function removeGuestTradeRecovery(record: GuestTradeRecovery) {
  await AsyncStorage.removeItem(guestKey(record));
}
