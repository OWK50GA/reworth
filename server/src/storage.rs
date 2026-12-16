use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("media storage base URL is invalid")]
    InvalidBaseUrl,
    #[error("media object key is invalid")]
    InvalidObjectKey,
}
pub type StorageResult<T> = Result<T, StorageError>;

/// Resolves an internal object key to a URL safe for public Offer responses.
/// Implementations may later switch from public URLs to signed URLs without
/// changing the marketplace or metadata ports.
pub trait MediaUrlStore: Send + Sync {
    fn url_for(&self, object_key: &str) -> StorageResult<String>;
}

#[derive(Clone)]
pub struct PublicMediaUrlStore {
    base_url: reqwest::Url,
}

impl PublicMediaUrlStore {
    pub fn new(base_url: &str) -> StorageResult<Self> {
        let parsed = reqwest::Url::parse(base_url).map_err(|_| StorageError::InvalidBaseUrl)?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(StorageError::InvalidBaseUrl);
        }
        let mut parsed = parsed;
        let normalized_path = parsed.path().trim_end_matches('/').to_owned();
        parsed.set_path(if normalized_path.is_empty() {
            "/"
        } else {
            &normalized_path
        });
        Ok(Self { base_url: parsed })
    }
}

impl MediaUrlStore for PublicMediaUrlStore {
    fn url_for(&self, object_key: &str) -> StorageResult<String> {
        let key = object_key.trim_matches('/');
        if key.is_empty()
            || key
                .split('/')
                .any(|segment| segment.is_empty() || segment == "." || segment == "..")
        {
            return Err(StorageError::InvalidObjectKey);
        }
        let mut url = self.base_url.clone();
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|_| StorageError::InvalidBaseUrl)?;
            for segment in key.split('/') {
                segments.push(segment);
            }
        }
        Ok(url.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_and_escapes_object_keys() {
        let store = PublicMediaUrlStore::new("https://cdn.example.test/media/").unwrap();
        assert_eq!(
            store.url_for("offers/a photo.jpg").unwrap(),
            "https://cdn.example.test/media/offers/a%20photo.jpg"
        );
    }

    #[test]
    fn rejects_traversal_keys() {
        let store = PublicMediaUrlStore::new("https://cdn.example.test/media").unwrap();
        assert!(matches!(
            store.url_for("offers/../private.jpg"),
            Err(StorageError::InvalidObjectKey)
        ));
    }

    #[test]
    fn rejects_credentials_and_query_components() {
        assert!(PublicMediaUrlStore::new("https://user:secret@cdn.example.test/media").is_err());
        assert!(PublicMediaUrlStore::new("https://cdn.example.test/media?cache=1").is_err());
    }
}
