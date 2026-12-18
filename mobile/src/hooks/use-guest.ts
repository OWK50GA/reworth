import { useEffect } from "react";
import { AppState } from "react-native";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { cancelTrade, createTrade, getOwnedPass, getTrade, listOwnedPasses, redeemPass, type CreateTradeInput } from "../data/api";
import { useGuestSessionStore } from "../state/guest-session";
import { useSessionStore } from "../state/session";
import { queryClient } from "../query-client";
import { transferNotificationCache } from "../data/notification-cache";

export const guestKey = (sessionId: string, section: string) => ["guest", sessionId, section] as const;
export function useGuestPasses(enabled = true) {
  const guest = useGuestSessionStore((state) => state.session);
  return useInfiniteQuery({
    queryKey: guestKey(guest?.session_id ?? "", "passes"),
    enabled: Boolean(guest && enabled),
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam, signal }) => listOwnedPasses({ guestSession: guest!.guest_session }, pageParam, signal),
    getNextPageParam: (page) => page.next_cursor ?? undefined,
  });
}
export function useGuestPass(id: string | undefined, enabled = true) {
  const guest = useGuestSessionStore((state) => state.session);
  return useQuery({
    queryKey: guestKey(guest?.session_id ?? "", `pass:${id ?? ""}`),
    enabled: Boolean(guest && id && enabled),
    queryFn: ({ signal }) => getOwnedPass({ guestSession: guest!.guest_session }, id!, signal),
  });
}
export function useGuestRedeemPass() {
  const guest = useGuestSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => {
      if (!guest) throw new Error("Guest session is unavailable.");
      return redeemPass({ guestSession: guest.guest_session }, id);
    },
    onSuccess: (pass) => {
      if (!guest) return;
      client.setQueryData(guestKey(guest.session_id, `pass:${pass.id}`), pass);
      void client.invalidateQueries({ queryKey: guestKey(guest.session_id, "passes") });
    },
  });
}
export function useGuestTrade(id: string | undefined, enabled = true, poll = false) {
  const guest = useGuestSessionStore((state) => state.session);
  return useQuery({
    queryKey: guestKey(guest?.session_id ?? "", `trade:${id ?? ""}`),
    enabled: Boolean(guest && id && enabled),
    queryFn: ({ signal }) => getTrade({ guestSession: guest!.guest_session }, id!, signal),
    refetchInterval: (query) => {
      const status = query.state.data?.status;
      if (!poll || !status || status === "completed" || status === "cancelled") return false;
      return query.state.error ? 10_000 : 3_000;
    },
  });
}
export function useCreateGuestTrade() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ key, input, guestSession, guestSessionId: _guestSessionId }: { key: string; input: CreateTradeInput; guestSession: string; guestSessionId: string }) => {
      return createTrade({ guestSession }, key, input);
    },
    onSuccess: (trade, variables) => {
      client.setQueryData(guestKey(variables.guestSessionId, `trade:${trade.id}`), trade);
      void client.invalidateQueries({ queryKey: ["offers"] });
    },
  });
}
export function useCancelGuestTrade() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, guestSession, guestSessionId: _guestSessionId }: { id: string; guestSession: string; guestSessionId: string }) => {
      return cancelTrade({ guestSession }, id);
    },
    onSuccess: (trade, variables) => {
      client.setQueryData(guestKey(variables.guestSessionId, `trade:${trade.id}`), trade);
      void client.invalidateQueries({ queryKey: ["offers"] });
    },
  });
}

export async function linkGuestSessionToAccount(token: string, userId: string) {
  const before = useGuestSessionStore.getState().session;
  if (!before) return;
  await useGuestSessionStore.getState().link(token, userId);
  const linked = useGuestSessionStore.getState().session;
  if (linked?.session_id === before.session_id) {
    await transferNotificationCache(`guest:${linked.session_id}`, `account:${userId}`).catch(() => {});
  }
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: ["notifications"] }),
    queryClient.invalidateQueries({ queryKey: ["account"] }),
  ]);
}

export function GuestSessionRuntime() {
  const status = useGuestSessionStore((state) => state.status);
  const guest = useGuestSessionStore((state) => state.session);
  const restoreGuest = useGuestSessionStore((state) => state.restore);
  const account = useSessionStore((state) => state.session);
  const accountStatus = useSessionStore((state) => state.status);
  useEffect(() => { if (status === "restoring") void restoreGuest(); }, [status, restoreGuest]);
  useEffect(() => {
    if (status !== "ready" || !guest || !account || accountStatus !== "authenticated" || guest.linked_user_id === account.user.id) return;
    void linkGuestSessionToAccount(account.accessToken, account.user.id).catch(() => {});
  }, [status, guest, account, accountStatus]);
  useEffect(() => {
    const subscription = AppState.addEventListener("change", (next) => {
      const state = useGuestSessionStore.getState();
      const current = useSessionStore.getState().session;
      if (next === "active" && state.session && current && state.session.linked_user_id !== current.user.id) {
        void linkGuestSessionToAccount(current.accessToken, current.user.id).catch(() => {});
      }
    });
    return () => subscription.remove();
  }, []);
  return null;
}
