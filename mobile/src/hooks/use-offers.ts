import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { getOffer, isOfferId, listOffers } from "../data/api";

export const offersQueryKey = ["offers"] as const;

export function useOffers() {
  return useInfiniteQuery({
    queryKey: offersQueryKey,
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam, signal }) => listOffers(pageParam, signal),
    getNextPageParam: (lastPage) => lastPage.next_cursor ?? undefined,
  });
}

export function useOffer(id: string | undefined) {
  return useQuery({
    queryKey: ["offer", id],
    enabled: Boolean(id && isOfferId(id)),
    queryFn: ({ signal }) => {
      if (!id) throw new Error("Offer ID is required.");
      return getOffer(id, signal);
    },
  });
}
