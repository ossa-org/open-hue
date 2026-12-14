use std::sync::Arc;

use async_trait::async_trait;
use open_home_documents::{Documents, Model};
use open_hue_app::{HueError, Paired, StorePort};
use open_hue_domain::{ApplicationKey, Bridge, BridgeId, Fingerprint};
use serde::{Deserialize, Serialize};

/// The plugin and the schema of its documents. A step is added when the form of one changes.
pub const MODEL: Model = Model {
    app: "open-hue",
    version: env!("CARGO_PKG_VERSION"),
    steps: &[],
};

const BRIDGES: &str = "bridges";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    name: String,
    model: String,
    address: String,
    fingerprint: String,
    key: String,
}

/// Keeps the paired bridges as documents.
#[derive(Clone)]
pub struct DocumentStore(Arc<dyn Documents>);

impl std::fmt::Debug for DocumentStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DocumentStore")
            .finish_non_exhaustive()
    }
}

impl DocumentStore {
    pub fn new(documents: Arc<dyn Documents>) -> Self {
        Self(documents)
    }
}

fn failed(error: impl ToString) -> HueError {
    HueError::Store(error.to_string())
}

fn read(id: &str, kept: serde_json::Value) -> Result<Paired, HueError> {
    let kept: Kept = serde_json::from_value(kept).map_err(failed)?;
    Ok(Paired {
        key: ApplicationKey::parse(&kept.key)?,
        bridge: Bridge {
            id: BridgeId::parse(id)?,
            name: kept.name,
            model: kept.model,
            address: kept.address.parse().map_err(failed)?,
            fingerprint: Fingerprint::parse(&kept.fingerprint)?,
        },
    })
}

#[async_trait]
impl StorePort for DocumentStore {
    async fn all(&self) -> Result<Vec<Paired>, HueError> {
        let documents = self.0.list(BRIDGES, "").await.map_err(failed)?;
        documents
            .into_iter()
            .map(|document| read(&document.key, document.value))
            .collect()
    }

    async fn keep(&self, Paired { bridge, key }: &Paired) -> Result<(), HueError> {
        let kept = Kept {
            name: bridge.name.clone(),
            model: bridge.model.clone(),
            address: bridge.address.to_string(),
            fingerprint: bridge.fingerprint.as_str().to_owned(),
            key: key.expose().to_owned(),
        };
        let kept = serde_json::to_value(kept).map_err(failed)?;
        let kept = self.0.put(BRIDGES, bridge.id.as_str(), kept).await;
        kept.map_err(failed)
    }

    async fn forget(&self, id: &BridgeId) -> Result<(), HueError> {
        self.0.delete(BRIDGES, id.as_str()).await.map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use open_home_documents::MemoryDocuments;
    use open_hue_app::testing::paired;

    use super::*;

    #[tokio::test]
    async fn a_bridge_is_kept_until_it_is_forgotten() {
        let store = DocumentStore::new(Arc::new(MemoryDocuments::default()));
        store.keep(&paired()).await.expect("keep");
        assert_eq!(store.all().await.expect("all"), [paired()]);
        store.forget(&paired().bridge.id).await.expect("forget");
        assert!(store.all().await.expect("all").is_empty());
    }

    #[tokio::test]
    async fn a_document_that_makes_no_sense_is_named() {
        let documents = Arc::new(MemoryDocuments::default());
        let wrong = serde_json::json!({ "name": "Bridge" });
        let put = documents.put(BRIDGES, "001788FFFE000001", wrong).await;
        put.expect("put");
        let read = DocumentStore::new(documents).all().await;
        assert!(matches!(read, Err(HueError::Store(_))));
    }
}
