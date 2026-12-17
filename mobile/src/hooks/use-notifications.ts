import { useCallback, useEffect, useMemo, useState } from "react";
import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import { listNotifications, markAllNotificationsRead, markNotificationRead, type BuyerCredential, type Notification, type NotificationPage } from "../data/api";
import { cacheNotificationPage, queueNotificationSave, readNotificationCache, syncNotificationSaves } from "../data/notification-cache";
import { useGuestSessionStore } from "../state/guest-session";
import { useSessionStore } from "../state/session";

type InboxOwner = { scope: string; credential: BuyerCredential };
function updatePages(old: { pages: NotificationPage[]; pageParams: unknown[] } | undefined, item: Notification, unreadCount?: number) {
  if (!old) return old;
  const pages = old.pages.map((page) => {
    let becameRead = false;
    const items = page.items.map((current) => {
      if (current.id !== item.id) return current;
      becameRead = current.read_at === null && item.read_at !== null;
      return item;
    });
    return { ...page, items, unread_count: unreadCount ?? Math.max(0, page.unread_count - (becameRead ? 1 : 0)) };
  });
  return { ...old, pages };
}

export function useNotifications() {
  const session = useSessionStore((state) => state.session);
  const guest = useGuestSessionStore((state) => state.session);
  const owner = useMemo<InboxOwner | null>(() => session
    ? { scope: `account:${session.user.id}`, credential: { token: session.accessToken } }
    : guest ? { scope: `guest:${guest.session_id}`, credential: { guestSession: guest.guest_session } } : null, [session, guest]);
  const ownerScope = owner?.scope;
  const credential = owner?.credential;
  const client = useQueryClient();
  const [cacheScope, setCacheScope] = useState("");
  const cacheReady = !ownerScope || cacheScope === ownerScope;
  const key = useMemo(() => ["notifications", ownerScope ?? ""] as const, [ownerScope]);

  useEffect(() => {
    let mounted = true;
    if (!ownerScope) return () => { mounted = false; };
    readNotificationCache(ownerScope).then((cache) => {
      if (!mounted) return;
      if (!client.getQueryData(key)) client.setQueryData(key, {
          pages: [{ items: cache.items, next_cursor: null, unread_count: cache.unread_count }],
          pageParams: [undefined],
        });
      setCacheScope(ownerScope);
    }).catch(() => { if (mounted) setCacheScope(ownerScope); });
    return () => { mounted = false; };
  }, [ownerScope, client, key]);

  const query = useInfiniteQuery({
    queryKey: key,
    enabled: Boolean(ownerScope && credential && cacheReady),
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam, signal }) => {
      const page = await listNotifications(credential!, pageParam, signal);
      await cacheNotificationPage(ownerScope!, page.items, page.unread_count).catch(() => {});
      return page;
    },
    getNextPageParam: (page) => page.next_cursor ?? undefined,
  });

  const markRead = useCallback(async (notification: Notification) => {
    if (!credential || !ownerScope || notification.read_at) return;
    const updated = await markNotificationRead(credential, notification.id);
    const oldCount = client.getQueryData<{ pages: NotificationPage[] }>(key)?.pages[0]?.unread_count ?? 0;
    const unreadCount = Math.max(0, oldCount - (updated.read_at ? 1 : 0));
    client.setQueryData(key, (old: { pages: NotificationPage[]; pageParams: unknown[] } | undefined) => updatePages(old, updated, unreadCount));
    await cacheNotificationPage(ownerScope, [updated], unreadCount).catch(() => {});
  }, [credential, ownerScope, client, key]);

  const markAllRead = useCallback(async () => {
    if (!credential || !ownerScope) return;
    await markAllNotificationsRead(credential);
    const readAt = new Date().toISOString();
    const data = client.getQueryData<{ pages: NotificationPage[]; pageParams: unknown[] }>(key);
    const items = data?.pages.flatMap((page) => page.items).map((item) => ({ ...item, read_at: item.read_at ?? readAt })) ?? [];
    client.setQueryData(key, (old: { pages: NotificationPage[]; pageParams: unknown[] } | undefined) => old ? ({
      ...old,
      pages: old.pages.map((page) => ({ ...page, unread_count: 0, items: page.items.map((item) => ({ ...item, read_at: item.read_at ?? readAt })) })),
    }) : old);
    const cached = await readNotificationCache(ownerScope).catch(() => ({ items: [] as Notification[], unread_count: 0 }));
    const updatedCache = new Map(cached.items.map((item) => [item.id, { ...item, read_at: item.read_at ?? readAt }]));
    for (const item of items) updatedCache.set(item.id, item);
    await cacheNotificationPage(ownerScope, [...updatedCache.values()], 0).catch(() => {});
  }, [credential, ownerScope, client, key]);

  const setSaved = useCallback(async (notification: Notification, saved: boolean) => {
    if (!credential || !ownerScope) return { failed: true, rejectedIds: [] as string[] };
    await queueNotificationSave(ownerScope, notification, saved);
    const local = { ...notification, saved };
    client.setQueryData(key, (old: { pages: NotificationPage[]; pageParams: unknown[] } | undefined) => updatePages(old, local));
    try {
      const result = await syncNotificationSaves(ownerScope, credential);
      const cache = await readNotificationCache(ownerScope);
      for (const item of cache.items) client.setQueryData(key, (old: { pages: NotificationPage[]; pageParams: unknown[] } | undefined) => updatePages(old, item));
      return { failed: false, rejectedIds: result.rejectedIds };
    } catch {
      return { failed: true, rejectedIds: [] as string[] };
    }
  }, [credential, ownerScope, client, key]);

  const syncPending = useCallback(async () => {
    if (!credential || !ownerScope) return [] as string[];
    const result = await syncNotificationSaves(ownerScope, credential);
    const cache = await readNotificationCache(ownerScope);
    for (const item of cache.items) client.setQueryData(key, (old: { pages: NotificationPage[]; pageParams: unknown[] } | undefined) => updatePages(old, item));
    return result.rejectedIds;
  }, [credential, ownerScope, client, key]);

  const items = query.data?.pages.flatMap((page) => page.items) ?? [];
  const unreadCount = query.data?.pages[0]?.unread_count ?? 0;
  return { ...query, items, unreadCount, hasOwner: Boolean(owner), cacheReady, markRead, markAllRead, setSaved, syncPending };
}
