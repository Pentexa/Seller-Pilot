//! Trendyol pazaryeri adaptörü.

pub mod client;
mod json;
mod orders;
mod products;

pub use client::{TrendyolConfig, TrendyolHttpClient};

use sellerpilot_domain::{DomainError, Listing, Marketplace, Order, TenantId};

use crate::{MarketplaceConnector, RawPayload};

/// Trendyol adaptörü.
#[derive(Clone, Copy, Debug, Default)]
pub struct TrendyolConnector;

impl MarketplaceConnector for TrendyolConnector {
    fn marketplace(&self) -> Marketplace {
        Marketplace::Trendyol
    }

    fn normalize_orders(
        &self,
        tenant: &TenantId,
        raw: &RawPayload,
    ) -> Result<Vec<Order>, DomainError> {
        orders::normalize_orders_page(tenant, &raw.body)
    }

    fn normalize_products(
        &self,
        tenant: &TenantId,
        raw: &RawPayload,
    ) -> Result<Vec<Listing>, DomainError> {
        products::normalize_products_page(tenant, &raw.body)
    }
}
