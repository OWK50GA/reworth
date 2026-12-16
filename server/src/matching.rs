//! Shared Offer ranking for discovery and availability alerts.
//!
//! This module deliberately has no SQL, HTTP, notification-provider, or
//! embedding dependency. Callers provide the current Offer facts and saved
//! search definitions, then choose a discovery or alert threshold.
use crate::preferences::SavedSearch;
use chrono::{DateTime, Utc};
use uuid::Uuid;

pub const DISCOVERY_THRESHOLD: u16 = 40;
pub const ALERT_THRESHOLD: u16 = 75;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferFacts {
    pub listing_id: Uuid,
    pub seller_id: Uuid,
    pub city: Option<String>,
    pub currency: Option<String>,
    pub categories: Vec<String>,
    pub merchant_id: Option<Uuid>,
    pub amount_shannons: u64,
    pub available: bool,
    pub expires_at: DateTime<Utc>,
    pub redemption_start_at: Option<DateTime<Utc>>,
    pub redemption_end_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Discovery,
    Alert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedOffer {
    pub listing_id: Uuid,
    pub score: u16,
    pub kind: MatchKind,
}

/// Score an Offer from 0 to 100. Criteria absent from a search are excluded
/// from the denominator, so adding a preference does not unfairly penalize
/// otherwise matching Offers. The score is explainable and deterministic.
pub fn score(
    search: &SavedSearch,
    offer: &OfferFacts,
    user_id: Uuid,
    now: DateTime<Utc>,
) -> Option<u16> {
    if !search.enabled || offer.seller_id == user_id || !offer.available || offer.expires_at <= now
    {
        return None;
    }
    if search.availability_only && !offer.available {
        return None;
    }
    if search
        .currency
        .as_ref()
        .is_some_and(|currency| offer.currency.as_ref() != Some(currency))
    {
        return None;
    }

    let mut earned = 0u32;
    let mut possible = 0u32;
    if !search.merchant_ids.is_empty() {
        possible += 40;
        if offer
            .merchant_id
            .is_some_and(|merchant| search.merchant_ids.contains(&merchant))
        {
            earned += 40;
        }
    }
    if !search.categories.is_empty() {
        possible += 25;
        if search.categories.iter().any(|wanted| {
            offer
                .categories
                .iter()
                .any(|actual| actual.eq_ignore_ascii_case(wanted))
        }) {
            earned += 25;
        }
    }
    if search.city.is_some() {
        possible += 20;
        if search
            .city
            .as_ref()
            .zip(offer.city.as_ref())
            .is_some_and(|(wanted, actual)| wanted.eq_ignore_ascii_case(actual))
        {
            earned += 20;
        }
    }
    if search.minimum_price.is_some() || search.maximum_price.is_some() {
        possible += 15;
        earned += price_score(
            search.minimum_price.as_deref(),
            search.maximum_price.as_deref(),
            offer.amount_shannons,
        );
    }
    if let Some(wanted) = search
        .intended_redemption_at
        .as_deref()
        .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
        .map(|v| v.with_timezone(&Utc))
    {
        possible += 20;
        let distance = match (offer.redemption_start_at, offer.redemption_end_at) {
            (Some(start), Some(end)) if wanted >= start && wanted <= end => {
                Some(chrono::Duration::zero())
            }
            (Some(start), Some(_end)) if wanted < start => Some(start - wanted),
            (Some(_), Some(end)) => Some(wanted - end),
            (Some(start), None) if wanted < start => Some(start - wanted),
            (Some(_), None) => Some(chrono::Duration::zero()),
            (None, Some(end)) if wanted > end => Some(wanted - end),
            (None, Some(_)) => Some(chrono::Duration::zero()),
            (None, None) => None,
        };
        if let Some(distance) = distance {
            earned += redemption_credit(distance);
        }
    }
    if possible == 0 {
        // Currency and availability are guards rather than weighted signals.
        // A valid filter-only search therefore ranks every surviving Offer at
        // the neutral baseline.
        return Some(100);
    }
    Some(((earned * 100) / possible) as u16)
}

fn redemption_credit(distance: chrono::Duration) -> u32 {
    if distance.is_zero() {
        20
    } else if distance <= chrono::Duration::days(3) {
        15
    } else if distance <= chrono::Duration::days(7) {
        10
    } else if distance <= chrono::Duration::days(14) {
        5
    } else {
        0
    }
}

fn price_score(minimum: Option<&str>, maximum: Option<&str>, amount: u64) -> u32 {
    let min = minimum.and_then(|value| value.parse::<u64>().ok());
    let max = maximum.and_then(|value| value.parse::<u64>().ok());
    let fraction = match (min, max) {
        (Some(low), Some(high)) if amount >= low && amount <= high => 1.0,
        (Some(low), None) if amount >= low => 1.0,
        (None, Some(high)) if amount <= high => 1.0,
        (Some(low), _) if amount < low && low > 0 => amount as f64 / low as f64,
        (_, Some(high)) if amount > high && amount > 0 => high as f64 / amount as f64,
        (Some(_), _) | (_, Some(_)) | (None, None) => 0.0,
    };
    (15.0 * fraction.clamp(0.0, 1.0)).round() as u32
}

pub fn rank(
    search: &SavedSearch,
    offers: impl IntoIterator<Item = OfferFacts>,
    user_id: Uuid,
    now: DateTime<Utc>,
    threshold: u16,
    limit: usize,
    kind: MatchKind,
) -> Vec<RankedOffer> {
    let mut ranked: Vec<_> = offers
        .into_iter()
        .filter_map(|offer| {
            score(search, &offer, user_id, now).map(|value| RankedOffer {
                listing_id: offer.listing_id,
                score: value,
                kind,
            })
        })
        .filter(|offer| offer.score >= threshold)
        .collect();
    ranked.sort_unstable_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.listing_id.cmp(&right.listing_id))
    });
    ranked.truncate(limit);
    ranked
}

pub fn discovery(
    search: &SavedSearch,
    offers: impl IntoIterator<Item = OfferFacts>,
    user_id: Uuid,
    now: DateTime<Utc>,
    limit: usize,
) -> Vec<RankedOffer> {
    rank(
        search,
        offers,
        user_id,
        now,
        DISCOVERY_THRESHOLD,
        limit,
        MatchKind::Discovery,
    )
}
pub fn alerts(
    search: &SavedSearch,
    offers: impl IntoIterator<Item = OfferFacts>,
    user_id: Uuid,
    now: DateTime<Utc>,
    limit: usize,
) -> Vec<RankedOffer> {
    rank(
        search,
        offers,
        user_id,
        now,
        ALERT_THRESHOLD,
        limit,
        MatchKind::Alert,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn search() -> SavedSearch {
        SavedSearch {
            id: Uuid::new_v4(),
            name: Some("fitness".into()),
            city: Some("Lagos".into()),
            currency: Some("NGN".into()),
            categories: vec!["fitness".into()],
            merchant_ids: vec![Uuid::from_u128(7)],
            minimum_price: Some("100".into()),
            maximum_price: Some("500".into()),
            intended_redemption_at: None,
            availability_only: true,
            enabled: true,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }
    fn offer() -> OfferFacts {
        OfferFacts {
            listing_id: Uuid::from_u128(1),
            seller_id: Uuid::from_u128(2),
            city: Some("Lagos".into()),
            currency: Some("NGN".into()),
            categories: vec!["Fitness".into()],
            merchant_id: Some(Uuid::from_u128(7)),
            amount_shannons: 300,
            available: true,
            expires_at: Utc::now() + chrono::Duration::hours(1),
            redemption_start_at: None,
            redemption_end_at: None,
        }
    }
    #[test]
    fn exact_match_is_high_for_alerts() {
        let now = Utc::now();
        let result = score(&search(), &offer(), Uuid::from_u128(3), now).unwrap();
        assert_eq!(result, 100);
        assert_eq!(
            alerts(&search(), vec![offer()], Uuid::from_u128(3), now, 10).len(),
            1
        );
    }
    #[test]
    fn partial_match_is_discovery_only() {
        let mut value = offer();
        value.city = Some("Abuja".into());
        value.merchant_id = None;
        let now = Utc::now();
        assert_eq!(score(&search(), &value, Uuid::from_u128(3), now), Some(40));
        assert_eq!(
            discovery(&search(), vec![value.clone()], Uuid::from_u128(3), now, 10).len(),
            1
        );
        assert!(alerts(&search(), vec![value], Uuid::from_u128(3), now, 10).is_empty());
    }
    #[test]
    fn unsafe_offers_are_never_ranked() {
        let mut value = offer();
        value.seller_id = Uuid::from_u128(3);
        assert!(score(&search(), &value, Uuid::from_u128(3), Utc::now()).is_none());
        value.seller_id = Uuid::from_u128(4);
        value.available = false;
        assert!(score(&search(), &value, Uuid::from_u128(3), Utc::now()).is_none());
    }
    #[test]
    fn ranking_is_capped_and_descending() {
        let now = Utc::now();
        let mut weaker = offer();
        weaker.merchant_id = None;
        weaker.listing_id = Uuid::from_u128(2);
        let ranked = discovery(&search(), vec![weaker, offer()], Uuid::from_u128(3), now, 1);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].listing_id, Uuid::from_u128(1));
    }
    #[test]
    fn single_price_bounds_are_full_credit_in_range() {
        let mut minimum = search();
        minimum.maximum_price = None;
        let mut maximum = search();
        maximum.minimum_price = None;
        let now = Utc::now();
        assert_eq!(
            score(&minimum, &offer(), Uuid::from_u128(3), now),
            Some(100)
        );
        assert_eq!(
            score(&maximum, &offer(), Uuid::from_u128(3), now),
            Some(100)
        );
    }
    #[test]
    fn filter_only_searches_use_a_baseline_score() {
        let mut filter = search();
        filter.city = None;
        filter.categories.clear();
        filter.merchant_ids.clear();
        filter.minimum_price = None;
        filter.maximum_price = None;
        let now = Utc::now();
        assert_eq!(score(&filter, &offer(), Uuid::from_u128(3), now), Some(100));
        assert_eq!(
            discovery(&filter, vec![offer()], Uuid::from_u128(3), now, 10).len(),
            1
        );
        assert_eq!(
            alerts(&filter, vec![offer()], Uuid::from_u128(3), now, 10).len(),
            1
        );
    }
    #[test]
    fn redemption_date_uses_fractional_day_boundaries_on_both_sides() {
        let base = Utc::now();
        let mut wanted = search();
        wanted.city = None;
        wanted.currency = None;
        wanted.categories.clear();
        wanted.merchant_ids.clear();
        wanted.minimum_price = None;
        wanted.maximum_price = None;
        wanted.intended_redemption_at = Some(base.to_rfc3339());
        let mut value = offer();
        value.city = None;
        value.currency = None;
        value.categories.clear();
        value.merchant_id = None;
        value.redemption_start_at = Some(base - chrono::Duration::hours(1));
        value.redemption_end_at = Some(
            (base + chrono::Duration::hours(1))
                .to_rfc3339()
                .parse()
                .ok()
                .unwrap(),
        );
        assert_eq!(score(&wanted, &value, Uuid::from_u128(3), base), Some(100));
        wanted.intended_redemption_at = Some(
            (base
                - chrono::Duration::days(3)
                - chrono::Duration::hours(1)
                - chrono::Duration::seconds(1))
            .to_rfc3339(),
        );
        assert_eq!(score(&wanted, &value, Uuid::from_u128(3), base), Some(50));
        wanted.intended_redemption_at =
            Some((base + chrono::Duration::days(3) + chrono::Duration::seconds(1)).to_rfc3339());
        assert_eq!(score(&wanted, &value, Uuid::from_u128(3), base), Some(75));
        wanted.intended_redemption_at =
            Some((base + chrono::Duration::days(14) + chrono::Duration::hours(1)).to_rfc3339());
        assert_eq!(score(&wanted, &value, Uuid::from_u128(3), base), Some(25));
        wanted.intended_redemption_at = Some(
            (base
                + chrono::Duration::days(14)
                + chrono::Duration::hours(1)
                + chrono::Duration::seconds(1))
            .to_rfc3339(),
        );
        assert_eq!(score(&wanted, &value, Uuid::from_u128(3), base), Some(0));
    }
}
