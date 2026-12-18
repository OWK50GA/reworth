import * as SecureStore from "expo-secure-store";
import { Platform } from "react-native";
import { apiOrigin, syncSavedNotifications, unsaveNotification, type BuyerCredential, type Notification } from "./api";

type CacheIndex = { ids: string[]; unread_count: number; pending_save: string[]; pending_unsave: string[] };
const prefix = (scope: string) => `reworth.notifications.v1:${encodeURIComponent(apiOrigin)}:${encodeURIComponent(scope)}`;
const indexKey = (scope: string) => `${prefix(scope)}:index`;
const itemKey = (scope: string, id: string) => `${prefix(scope)}:${id}`;
const empty = (): CacheIndex => ({ ids: [], unread_count: 0, pending_save: [], pending_unsave: [] });
function parseIndex(raw: string | null): CacheIndex {
  if (!raw) return empty();
  try {
    const value: unknown = JSON.parse(raw);
    if (typeof value !== "object" || value === null) return empty();
    const data = value as Partial<CacheIndex>;
    return Array.isArray(data.ids) && data.ids.every((id) => typeof id === "string") && Number.isSafeInteger(data.unread_count) &&
      Array.isArray(data.pending_save) && data.pending_save.every((id) => typeof id === "string") &&
      Array.isArray(data.pending_unsave) && data.pending_unsave.every((id) => typeof id === "string")
      ? { ids: data.ids, unread_count: data.unread_count as number, pending_save: data.pending_save, pending_unsave: data.pending_unsave }
      : empty();
  } catch { return empty(); }
}
async function readIndex(scope: string) {
  return parseIndex(await SecureStore.getItemAsync(indexKey(scope)));
}
async function writeIndex(scope: string, index: CacheIndex) {
  await SecureStore.setItemAsync(indexKey(scope), JSON.stringify(index));
}
async function readItem(scope: string, id: string): Promise<Notification | null> {
  const raw = await SecureStore.getItemAsync(itemKey(scope, id));
  if (!raw) return null;
  try { return JSON.parse(raw) as Notification; } catch { return null; }
}
function applyPendingSave(item: Notification, index: CacheIndex) {
  if (index.pending_unsave.includes(item.id)) return { ...item, saved: false };
  return index.pending_save.includes(item.id) ? { ...item, saved: true } : item;
}
export async function readNotificationCache(scope: string) {
  if (Platform.OS === "web") return { items: [] as Notification[], unread_count: 0 };
  const index = await readIndex(scope);
  const items = (await Promise.all(index.ids.map((id) => readItem(scope, id))))
    .filter((item): item is Notification => item !== null).map((item) => applyPendingSave(item, index));
  return { items, unread_count: index.unread_count };
}
export async function cacheNotificationPage(scope: string, items: Notification[], unreadCount: number) {
  if (Platform.OS === "web") return;
  const index = await readIndex(scope);
  const ids = [...new Set([...index.pending_save, ...index.pending_unsave, ...items.map((item) => item.id), ...index.ids])].slice(0, 100);
  await Promise.all(items.map((item) => SecureStore.setItemAsync(itemKey(scope, item.id), JSON.stringify(applyPendingSave(item, index)))));
  await writeIndex(scope, { ...index, ids, unread_count: unreadCount });
}
export async function queueNotificationSave(scope: string, notification: Notification, saved: boolean) {
  if (Platform.OS === "web") return;
  const index = await readIndex(scope);
  const next = { ...notification, saved };
  await SecureStore.setItemAsync(itemKey(scope, notification.id), JSON.stringify(next));
  await writeIndex(scope, {
    ...index,
    ids: [...new Set([notification.id, ...index.pending_save, ...index.pending_unsave, ...index.ids])].slice(0, 100),
    pending_save: saved ? [...new Set([...index.pending_save, notification.id])] : index.pending_save.filter((id) => id !== notification.id),
    pending_unsave: saved ? index.pending_unsave.filter((id) => id !== notification.id) : [...new Set([...index.pending_unsave, notification.id])],
  });
}
export async function syncNotificationSaves(scope: string, credential: BuyerCredential) {
  if (Platform.OS === "web") return { rejectedIds: [] as string[] };
  const index = await readIndex(scope);
  const rejectedIds: string[] = [];
  for (let start = 0; start < index.pending_save.length; start += 100) {
    const ids = index.pending_save.slice(start, start + 100);
    const result = await syncSavedNotifications(credential, ids);
    rejectedIds.push(...result.rejected_ids);
    const savedIds = new Set(result.saved.map((item) => item.id));
    for (const item of result.saved) await SecureStore.setItemAsync(itemKey(scope, item.id), JSON.stringify(item));
    index.pending_save = index.pending_save.filter((id) => !savedIds.has(id));
    await writeIndex(scope, index);
  }
  for (const id of [...index.pending_unsave]) {
    const item = await unsaveNotification(credential, id);
    await SecureStore.setItemAsync(itemKey(scope, id), JSON.stringify(item));
    index.pending_unsave = index.pending_unsave.filter((pending) => pending !== id);
    await writeIndex(scope, index);
  }
  return { rejectedIds };
}
export async function transferNotificationCache(fromScope: string, toScope: string) {
  if (Platform.OS === "web") return;
  const source = await readIndex(fromScope);
  const target = await readIndex(toScope);
  const items = (await Promise.all(source.ids.map((id) => readItem(fromScope, id)))).filter((item): item is Notification => item !== null);
  const pendingIndex: CacheIndex = {
    ids: [], unread_count: 0,
    pending_save: [...new Set([...target.pending_save, ...source.pending_save])],
    pending_unsave: [...new Set([...target.pending_unsave, ...source.pending_unsave])],
  };
  await Promise.all(items.map((item) => SecureStore.setItemAsync(itemKey(toScope, item.id), JSON.stringify(applyPendingSave(item, pendingIndex)))));
  await writeIndex(toScope, {
    ids: [...new Set([...target.pending_save, ...target.pending_unsave, ...source.pending_save, ...source.pending_unsave, ...items.map((item) => item.id), ...target.ids])].slice(0, 100),
    unread_count: Math.max(source.unread_count, target.unread_count),
    pending_save: pendingIndex.pending_save,
    pending_unsave: pendingIndex.pending_unsave,
  });
}
