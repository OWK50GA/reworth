import { Platform } from "react-native";
import * as SecureStore from "expo-secure-store";
import { create } from "zustand";
import { ApiError, createGuestSession as requestGuestSession, linkGuestSession, type GuestSession } from "../data/api";

const key = "reworth.guest-session.v1";
export type StoredGuestSession = GuestSession & { version: 1; linked_user_id?: string };
type GuestSessionState = {
  status: "restoring" | "ready" | "error";
  session: StoredGuestSession | null;
  error: string;
  restore: () => Promise<void>;
  create: () => Promise<StoredGuestSession>;
  link: (token: string, userId: string) => Promise<void>;
};

function parseStored(value: unknown): StoredGuestSession | null {
  if (typeof value !== "object" || value === null) return null;
  const data = value as Partial<StoredGuestSession>;
  if (data.version !== 1 || typeof data.session_id !== "string" || typeof data.guest_session !== "string" ||
    !data.guest_session || typeof data.expires_at !== "string" || !Number.isFinite(Date.parse(data.expires_at)) ||
    data.linked_user_id !== undefined && typeof data.linked_user_id !== "string") return null;
  return { version: 1, session_id: data.session_id, guest_session: data.guest_session, expires_at: data.expires_at, linked_user_id: data.linked_user_id };
}

export const useGuestSessionStore = create<GuestSessionState>((set, get) => ({
  status: "restoring",
  session: null,
  error: "",
  async restore() {
    if (Platform.OS === "web") { set({ status: "ready", session: null, error: "" }); return; }
    try {
      const raw = await SecureStore.getItemAsync(key);
      if (!raw) { set({ status: "ready", session: null, error: "" }); return; }
      let saved: unknown;
      try { saved = JSON.parse(raw); } catch { saved = null; }
      const session = parseStored(saved);
      if (!session) {
        await SecureStore.deleteItemAsync(key);
        set({ status: "ready", session: null, error: "" });
        return;
      }
      set({ status: "ready", session, error: "" });
    } catch {
      set({ status: "error", session: null, error: "Saved guest checkout details couldn’t be opened securely." });
    }
  },
  async create() {
    const current = get().session;
    if (current) return current;
    if (Platform.OS === "web") throw new ApiError("Guest checkout is available in the mobile app. Sign in to continue on web.");
    const created = await requestGuestSession();
    const session: StoredGuestSession = { ...created, version: 1 };
    try { await SecureStore.setItemAsync(key, JSON.stringify(session)); }
    catch { throw new ApiError("This device couldn’t securely save a guest session. Checkout wasn’t started."); }
    set({ status: "ready", session, error: "" });
    return session;
  },
  async link(token, userId) {
    const current = get().session;
    if (!current || current.linked_user_id === userId) return;
    await linkGuestSession(token, current.guest_session);
    const linked = { ...current, linked_user_id: userId };
    await SecureStore.setItemAsync(key, JSON.stringify(linked));
    set({ status: "ready", session: linked, error: "" });
  },
}));
