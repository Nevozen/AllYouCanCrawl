//! Typed inventory pages for the authorized local pagination workload.

use aycc_core::{FieldError, Schema, required};
use aycc_engine::{Page, Paginated};
use serde::Deserialize;

pub struct Catalog;

#[derive(Deserialize)]
struct Listing {
    items: Vec<Input>,
    next: Vec<u32>,
}

#[derive(Deserialize)]
pub struct Input {
    id: Option<u32>,
    quantity: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    pub id: u32,
    pub quantity: u32,
}

impl Schema for Catalog {
    type Input = Input;
    type Record = Item;

    fn validate(&self, input: Input) -> Result<Item, FieldError> {
        Ok(Item {
            id: required("id", input.id)?,
            quantity: required("quantity", input.quantity)?,
        })
    }
}

impl Paginated for Catalog {
    type Id = u32;

    fn decode(&self, body: &[u8]) -> Option<Page<Input>> {
        let listing: Listing = serde_json::from_slice(body).ok()?;
        Some(Page {
            rows: listing.items,
            next: listing.next,
        })
    }

    fn id(&self, record: &Item) -> Self::Id {
        record.id
    }
}
