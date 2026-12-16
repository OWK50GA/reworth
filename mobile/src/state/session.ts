import { Platform } from "react-native";
import * as SecureStore from "expo-secure-store";
import { create } from "zustand";
import { ApiError, getMe, loginAccount, registerAccount, type User } from "../data/api";

const key = "reworth.session.v1";
type Session = { id: string; user: User; accessToken: string; expiresAt: number };
type SessionState = {
  status: "restoring" | "anonymous" | "authenticated" | "error";
  session: Session | null;
  error: string;
  restoreSession: () => Promise<void>;
  authenticate: (mode: "sign-in" | "register", email: string, password: string) => Promise<void>;
  signOut: () => Promise<void>;
  expireSession: (id: string) => Promise<void>;
};

let generation = 0;
let sessionCounter = 0;
let writes = Promise.resolve();
function serializeWrite(work: () => Promise<void>) {
  writes = writes.catch(() => {}).then(work);
  return writes;
}
function sessionId() { return `${Date.now()}-${++sessionCounter}`; }
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export const useSessionStore = create<SessionState>((set, get) => ({
  status: "restoring",
  session: null,
  error: "",
  async restoreSession() {
    const operation = ++generation;
    set({ status: "restoring", error: "" });
    if (Platform.OS === "web") {
      if (operation === generation) set({ status: "anonymous", session: null });
      return;
    }
    try {
      const raw = await SecureStore.getItemAsync(key);
      if (operation !== generation) return;
      if (!raw) {
        set({ status: "anonymous", session: null });
        return;
      }
      let saved: unknown;
      try { saved = JSON.parse(raw); } catch { saved = null; }
      if (!isRecord(saved) || saved.version !== 1 || typeof saved.accessToken !== "string" || typeof saved.expiresAt !== "number") {
        await serializeWrite(() => SecureStore.deleteItemAsync(key));
        if (operation === generation) set({ status: "anonymous", session: null, error: "Saved sign-in details were invalid. Please sign in again." });
        return;
      }
      if (saved.expiresAt <= Date.now()) {
        await serializeWrite(() => SecureStore.deleteItemAsync(key));
        if (operation === generation) set({ status: "anonymous", session: null, error: "Your session expired. Please sign in again." });
        return;
      }
      const user = await getMe(saved.accessToken);
      if (operation === generation) set({
        status: "authenticated", error: "",
        session: { id: sessionId(), user, accessToken: saved.accessToken, expiresAt: saved.expiresAt },
      });
    } catch (error) {
      if (operation !== generation) return;
      if (error instanceof ApiError && error.status === 401) {
        await serializeWrite(() => SecureStore.deleteItemAsync(key)).catch(() => {});
        set({ status: "anonymous", session: null, error: "Your session expired. Please sign in again." });
      } else {
        set({ status: "error", session: null, error: "Your saved session couldn’t be checked. Check your connection and retry, or sign in again." });
      }
    }
  },
  async authenticate(mode, email, password) {
    const operation = ++generation;
    set({ status: "restoring", error: "" });
    try {
      const result = mode === "register"
        ? await registerAccount(email, password)
        : await loginAccount(email, password);
      if (operation !== generation) return;
      const expiresAt = Date.now() + result.expires_in * 1000;
      if (Platform.OS !== "web") {
        try {
          await serializeWrite(async () => {
            if (operation === generation) await SecureStore.setItemAsync(key, JSON.stringify({ version: 1, accessToken: result.access_token, expiresAt }));
          });
        } catch {
          if (operation === generation) set({ error: "You’re signed in, but this device couldn’t save your session. You may need to sign in again after closing the app." });
        }
      }
      if (operation === generation) set({
        status: "authenticated",
        session: { id: sessionId(), user: result.user, accessToken: result.access_token, expiresAt },
      });
    } catch (error) {
      if (operation === generation) set({ status: "anonymous", session: null, error: error instanceof Error ? error.message : "Could not sign in. Try again." });
      throw error;
    }
  },
  async signOut() {
    ++generation;
    set({ status: "anonymous", session: null, error: "" });
    if (Platform.OS !== "web") {
      try { await serializeWrite(() => SecureStore.deleteItemAsync(key)); }
      catch { set({ error: "You’re signed out, but this device couldn’t clear the saved session." }); }
    }
  },
  async expireSession(id) {
    if (get().session?.id !== id) return;
    ++generation;
    set({ status: "anonymous", session: null, error: "Your session expired. Please sign in again." });
    if (Platform.OS !== "web") await serializeWrite(() => SecureStore.deleteItemAsync(key)).catch(() => {});
  },
}));
