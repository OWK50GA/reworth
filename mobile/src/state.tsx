import {
  createContext,
  useContext,
  useState,
  useEffect,
  useCallback,
  type ReactNode,
} from "react";
import AsyncStorage from "@react-native-async-storage/async-storage";
import { transact, releaseExpired, seedDemo, type Command } from "./data/demo";
import { accountStore, type Snapshot, type Profile } from "./data/storage";
type Outcome = Extract<Command, { type: "purchase" }>["outcome"];
const Context = createContext<{
  snapshot: Snapshot | null;
  loadError: boolean;
  reload: () => void;
  execute: (c: Command, id?: string) => Promise<string>;
  reset: () => Promise<void>;
  updateProfile: (change: (profile: Profile) => Profile) => Promise<void>;
  outcome: Outcome;
  setOutcome: (v: Outcome) => void;
} | null>(null);
export function DemoProvider({ children }: { children: ReactNode }) {
  const [snapshot, publish] = useState<Snapshot | null>(null);
  const [store] = useState(() => accountStore(AsyncStorage, publish));
  const [loadError, fail] = useState(false);
  const [outcome, setOutcome] = useState<Outcome>("success");
  const reload = useCallback(() => {
    store
      .load()
      .then(() => fail(false))
      .catch(() => fail(true));
  }, [store]);
  useEffect(reload, [reload]);
  const sales = snapshot?.state.sales;
  useEffect(() => {
    if (!sales?.some((s) => s.status === "active") || loadError) return;
    const timer = setInterval(() => {
      if (sales.some((s) => s.status === "active" && s.expiresAt <= Date.now()))
        store
          .update((s) => {
            const state = releaseExpired(s.state, Date.now());
            return state === s.state ? s : { ...s, state };
          })
          .catch(() => fail(true));
    }, 1000);
    return () => clearInterval(timer);
  }, [sales, store, loadError]);
  async function execute(
    c: Command,
    id = `rw-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`,
  ) {
    await store.update((s) => {
      const state = transact(releaseExpired(s.state, Date.now()), c, id);
      return state === s.state ? s : { ...s, state };
    });
    return id;
  }
  return (
    <Context.Provider
      value={{
        snapshot,
        loadError,
        reload,
        execute,
        outcome,
        setOutcome,
        updateProfile: (change) =>
          store.update((s) => ({ ...s, profile: change(s.profile) })),
        reset: () => store.update((s) => ({ ...s, state: seedDemo() })),
      }}
    >
      {children}
    </Context.Provider>
  );
}
export function useAccount() {
  const value = useContext(Context);
  if (!value) throw new Error("Missing account provider");
  return value;
}
export function useDemo() {
  const value = useAccount();
  if (!value.snapshot) throw new Error("Account is loading");
  return { ...value, ...value.snapshot };
}
