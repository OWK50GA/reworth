import { useEffect, useState } from "react";
import { type DemoState, type Listing, getListings } from "../data/marketplace";
export function useMarketplace(demo: DemoState) {
  const [listings, setListings] = useState<Listing[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;

    getListings(demo)
      .then((data) => {
        if (active) setListings(data);
      })
      .catch((e: Error) => {
        if (active) setError(e.message);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [demo, attempt]);
  return {
    listings,
    loading,
    error,
    retry: () => {
      setLoading(true);
      setError("");
      setAttempt((n) => n + 1);
    },
  };
}
export function useNow() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return now;
}
