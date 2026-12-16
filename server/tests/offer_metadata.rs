//! PostgreSQL integration coverage for migration 0009 and Offer metadata.
//! Run with TEST_DATABASE_URL pointing at a disposable PostgreSQL database.
use chrono::{DateTime, Duration, Utc};
use server::{
    adapters::{
        postgres_offer_metadata::PostgresOfferMetadataStore,
        postgres_preferences::PostgresPreferencesStore,
    },
    domain::EntitlementId,
    matching::score,
    offer::{OfferMetadata, OfferMetadataStore},
    preferences::{PreferencesStore, SavedSearchInput},
    trade::Listing,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct Database {
    pool: PgPool,
    admin: PgPool,
    schema: String,
}
impl Database {
    async fn new() -> Self {
        let url = std::env::var("TEST_DATABASE_URL")
            .expect("set TEST_DATABASE_URL to a disposable PostgreSQL database");
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("offer_metadata_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search_path = format!("SET search_path TO {schema}");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .after_connect(move |connection, _| {
                let statement = search_path.clone();
                Box::pin(async move {
                    sqlx::query(&statement).execute(connection).await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        sqlx::migrate!("src/db/migrations")
            .run(&pool)
            .await
            .unwrap();
        sqlx::migrate!("src/db/migrations")
            .run(&pool)
            .await
            .unwrap();
        Self {
            pool,
            admin,
            schema,
        }
    }
    async fn finish(self) {
        self.pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {} CASCADE", self.schema))
            .execute(&self.admin)
            .await
            .unwrap();
        self.admin.close().await;
    }
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn metadata_versions_persist_and_drive_redemption_date_matching() {
    let db = Database::new().await;
    let seller = Uuid::new_v4();
    let listing_id = Uuid::new_v4();
    let entitlement_id = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,email,password_hash) VALUES ($1,$2,$3)")
        .bind(seller)
        .bind("metadata@example.com")
        .bind("test-hash")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO entitlements (id,owner_id,status) VALUES ($1,$2,'available')")
        .bind(entitlement_id)
        .bind(seller)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO listings (id,entitlement_id,seller_id,amount_shannons,expires_at,status) VALUES ($1,$2,$3,$4,$5,'active')").bind(listing_id).bind(entitlement_id).bind(seller).bind(1_000_000_i64).bind(Utc::now()+Duration::hours(2)).execute(&db.pool).await.unwrap();

    let store = PostgresOfferMetadataStore::new(db.pool.clone());
    let now: DateTime<Utc> = DateTime::parse_from_rfc3339("2027-01-15T10:00:00.123456Z")
        .unwrap()
        .with_timezone(&Utc);
    let first = OfferMetadata {
        listing_id,
        version: 1,
        title: Some("Gym pass".into()),
        description: Some("Seven sessions".into()),
        merchant_id: None,
        merchant: None,
        city: Some("Lagos".into()),
        currency: Some("NGN".into()),
        categories: vec!["fitness".into()],
        redemption: Some("Present the Pass at reception".into()),
        restrictions: Some("Lekki studio only".into()),
        redemption_start_at: Some((now - Duration::hours(1)).to_rfc3339()),
        redemption_end_at: Some((now + Duration::hours(3)).to_rfc3339()),
        media: vec![],
    };
    store.append(first).await.unwrap();
    store
        .append(OfferMetadata {
            listing_id,
            version: 2,
            title: Some("Updated gym pass".into()),
            description: Some("Updated description".into()),
            merchant_id: None,
            merchant: None,
            city: Some("Lagos".into()),
            currency: Some("NGN".into()),
            categories: vec!["fitness".into(), "wellness".into()],
            redemption: Some("Present the Pass at reception".into()),
            restrictions: Some("Lekki studio only".into()),
            redemption_start_at: Some((now - Duration::hours(1)).to_rfc3339()),
            redemption_end_at: Some((now + Duration::hours(3)).to_rfc3339()),
            media: vec![],
        })
        .await
        .unwrap();
    let current = store.current(listing_id).await.unwrap().unwrap();
    assert_eq!(current.version, 2);
    assert_eq!(current.title.as_deref(), Some("Updated gym pass"));
    assert_eq!(current.description.as_deref(), Some("Updated description"));
    assert_eq!(
        current.redemption.as_deref(),
        Some("Present the Pass at reception")
    );
    assert_eq!(current.restrictions.as_deref(), Some("Lekki studio only"));

    let preferences = PostgresPreferencesStore::new(db.pool.clone());
    let search = preferences
        .create_saved_search(
            seller,
            SavedSearchInput {
                name: Some("tomorrow gym".into()),
                city: Some("Lagos".into()),
                currency: Some("NGN".into()),
                categories: vec!["fitness".into()],
                merchant_ids: vec![],
                minimum_price: None,
                maximum_price: None,
                intended_redemption_at: Some(now.to_rfc3339()),
                availability_only: true,
                enabled: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        search.intended_redemption_at.as_deref(),
        Some("2027-01-15T10:00:00.123456+00:00")
    );

    let listing = Listing {
        id: listing_id,
        entitlement_id: EntitlementId(entitlement_id),
        seller_id: seller,
        amount_shannons: 1_000_000.try_into().unwrap(),
        expires_at: now + Duration::hours(2),
    };
    let facts = current.facts(&listing, true);
    assert_eq!(score(&search, &facts, Uuid::new_v4(), now), Some(100));
    db.finish().await;
}
