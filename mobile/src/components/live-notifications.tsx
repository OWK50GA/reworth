import { useCallback, useState } from "react";
import { AppState, Text, View } from "react-native";
import { useFocusEffect, useRouter, type Href } from "expo-router";
import { apiOrigin, isOfferId, type Notification } from "../data/api";
import { readGuestTradeRecovery } from "../data/trade-recovery";
import { useNotifications } from "../hooks/use-notifications";
import { linkGuestSessionToAccount } from "../hooks/use-guest";
import { useGuestSessionStore } from "../state/guest-session";
import { useSessionStore } from "../state/session";
import { useTheme } from "../theme";
import { Button, StatePanel } from "./ui";
import { Page } from "./screens";

function tradeIdFrom(notification: Notification) {
  if (typeof notification.data !== "object" || notification.data === null || Array.isArray(notification.data)) return undefined;
  const data = notification.data as Record<string, unknown>;
  return typeof data.trade_id === "string" && isOfferId(data.trade_id) ? data.trade_id : undefined;
}

export function LiveNotifications() {
  const inbox = useNotifications();
  const { ui } = useTheme();
  const router = useRouter();
  const sessionState = useSessionStore((state) => state.status);
  const session = useSessionStore((state) => state.session);
  const guestState = useGuestSessionStore((state) => state.status);
  const guest = useGuestSessionStore((state) => state.session);
  const [busyId, setBusyId] = useState("");
  const [message, setMessage] = useState("");
  const [linking, setLinking] = useState(false);
  const syncPending = inbox.syncPending;

  useFocusEffect(useCallback(() => {
    void syncPending().catch(() => {});
    const subscription = AppState.addEventListener("change", (state) => {
      if (state === "active") void syncPending().catch(() => {});
    });
    return () => subscription.remove();
  }, [syncPending]));

  async function openNotification(notification: Notification) {
    const id = tradeIdFrom(notification);
    if (!id) return;
    if (guest) {
      const recovery = await readGuestTradeRecovery(apiOrigin, guest.session_id, id).catch(() => null);
      if (recovery || !session) {
        router.push(`/guest-transaction/${id}` as Href);
        return;
      }
    }
    router.push(`/transaction/${id}` as Href);
  }

  async function toggleSaved(notification: Notification) {
    setBusyId(notification.id);
    setMessage("");
    try {
      const result = await inbox.setSaved(notification, !notification.saved);
      if (result.failed) setMessage("Saved on this device. It will sync when the server is reachable.");
      else if (result.rejectedIds.includes(notification.id)) setMessage("The server didn’t accept this saved notification yet. It remains queued for retry.");
    } catch {
      setMessage("This device couldn’t securely save the notification.");
    } finally { setBusyId(""); }
  }

  async function markRead(notification: Notification) {
    setBusyId(notification.id);
    setMessage("");
    try { await inbox.markRead(notification); }
    catch (error) { setMessage(error instanceof Error ? error.message : "Couldn’t mark this notification as read."); }
    finally { setBusyId(""); }
  }

  async function linkGuestUpdates() {
    if (!session || !guest || linking) return;
    setLinking(true);
    setMessage("");
    try {
      await linkGuestSessionToAccount(session.accessToken, session.user.id);
      await inbox.refetch();
      setMessage("Guest checkout updates are linked to this account.");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : "Couldn’t link guest checkout updates. Retry when connected.");
    } finally { setLinking(false); }
  }

  const firstError = inbox.isError && !inbox.items.length;
  return (
    <Page title={`Notifications${inbox.unreadCount ? ` · ${inbox.unreadCount} unread` : ""}`} back>
      {sessionState === "restoring" || guestState === "restoring" || !inbox.cacheReady ? <StatePanel title="Loading inbox" message="One moment." />
        : guestState === "error" && !guest && !session ? <StatePanel title="Guest updates unavailable" message="Saved guest session details couldn’t be opened securely." action="Retry" onAction={() => void useGuestSessionStore.getState().restore()} />
        : !inbox.hasOwner ? <StatePanel title="Sign in or check out as a guest" message="Your checkout and payment updates will appear here." action="Sign in" onAction={() => router.push("/sign-in")} />
          : firstError ? <StatePanel title="Inbox couldn’t be loaded" message={inbox.error instanceof Error ? inbox.error.message : "Try again when you’re connected."} action="Retry" onAction={() => void inbox.refetch()} />
            : (
              <>
                {!!message && <Text accessibilityLiveRegion="polite" style={ui.muted}>{message}</Text>}
                {guestState === "error" && !guest ? <View style={ui.panel}>
                  <Text style={ui.body}>Saved guest updates aren’t available on this device yet.</Text>
                  <Button label="Retry guest session" onPress={() => void useGuestSessionStore.getState().restore()} />
                </View> : null}
                {session && guest && guest.linked_user_id !== session.user.id ? <View style={ui.panel}>
                  <Text style={ui.body}>Guest checkout updates haven’t been linked to this account yet.</Text>
                  <Button label={linking ? "Linking updates…" : "Link guest updates"} disabled={linking} onPress={() => void linkGuestUpdates()} />
                </View> : null}
                {inbox.isError && inbox.items.length ? <Text style={ui.muted}>Showing the protected inbox cache. Reconnect to refresh it.</Text> : null}
                {inbox.unreadCount > 0 ? <Button secondary label="Mark all as read" onPress={() => void inbox.markAllRead().catch((error) => setMessage(error instanceof Error ? error.message : "Couldn’t mark notifications as read."))} /> : null}
                {inbox.items.length === 0 ? <StatePanel title="You’re all caught up" message="Checkout and account updates will appear here." action="Refresh" onAction={() => void inbox.refetch()} /> : (
                  <View style={{ gap: 12 }}>
                    {inbox.items.map((notification) => (
                      <View key={notification.id} style={ui.panel}>
                        <Text style={ui.eyebrow}>{notification.kind.replace(/_/g, " ").toUpperCase()}{notification.read_at ? " · READ" : " · NEW"}</Text>
                        <Text style={ui.heading}>{notification.title}</Text>
                        <Text style={ui.body}>{notification.body}</Text>
                        <Text style={ui.muted}>{new Date(notification.created_at).toLocaleString()}</Text>
                        {tradeIdFrom(notification) ? <Button secondary label="View checkout" onPress={() => void openNotification(notification)} /> : null}
                        {!notification.read_at ? <Button secondary label={busyId === notification.id ? "Updating…" : "Mark as read"} disabled={busyId === notification.id} onPress={() => void markRead(notification)} /> : null}
                        <Button secondary label={busyId === notification.id ? "Saving…" : notification.saved ? "Remove saved" : "Save notification"} disabled={busyId === notification.id} onPress={() => void toggleSaved(notification)} />
                      </View>
                    ))}
                    {inbox.hasNextPage ? <Button secondary label={inbox.isFetchingNextPage ? "Loading…" : "Load more"} disabled={inbox.isFetchingNextPage} onPress={() => void inbox.fetchNextPage()} /> : null}
                    {inbox.isFetchNextPageError ? <Text style={ui.muted}>Couldn’t load more. Retry to continue.</Text> : null}
                  </View>
                )}
              </>
            )}
    </Page>
  );
}
