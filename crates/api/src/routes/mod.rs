//! HTTP rotaları.

pub mod ai;
pub mod credentials;
pub mod dead_letters;
pub mod dto;
pub mod extractors;
pub mod health;
pub mod keys;
pub mod listings;
pub mod orders;
pub mod proposals;

use axum::Router;
use axum::routing::{get, patch, post, put};

use crate::AppState;

/// Tüm uç noktaları tek router'da toplar.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route("/api/orders", get(orders::list_orders))
        .route("/api/listings", get(listings::list_listings))
        .route("/api/listings/{id}", patch(listings::update_listing_cost))
        .route("/api/keys", get(keys::list_keys).post(keys::create_key))
        .route("/api/keys/{id}/revoke", post(keys::revoke_key))
        .route(
            "/api/marketplace-credentials",
            get(credentials::list_credentials),
        )
        .route(
            "/api/marketplace-credentials/{marketplace}",
            put(credentials::upsert_credentials).delete(credentials::delete_credentials),
        )
        .route("/api/ai/usage", get(ai::ai_usage))
        .route("/api/dead-letters", get(dead_letters::list_dead_letters))
        .route(
            "/api/proposals",
            get(proposals::list_proposals).post(proposals::create_proposal),
        )
        .route(
            "/api/proposals/generate",
            post(proposals::generate_proposals),
        )
        .route("/api/proposals/generate-ai", post(ai::generate_ai_proposal))
        .route(
            "/api/proposals/{id}/approve",
            post(proposals::approve_proposal),
        )
        .route(
            "/api/proposals/{id}/reject",
            post(proposals::reject_proposal),
        )
        .with_state(state)
}
