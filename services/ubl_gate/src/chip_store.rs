//! ChipStore — content-addressed store for typed chips (receipts).
//!
//! Everything is a chip: apps, tenants, users, invites, tokens.
//! Each chip is a signed receipt with a typed body, stored by body_cid.
//! Queryable by type, parent CID, and body fields.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use ubl_runtime::receipt::{build_receipt, Receipt};
use ubl_runtime::KeyRing;

/// Index entry for fast lookups.
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct ChipIndex {
    /// Receipt type tag (e.g. "ubl/app", "ubl/tenant")
    t: String,
    /// Parent CIDs for chaining queries
    parents: Vec<String>,
    /// Extracted body.id if present (for dedup by logical ID)
    logical_id: Option<String>,
}

/// In-memory content-addressed chip store.
#[derive(Clone)]
pub struct ChipStore {
    inner: Arc<RwLock<ChipStoreInner>>,
}

struct ChipStoreInner {
    /// CID → Receipt
    chips: HashMap<String, Receipt>,
    /// CID → index metadata
    index: HashMap<String, ChipIndex>,
    /// (type, logical_id) → CID for dedup
    by_logical_id: HashMap<String, String>,
}

impl ChipStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(ChipStoreInner {
                chips: HashMap::new(),
                index: HashMap::new(),
                by_logical_id: HashMap::new(),
            })),
        }
    }

    /// Create and store a new chip. Returns the signed receipt.
    /// Rejects duplicates by (type, body.id) if body.id is present.
    pub fn create(
        &self,
        t: &str,
        parents: Vec<String>,
        body: Value,
        keys: &KeyRing,
    ) -> Result<Receipt, String> {
        let logical_id = body.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());

        // Dedup check: same (type, logical_id) = conflict
        if let Some(ref lid) = logical_id {
            let dedup_key = format!("{t}:{lid}");
            let inner = self.inner.read().unwrap();
            if let Some(existing_cid) = inner.by_logical_id.get(&dedup_key) {
                return Err(format!(
                    "chip {t} with id '{lid}' already exists (cid: {existing_cid})"
                ));
            }
        }

        let receipt = build_receipt(t, parents.clone(), body, &keys.active, &keys.active_kid)
            .map_err(|e| format!("build chip receipt: {e}"))?;

        let cid = receipt.body_cid.clone();
        let idx = ChipIndex {
            t: t.to_string(),
            parents,
            logical_id: logical_id.clone(),
        };

        let mut inner = self.inner.write().unwrap();
        inner.chips.insert(cid.clone(), receipt.clone());
        inner.index.insert(cid.clone(), idx);
        if let Some(lid) = logical_id {
            inner.by_logical_id.insert(format!("{t}:{lid}"), cid);
        }

        Ok(receipt)
    }

    /// Get a chip by CID.
    pub fn get(&self, cid: &str) -> Option<Receipt> {
        let inner = self.inner.read().unwrap();
        inner.chips.get(cid).cloned()
    }

    /// Query chips by type.
    pub fn by_type(&self, t: &str) -> Vec<Receipt> {
        let inner = self.inner.read().unwrap();
        inner
            .index
            .iter()
            .filter(|(_, idx)| idx.t == t)
            .filter_map(|(cid, _)| inner.chips.get(cid).cloned())
            .collect()
    }

    /// Query chips by parent CID (children of a given chip).
    pub fn children_of(&self, parent_cid: &str) -> Vec<Receipt> {
        let inner = self.inner.read().unwrap();
        inner
            .index
            .iter()
            .filter(|(_, idx)| idx.parents.contains(&parent_cid.to_string()))
            .filter_map(|(cid, _)| inner.chips.get(cid).cloned())
            .collect()
    }

    /// Find a chip by (type, logical_id).
    pub fn find_by_logical_id(&self, t: &str, logical_id: &str) -> Option<Receipt> {
        let inner = self.inner.read().unwrap();
        let dedup_key = format!("{t}:{logical_id}");
        inner
            .by_logical_id
            .get(&dedup_key)
            .and_then(|cid| inner.chips.get(cid).cloned())
    }

    /// Total number of chips stored.
    pub fn len(&self) -> usize {
        self.inner.read().unwrap().chips.len()
    }

    /// Check if store is empty.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dev_keys() -> KeyRing {
        KeyRing::dev()
    }

    #[test]
    fn create_and_get_chip() {
        let store = ChipStore::new();
        let keys = dev_keys();
        let body = json!({
            "@type": "ubl/app",
            "id": "acme",
            "name": "Acme Corp"
        });
        let receipt = store.create("ubl/app", vec![], body, &keys).unwrap();
        assert!(!receipt.body_cid.is_empty());
        assert_eq!(receipt.t, "ubl/app");

        let fetched = store.get(&receipt.body_cid).unwrap();
        assert_eq!(fetched.body_cid, receipt.body_cid);
    }

    #[test]
    fn dedup_by_logical_id() {
        let store = ChipStore::new();
        let keys = dev_keys();
        let body = json!({ "@type": "ubl/app", "id": "acme", "name": "Acme" });
        store.create("ubl/app", vec![], body.clone(), &keys).unwrap();

        let err = store.create("ubl/app", vec![], body, &keys).unwrap_err();
        assert!(err.contains("already exists"));
    }

    #[test]
    fn query_by_type() {
        let store = ChipStore::new();
        let keys = dev_keys();
        store
            .create("ubl/app", vec![], json!({"@type": "ubl/app", "id": "a1"}), &keys)
            .unwrap();
        store
            .create("ubl/app", vec![], json!({"@type": "ubl/app", "id": "a2"}), &keys)
            .unwrap();
        store
            .create("ubl/tenant", vec![], json!({"@type": "ubl/tenant", "id": "t1"}), &keys)
            .unwrap();

        assert_eq!(store.by_type("ubl/app").len(), 2);
        assert_eq!(store.by_type("ubl/tenant").len(), 1);
        assert_eq!(store.by_type("ubl/user").len(), 0);
    }

    #[test]
    fn parent_chaining() {
        let store = ChipStore::new();
        let keys = dev_keys();
        let app = store
            .create("ubl/app", vec![], json!({"@type": "ubl/app", "id": "acme"}), &keys)
            .unwrap();

        let tenant = store
            .create(
                "ubl/tenant",
                vec![app.body_cid.clone()],
                json!({"@type": "ubl/tenant", "id": "prod", "app": "acme"}),
                &keys,
            )
            .unwrap();

        let children = store.children_of(&app.body_cid);
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].body_cid, tenant.body_cid);
    }

    #[test]
    fn find_by_logical_id() {
        let store = ChipStore::new();
        let keys = dev_keys();
        store
            .create("ubl/app", vec![], json!({"@type": "ubl/app", "id": "acme"}), &keys)
            .unwrap();

        let found = store.find_by_logical_id("ubl/app", "acme");
        assert!(found.is_some());
        assert_eq!(
            found.unwrap().body.get("id").unwrap().as_str().unwrap(),
            "acme"
        );

        assert!(store.find_by_logical_id("ubl/app", "nope").is_none());
    }
}
