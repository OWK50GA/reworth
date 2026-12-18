import { useEffect } from "react";
import { AppState } from "react-native";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ApiError,
  createMerchantOffer,
  createSavedSearch,
  deleteSavedSearch,
  getOwnedPass,
  getOnboarding,
  getPreferences,
  getSavedSearches,
  saveOnboarding,
  savePreferences,
  updateSavedSearch,
  listOwnedPasses,
  publishOffer,
  redeemPass,
  cancelTrade,
  createTrade,
  getTrade,
  type OnboardingStatus,
  type PublishOfferInput,
  type CreateTradeInput,
  type CreateMerchantOfferInput,
  type Preferences,
  type SavedSearchInput,
} from "../data/api";
import { queryClient } from "../query-client";
import { useSessionStore } from "../state/session";

export const accountKey = (id: string, section: string) => ["account", id, section] as const;
async function accountRequest<T>(id: string, work: (token: string) => Promise<T>, expire = true): Promise<T> {
  const store = useSessionStore.getState();
  const session = store.session;
  if (!session || session.id !== id) throw new Error("This account session is no longer active.");
  try {
    const result = await work(session.accessToken);
    if (useSessionStore.getState().session?.id !== id) throw new Error("This account session is no longer active.");
    return result;
  } catch (error) {
    if (expire && error instanceof ApiError && error.status === 401) await store.expireSession(id);
    throw error;
  }
}

export function useOnboarding() {
  const session = useSessionStore((state) => state.session);
  return useQuery({
    queryKey: accountKey(session?.id ?? "", "onboarding"),
    enabled: Boolean(session),
    queryFn: ({ signal }) => accountRequest(session!.id, (token) => getOnboarding(token, signal)),
  });
}
export function useSaveOnboarding() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (status: OnboardingStatus) => {
      if (!session) throw new Error("Sign in to save onboarding progress.");
      return accountRequest(session.id, (token) => saveOnboarding(token, 1, status));
    },
    onSuccess: (value) => {
      if (session) client.setQueryData(accountKey(session.id, "onboarding"), value);
    },
  });
}
export function usePreferences() {
  const session = useSessionStore((state) => state.session);
  return useQuery({
    queryKey: accountKey(session?.id ?? "", "preferences"),
    enabled: Boolean(session),
    queryFn: ({ signal }) => accountRequest(session!.id, (token) => getPreferences(token, signal)),
  });
}
export function useSavePreferences() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (preferences: Preferences) => {
      if (!session) throw new Error("Sign in to save preferences.");
      return accountRequest(session.id, (token) => savePreferences(token, preferences));
    },
    onSuccess: (value) => {
      if (session) client.setQueryData(accountKey(session.id, "preferences"), value);
    },
  });
}
export function useSavedSearches() {
  const session = useSessionStore((state) => state.session);
  return useQuery({
    queryKey: accountKey(session?.id ?? "", "saved-searches"),
    enabled: Boolean(session),
    queryFn: ({ signal }) => accountRequest(session!.id, (token) => getSavedSearches(token, signal)),
  });
}
export function useOwnedPasses() {
  const session = useSessionStore((state) => state.session);
  return useInfiniteQuery({
    queryKey: accountKey(session?.id ?? "", "passes"),
    enabled: Boolean(session),
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam, signal }) => accountRequest(session!.id, (token) => listOwnedPasses({ token }, pageParam, signal)),
    getNextPageParam: (page) => page.next_cursor ?? undefined,
  });
}
export function useOwnedPass(id: string | undefined, enabled = true) {
  const session = useSessionStore((state) => state.session);
  return useQuery({
    queryKey: accountKey(session?.id ?? "", `pass:${id ?? ""}`),
    enabled: Boolean(session && id && enabled),
    queryFn: ({ signal }) => accountRequest(session!.id, (token) => getOwnedPass({ token }, id!, signal)),
  });
}
export function usePublishOffer() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ key, input }: { key: string; input: PublishOfferInput }) => {
      if (!session) throw new Error("Sign in to publish this Pass.");
      return accountRequest(session.id, (token) => publishOffer(token, key, input));
    },
    onSuccess: (_offer, { input }) => {
      if (session) {
        void client.invalidateQueries({ queryKey: accountKey(session.id, "passes") });
        void client.invalidateQueries({ queryKey: accountKey(session.id, `pass:${input.entitlement_id}`) });
      }
      void client.invalidateQueries({ queryKey: ["offers"] });
    },
  });
}
export function useCreateMerchantOffer() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ key, input }: { key: string; input: CreateMerchantOfferInput }) => {
      if (!session) throw new Error("Sign in to create an Offer.");
      return accountRequest(session.id, (token) => createMerchantOffer(token, key, input));
    },
    onSuccess: (offer) => {
      if (session) {
        void client.invalidateQueries({ queryKey: accountKey(session.id, "passes") });
        void client.invalidateQueries({ queryKey: accountKey(session.id, `pass:${offer.entitlement_id}`) });
      }
      void client.invalidateQueries({ queryKey: ["offers"] });
    },
  });
}
export function useRedeemPass() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => {
      if (!session) throw new Error("Sign in to redeem this Pass.");
      return accountRequest(session.id, (token) => redeemPass({ token }, id));
    },
    onSuccess: (pass) => {
      if (session) {
        client.setQueryData(accountKey(session.id, `pass:${pass.id}`), pass);
        void client.invalidateQueries({ queryKey: accountKey(session.id, "passes") });
      }
    },
  });
}
export function useTrade(id: string | undefined, enabled = true, poll = false) {
  const session = useSessionStore((state) => state.session);
  return useQuery({
    queryKey: accountKey(session?.id ?? "", `trade:${id ?? ""}`),
    enabled: Boolean(session && id && enabled),
    queryFn: ({ signal }) => accountRequest(session!.id, (token) => getTrade({ token }, id!, signal)),
    refetchInterval: (query) => {
      const status = query.state.data?.status;
      if (!poll || !status || status === "completed" || status === "cancelled") return false;
      return query.state.error ? 10_000 : 3_000;
    },
  });
}
export function useCreateTrade() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ key, input }: { key: string; input: CreateTradeInput }) => {
      if (!session) throw new Error("Sign in to check out.");
      return accountRequest(session.id, (token) => createTrade({ token }, key, input));
    },
    onSuccess: (trade) => {
      if (session) client.setQueryData(accountKey(session.id, `trade:${trade.id}`), trade);
      void client.invalidateQueries({ queryKey: ["offers"] });
    },
  });
}
export function useCancelTrade() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => {
      if (!session) throw new Error("Sign in to cancel checkout.");
      return accountRequest(session.id, (token) => cancelTrade({ token }, id));
    },
    onSuccess: (trade) => {
      if (session) client.setQueryData(accountKey(session.id, `trade:${trade.id}`), trade);
      void client.invalidateQueries({ queryKey: ["offers"] });
    },
  });
}
export function useSaveSearch(editId?: string) {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (input: SavedSearchInput) => {
      if (!session) throw new Error("Sign in to save searches.");
      return accountRequest(session.id, (token) => editId
        ? updateSavedSearch(token, editId, input)
        : createSavedSearch(token, input));
    },
    onSuccess: () => session && client.invalidateQueries({ queryKey: accountKey(session.id, "saved-searches") }),
    onError: (error) => {
      if (session && (!(error instanceof ApiError) || error.status === undefined)) {
        void client.invalidateQueries({ queryKey: accountKey(session.id, "saved-searches") });
      }
    },
  });
}
export function useDeleteSearch() {
  const session = useSessionStore((state) => state.session);
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => {
      if (!session) throw new Error("Sign in to delete searches.");
      return accountRequest(session.id, (token) => deleteSavedSearch(token, id));
    },
    onSuccess: () => session && client.invalidateQueries({ queryKey: accountKey(session.id, "saved-searches") }),
  });
}

export function SessionRuntime() {
  const status = useSessionStore((state) => state.status);
  const session = useSessionStore((state) => state.session);
  const restore = useSessionStore((state) => state.restoreSession);
  const expire = useSessionStore((state) => state.expireSession);
  useEffect(() => {
    void restore();
    let previousId = useSessionStore.getState().session?.id;
    const unsubscribe = useSessionStore.subscribe((current) => {
      const nextId = current.session?.id;
      if (nextId === previousId) return;
      const oldId = previousId;
      previousId = nextId;
      if (!oldId) return;
      void queryClient.cancelQueries({ queryKey: ["account", oldId] }).finally(() => {
        queryClient.removeQueries({ queryKey: ["account", oldId] });
      });
    });
    return unsubscribe;
  }, [restore]);
  useEffect(() => {
    if (!session) return;
    const timer = setTimeout(() => void expire(session.id), Math.max(0, session.expiresAt - Date.now()));
    const appState = AppState.addEventListener("change", (next) => {
      const current = useSessionStore.getState().session;
      if (next === "active" && current && current.expiresAt <= Date.now()) void expire(current.id);
    });
    return () => { clearTimeout(timer); appState.remove(); };
  }, [session, expire]);
  useEffect(() => {
    if (status === "error") return;
    const interval = setInterval(() => {
      const current = useSessionStore.getState();
      if (current.status === "authenticated" && current.session && current.session.expiresAt <= Date.now()) void current.expireSession(current.session.id);
    }, 30_000);
    return () => clearInterval(interval);
  }, [status]);
  return null;
}
